//! Volumen por salida de audio (Core Audio) y música/video con los controles multimedia
//! de Windows (los mismos del panel de volumen de Windows 10/11).
//!
//! Todo corre en el hilo de multimedia de `mousepc-core`, con COM multihilo.

use mousepc_core::media::{next_volume, AudioDevice, MediaInfo};
use mousepc_core::platform::{MediaAction, MediaSource, VolumeAction};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToBSTR};
use windows::Win32::System::Com::*;

pub struct WinMedia {
    devices: IMMDeviceEnumerator,
    manager: Option<Manager>,
}

/// Se llama dentro del hilo de multimedia.
pub fn create() -> Option<Box<dyn MediaSource>> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        Some(Box::new(WinMedia { devices, manager: None }))
    }
}

struct Endpoint {
    id: String,
    name: String,
    volume: IAudioEndpointVolume,
    default: bool,
}

/// Id corto para el teléfono: el comienzo del último GUID del id del dispositivo.
fn short_id(full: &str) -> String {
    full.rsplit('{').next().unwrap_or(full).chars().take(8).collect()
}

unsafe fn device_id(dev: &IMMDevice) -> windows::core::Result<String> {
    let p = dev.GetId()?;
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    Ok(s)
}

unsafe fn friendly_name(dev: &IMMDevice) -> Option<String> {
    let store = dev.OpenPropertyStore(STGM_READ).ok()?;
    let mut pv = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
    let name = PropVariantToBSTR(&pv).ok().map(|b| b.to_string());
    let _ = PropVariantClear(&mut pv);
    name.filter(|n| !n.is_empty())
}

impl WinMedia {
    fn endpoints(&self) -> windows::core::Result<Vec<Endpoint>> {
        unsafe {
            let default = self
                .devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|d| device_id(&d))
                .ok();
            let col = self.devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for i in 0..col.GetCount()? {
                let dev = col.Item(i)?;
                let id = device_id(&dev)?;
                let name = friendly_name(&dev).unwrap_or_else(|| "Salida de audio".into());
                let volume: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
                let default = default.as_deref() == Some(id.as_str());
                out.push(Endpoint { id, name, volume, default });
            }
            Ok(out)
        }
    }

    fn manager(&mut self) -> Option<&Manager> {
        if self.manager.is_none() {
            self.manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
        }
        self.manager.as_ref()
    }

    /// La sesión que Windows muestra; si no eligió ninguna, la que esté sonando.
    fn session(&mut self) -> Option<Session> {
        let m = self.manager()?;
        if let Ok(s) = m.GetCurrentSession() {
            return Some(s);
        }
        let sessions = m.GetSessions().ok()?;
        sessions.into_iter().find(|s| {
            s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).ok() == Some(Status::Playing)
        })
    }

    fn seek(s: &Session, seconds: i64) -> windows::core::Result<()> {
        const TICKS: i64 = 10_000_000; // unidades de 100 ns por segundo
        let tl = s.GetTimelineProperties()?;
        let mut pos = tl.Position()?.Duration;
        let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
        if playing {
            // La posición es de cuando se actualizó por última vez: sumar lo que pasó desde entonces.
            let updated = tl.LastUpdatedTime()?.UniversalTime;
            if updated > 0 {
                let elapsed = now_filetime() - updated;
                if (0..24 * 3600 * TICKS).contains(&elapsed) {
                    pos += elapsed;
                }
            }
        }
        let start = tl.StartTime()?.Duration;
        let end = tl.EndTime()?.Duration;
        let mut new = (pos + seconds * TICKS).max(start);
        if end > start {
            new = new.min(end);
        }
        s.TryChangePlaybackPositionAsync(new)?.join()?;
        Ok(())
    }
}

/// Hora actual en el formato de Windows (100 ns desde 1601).
fn now_filetime() -> i64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    116_444_736_000_000_000 + (unix.as_nanos() / 100) as i64
}

/// "Chrome", "Spotify"… a partir del id de la app que reproduce.
fn app_name(aumid: &str) -> String {
    let mut s = aumid.split('!').next().unwrap_or("");
    s = s.rsplit('\\').next().unwrap_or(s);
    if s.to_lowercase().ends_with(".exe") {
        s = &s[..s.len() - 4];
    }
    let first = s.split('_').next().unwrap_or("");
    let known = match first.to_lowercase().as_str() {
        "chrome" => "Chrome",
        "msedge" => "Edge",
        "firefox" => "Firefox",
        "opera" => "Opera",
        "brave" => "Brave",
        "spotify" | "spotifyab.spotifymusic" => "Spotify",
        "vlc" => "VLC",
        "microsoft.zunemusic" => "Reproductor multimedia",
        "microsoft.zunevideo" => "Películas y TV",
        "applemusic" | "appleinc.applemusicwin" => "Apple Music",
        "itunes" => "iTunes",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let name: String = first.chars().take(30).collect();
    if name.is_empty() { "Multimedia".into() } else { name }
}

impl MediaSource for WinMedia {
    fn devices(&mut self) -> Result<Vec<AudioDevice>, String> {
        let eps = self.endpoints().map_err(|e| e.to_string())?;
        Ok(eps
            .into_iter()
            .map(|e| unsafe {
                let v = e.volume.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                let muted = e.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                AudioDevice {
                    id: short_id(&e.id),
                    name: e.name.chars().take(48).collect(),
                    volume: (v * 100.0).round() as u32,
                    muted,
                    default: e.default,
                }
            })
            .collect())
    }

    fn volume(&mut self, id: &str, action: VolumeAction) {
        let Ok(eps) = self.endpoints() else { return };
        let target = eps.iter().find(|e| if id.is_empty() { e.default } else { short_id(&e.id) == id });
        let Some(ep) = target else { return };
        let v = &ep.volume;
        unsafe {
            let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            if action == VolumeAction::Mute {
                let _ = v.SetMute(!muted, std::ptr::null());
                return;
            }
            let cur = v.GetMasterVolumeLevelScalar().unwrap_or(0.0) as f64;
            if let Some(new) = next_volume(cur, action) {
                let _ = v.SetMasterVolumeLevelScalar(new as f32, std::ptr::null());
            }
            if action == VolumeAction::Up && muted {
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
    }

    fn media(&mut self) -> Result<Option<MediaInfo>, String> {
        let Some(s) = self.session() else { return Ok(None) };
        let info = s.GetPlaybackInfo().map_err(|e| e.to_string())?;
        let props = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()).ok();
        let text = |f: &dyn Fn() -> windows::core::Result<windows::core::HSTRING>| {
            f().map(|h| h.to_string().trim().to_string()).unwrap_or_default()
        };
        let (title, artist) = match &props {
            Some(p) => (text(&|| p.Title()), text(&|| p.Artist())),
            None => (String::new(), String::new()),
        };
        if title.is_empty() && artist.is_empty() {
            return Ok(None);
        }
        let controls = info.Controls().ok();
        let flag = |f: &dyn Fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls) -> windows::core::Result<bool>| {
            controls.as_ref().and_then(|c| f(c).ok()).unwrap_or(false)
        };
        Ok(Some(MediaInfo {
            title: title.chars().take(80).collect(),
            artist: artist.chars().take(60).collect(),
            app: app_name(&s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()),
            playing: info.PlaybackStatus().ok() == Some(Status::Playing),
            can_seek: flag(&|c| c.IsPlaybackPositionEnabled()),
            can_next: flag(&|c| c.IsNextEnabled()),
            can_prev: flag(&|c| c.IsPreviousEnabled()),
        }))
    }

    fn media_action(&mut self, action: MediaAction) {
        let Some(s) = self.session() else { return };
        let _ = match action {
            MediaAction::PlayPause => s.TryTogglePlayPauseAsync().and_then(|op| op.join()).map(drop),
            MediaAction::Next => s.TrySkipNextAsync().and_then(|op| op.join()).map(drop),
            MediaAction::Prev => s.TrySkipPreviousAsync().and_then(|op| op.join()).map(drop),
            MediaAction::Seek(secs) => Self::seek(&s, secs),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(app_name("C:\\Program Files\\VLC\\vlc.exe"), "VLC");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Reproductor multimedia");
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name(""), "Multimedia");
        assert_eq!(short_id("{0.0.0.00000000}.{a1b2c3d4-0000-1111-2222-333344445555}"), "a1b2c3d4");
    }
}
