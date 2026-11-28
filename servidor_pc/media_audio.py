"""
Volumen por dispositivo de salida y control de música/video para MousePC.

Corre en un hilo propio con su propio bucle asyncio:
  - Core Audio (pycaw/comtypes) para listar las salidas de audio y cambiar su volumen.
  - Los controles multimedia de Windows (los mismos del panel de volumen de Windows 10/11)
    para saber qué se está reproduciendo y pausar, adelantar o cambiar de canción.

Si faltan las librerías, la función simplemente queda desactivada.
"""

import asyncio
import datetime as _dt
import sys
import threading
import time

VOL_STEP = 0.02  # lo mismo que las teclas de volumen de Windows
SEEK_SECONDS = 10
RESEND_EVERY = 3.0  # s: reenvía el estado aunque no cambie (UDP puede perder paquetes)

_APP_NAMES = {
    "chrome": "Chrome", "msedge": "Edge", "firefox": "Firefox", "opera": "Opera",
    "brave": "Brave", "spotify": "Spotify", "vlc": "VLC", "microsoft.zunemusic": "Reproductor multimedia",
    "microsoft.zunevideo": "Películas y TV", "applemusic": "Apple Music", "itunes": "iTunes",
}


def _app_name(aumid):
    s = (aumid or "").split("!")[0].split("\\")[-1]
    low = s.lower()
    for ext in (".exe",):
        if low.endswith(ext):
            low = low[: -len(ext)]
            s = s[: -len(ext)]
    key = low.split("_")[0]
    return _APP_NAMES.get(key, s.split("_")[0][:30] or "Multimedia")


class MediaAudio:
    def __init__(self, on_state):
        self.on_state = on_state  # se llama con el estado (dict) desde el hilo de trabajo
        self.state = {}
        self.wanted = False  # solo trabaja mientras haya teléfonos conectados
        self.available = True
        self._loop = None
        self._queue = None
        self._ids = {}  # id corto -> id completo del dispositivo
        self._last_sent = 0.0
        self._thread = threading.Thread(target=self._run, daemon=True)

    # ---- desde otros hilos ----
    def start(self):
        self._thread.start()

    def command(self, msg):
        loop = self._loop
        if loop is not None and self._queue is not None:
            loop.call_soon_threadsafe(self._queue.put_nowait, msg)

    # ---- hilo de trabajo ----
    def _run(self):
        try:
            sys.coinit_flags = 0  # COM multihilo, compatible con WinRT
            import comtypes  # noqa: F401
            from pycaw.pycaw import AudioUtilities, IAudioEndpointVolume
            from winrt.windows.media.control import (
                GlobalSystemMediaTransportControlsSessionManager as Manager,
                GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
            )
        except Exception:
            self.available = False
            return
        self._AU = AudioUtilities
        self._IEV = IAudioEndpointVolume
        self._Manager = Manager
        self._Status = Status
        self._manager = None
        self._loop = asyncio.new_event_loop()
        asyncio.set_event_loop(self._loop)
        self._queue = asyncio.Queue()
        try:
            self._loop.run_until_complete(self._main())
        except Exception:
            self.available = False

    async def _main(self):
        while True:
            try:
                msg = await asyncio.wait_for(self._queue.get(), timeout=1.0)
            except asyncio.TimeoutError:
                msg = None
            if not self.wanted:
                continue
            if msg is not None:
                try:
                    await self._do(msg)
                except Exception:
                    pass
                await asyncio.sleep(0.12)  # deja que Windows aplique el cambio antes de leerlo
            try:
                state = {"dev": self._devices(), "med": await self._media()}
            except Exception:
                continue
            now = time.monotonic()
            if state != self.state or now - self._last_sent > RESEND_EVERY or msg is not None:
                self.state = state
                self._last_sent = now
                self.on_state(state)

    # ---- audio ----
    def _endpoints(self):
        from comtypes import CLSCTX_ALL
        en = self._AU.GetDeviceEnumerator()
        try:
            default = en.GetDefaultAudioEndpoint(0, 1).GetId()  # eRender, eMultimedia
        except Exception:
            default = None
        col = en.EnumAudioEndpoints(0, 1)  # eRender, DEVICE_STATE_ACTIVE
        out = []
        for i in range(col.GetCount()):
            dev = col.Item(i)
            full = dev.GetId()
            name = self._AU.CreateDevice(dev).FriendlyName or "Salida de audio"
            ev = dev.Activate(self._IEV._iid_, CLSCTX_ALL, None).QueryInterface(self._IEV)
            out.append((full, name, ev, full == default))
        return out

    @staticmethod
    def _short(full):
        return full.rsplit("{", 1)[-1][:8]

    def _devices(self):
        devs = []
        self._ids = {}
        for full, name, ev, default in self._endpoints():
            sid = self._short(full)
            self._ids[sid] = full
            devs.append({"id": sid, "n": name[:48], "v": round(ev.GetMasterVolumeLevelScalar() * 100),
                         "m": bool(ev.GetMute()), "d": default})
        devs.sort(key=lambda d: (not d["d"], d["n"].lower()))
        return devs

    def _volume(self, sid, action, value):
        eps = self._endpoints()
        target = None
        for full, name, ev, default in eps:
            if (sid and self._short(full) == sid) or (not sid and default):
                target = ev
                break
        if target is None:
            return
        cur = target.GetMasterVolumeLevelScalar()
        if action == "mute":
            target.SetMute(0 if target.GetMute() else 1, None)
            return
        if action == "up":
            new = cur + VOL_STEP
        elif action == "down":
            new = cur - VOL_STEP
        elif action == "set":
            new = float(value) / 100.0
        else:
            return
        new = min(1.0, max(0.0, round(new / VOL_STEP) * VOL_STEP if action != "set" else new))
        target.SetMasterVolumeLevelScalar(new, None)
        if action == "up" and target.GetMute():
            target.SetMute(0, None)

    # ---- música / video ----
    async def _session(self):
        if self._manager is None:
            self._manager = await self._Manager.request_async()
        cur = self._manager.get_current_session()
        if cur is not None:
            return cur
        for s in self._manager.get_sessions():  # si Windows no eligió una, la que esté sonando
            info = s.get_playback_info()
            if info and info.playback_status == self._Status.PLAYING:
                return s
        return None

    async def _media(self):
        s = await self._session()
        if s is None:
            return None
        info = s.get_playback_info()
        props = await s.try_get_media_properties_async()
        c = info.controls
        title = (props.title or "").strip() if props else ""
        artist = (props.artist or "").strip() if props else ""
        if not title and not artist:
            return None
        return {
            "ti": title[:80], "ar": artist[:60], "app": _app_name(s.source_app_user_model_id),
            "p": info.playback_status == self._Status.PLAYING,
            "sk": bool(c.is_playback_position_enabled), "nx": bool(c.is_next_enabled),
            "pv": bool(c.is_previous_enabled),
        }

    async def _seek(self, s, seconds):
        tl = s.get_timeline_properties()
        pos = tl.position
        info = s.get_playback_info()
        if info.playback_status == self._Status.PLAYING and tl.last_updated_time:
            try:
                pos += _dt.datetime.now(_dt.timezone.utc) - tl.last_updated_time
            except TypeError:
                pass
        new = pos + _dt.timedelta(seconds=seconds)
        if new < tl.start_time:
            new = tl.start_time
        if tl.end_time and tl.end_time > tl.start_time and new > tl.end_time:
            new = tl.end_time
        ticks = int(new.total_seconds() * 10_000_000)
        await s.try_change_playback_position_async(ticks)

    async def _do(self, msg):
        t = msg.get("t")
        if t == "vol":
            self._volume(str(msg.get("d", "")), str(msg.get("a", "")), msg.get("v", 0))
            return
        if t != "media":
            return
        s = await self._session()
        if s is None:
            return
        a = msg.get("a")
        if a == "play":
            await s.try_toggle_play_pause_async()
        elif a == "next":
            await s.try_skip_next_async()
        elif a == "prev":
            await s.try_skip_previous_async()
        elif a == "fwd":
            await self._seek(s, SEEK_SECONDS)
        elif a == "back":
            await self._seek(s, -SEEK_SECONDS)
