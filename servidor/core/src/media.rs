//! Volumen por salida de audio y música/video.
//!
//! Un hilo propio consulta al sistema (vía [`MediaSource`]) solo mientras haya teléfonos
//! conectados y avisa del estado cuando cambia, o cada [`RESEND_EVERY`] porque UDP puede
//! perder paquetes.

use crate::platform::{MediaAction, MediaSource, VolumeAction};
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SEEK_SECONDS: i64 = 10;
pub const RESEND_EVERY: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AudioDevice {
    /// Id corto que se manda al teléfono.
    pub id: String,
    #[serde(rename = "n")]
    pub name: String,
    /// 0 a 100.
    #[serde(rename = "v")]
    pub volume: u32,
    #[serde(rename = "m")]
    pub muted: bool,
    /// Es la salida predeterminada del sistema.
    #[serde(rename = "d")]
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MediaInfo {
    #[serde(rename = "ti")]
    pub title: String,
    #[serde(rename = "ar")]
    pub artist: String,
    pub app: String,
    #[serde(rename = "p")]
    pub playing: bool,
    #[serde(rename = "sk")]
    pub can_seek: bool,
    #[serde(rename = "nx")]
    pub can_next: bool,
    #[serde(rename = "pv")]
    pub can_prev: bool,
}

/// Lo que se manda al teléfono como `{"t":"st", "dev":[...], "med":{...}|null}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MediaState {
    pub dev: Vec<AudioDevice>,
    pub med: Option<MediaInfo>,
}

impl MediaState {
    pub fn to_message(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Value::Object(m) = &mut v {
            m.insert("t".into(), "st".into());
        }
        v
    }
}

pub type SourceFactory = Box<dyn FnOnce() -> Option<Box<dyn MediaSource>> + Send>;

pub struct MediaHub {
    tx: Mutex<Sender<Value>>,
    wanted: Arc<AtomicBool>,
    state: Arc<Mutex<Option<MediaState>>>,
}

impl MediaHub {
    /// `factory` corre dentro del hilo nuevo (ahí se inicializa COM, D-Bus, etc.).
    /// `on_state` se llama desde ese hilo.
    pub fn start(factory: SourceFactory, on_state: impl Fn(&MediaState) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Value>();
        let wanted = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(None));
        let (w, st) = (wanted.clone(), state.clone());
        std::thread::Builder::new()
            .name("media".into())
            .spawn(move || {
                let Some(mut src) = factory() else { return };
                let mut last_sent: Option<Instant> = None;
                loop {
                    let msg = match rx.recv_timeout(Duration::from_secs(1)) {
                        Ok(m) => Some(m),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                    if !w.load(Ordering::Relaxed) {
                        continue;
                    }
                    if let Some(m) = &msg {
                        run_command(src.as_mut(), m);
                        // Deja que el sistema aplique el cambio antes de leerlo.
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    let Ok(mut dev) = src.devices() else { continue };
                    dev.sort_by_key(|d| (!d.default, d.name.to_lowercase()));
                    let new = MediaState { dev, med: src.media().unwrap_or(None) };
                    let changed = st.lock().unwrap().as_ref() != Some(&new);
                    let stale = last_sent.is_none_or(|t| t.elapsed() > RESEND_EVERY);
                    if changed || stale || msg.is_some() {
                        *st.lock().unwrap() = Some(new.clone());
                        last_sent = Some(Instant::now());
                        on_state(&new);
                    }
                }
            })
            .expect("hilo de multimedia");
        Self { tx: Mutex::new(tx), wanted, state }
    }

    /// Solo trabaja mientras haya teléfonos conectados.
    pub fn set_wanted(&self, on: bool) {
        let was = self.wanted.swap(on, Ordering::Relaxed);
        if on && !was {
            // Despierta al hilo para que mande el estado enseguida.
            let _ = self.tx.lock().unwrap().send(Value::Null);
        }
    }

    /// Mensaje `vol` o `media` del teléfono.
    pub fn command(&self, msg: Value) {
        let _ = self.tx.lock().unwrap().send(msg);
    }

    pub fn state(&self) -> Option<MediaState> {
        self.state.lock().unwrap().clone()
    }
}

fn run_command(src: &mut dyn MediaSource, msg: &Value) {
    let s = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("");
    match s("t") {
        "vol" => {
            let action = match s("a") {
                "up" => VolumeAction::Up,
                "down" => VolumeAction::Down,
                "mute" => VolumeAction::Mute,
                "set" => VolumeAction::Set(msg.get("v").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 100.0)),
                _ => return,
            };
            src.volume(s("d"), action);
        }
        "media" => {
            let action = match s("a") {
                "play" => MediaAction::PlayPause,
                "next" => MediaAction::Next,
                "prev" => MediaAction::Prev,
                "fwd" => MediaAction::Seek(SEEK_SECONDS),
                "back" => MediaAction::Seek(-SEEK_SECONDS),
                _ => return,
            };
            src.media_action(action);
        }
        _ => {}
    }
}

/// Paso de volumen para subir/bajar: lo mismo que las teclas de volumen de Windows.
pub const VOL_STEP: f64 = 0.02;

/// Nuevo volumen (0..1) tras una acción; `None` si la acción no cambia el nivel.
pub fn next_volume(current: f64, action: VolumeAction) -> Option<f64> {
    let snap = |v: f64| ((v / VOL_STEP).round() * VOL_STEP).clamp(0.0, 1.0);
    match action {
        VolumeAction::Up => Some(snap(current + VOL_STEP)),
        VolumeAction::Down => Some(snap(current - VOL_STEP)),
        VolumeAction::Set(v) => Some((v / 100.0).clamp(0.0, 1.0)),
        VolumeAction::Mute => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_message() {
        let st = MediaState {
            dev: vec![AudioDevice { id: "abc".into(), name: "Altavoces".into(), volume: 40, muted: false, default: true }],
            med: None,
        };
        let v = st.to_message();
        assert_eq!(v["t"], "st");
        assert_eq!(v["dev"][0]["n"], "Altavoces");
        assert_eq!(v["dev"][0]["d"], true);
        assert!(v["med"].is_null());
    }

    #[test]
    fn volume_steps() {
        assert!((next_volume(0.5, VolumeAction::Up).unwrap() - 0.52).abs() < 1e-9);
        assert!((next_volume(0.511, VolumeAction::Down).unwrap() - 0.50).abs() < 1e-9);
        assert_eq!(next_volume(0.99, VolumeAction::Up), Some(1.0));
        assert_eq!(next_volume(0.0, VolumeAction::Down), Some(0.0));
        assert_eq!(next_volume(0.3, VolumeAction::Set(75.0)), Some(0.75));
        assert_eq!(next_volume(0.3, VolumeAction::Mute), None);
    }
}
