//! Lo que cada sistema operativo tiene que implementar.

use crate::media::{AudioDevice, MediaInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "l" => Some(Self::Left),
            "r" => Some(Self::Right),
            "m" => Some(Self::Middle),
            _ => None,
        }
    }
}

/// Teclas especiales que manda la app (`{"t":"key","k":...}`).
pub const SPECIAL_KEYS: &[&str] = &[
    "enter", "backspace", "tab", "esc", "space", "left", "up", "right", "down", "delete", "home", "end",
    "pageup", "pagedown", "win", "volup", "voldown", "mute", "playpause", "next", "prev",
];

/// Mouse y teclado del sistema. Se llama desde el hilo de red.
pub trait Input: Send + Sync + 'static {
    fn mouse_move(&self, dx: i32, dy: i32);
    fn mouse_button(&self, button: Button, down: bool);
    fn mouse_click(&self, button: Button) {
        self.mouse_button(button, true);
        self.mouse_button(button, false);
    }
    /// Rueda: 120 = un "clic" de rueda.
    fn wheel(&self, amount: i32, horizontal: bool);
    /// Una de [`SPECIAL_KEYS`]; las desconocidas se ignoran.
    fn press_key(&self, name: &str);
    fn type_text(&self, text: &str);
    /// Si la ventana del frente no se puede controlar (p. ej. es de administrador y nosotros
    /// no), su nombre para avisar al usuario.
    fn blocked_foreground(&self) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VolumeAction {
    Up,
    Down,
    Mute,
    /// 0 a 100.
    Set(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaAction {
    PlayPause,
    Next,
    Prev,
    /// Segundos (negativo = retroceder).
    Seek(i64),
}

/// Salidas de audio y lo que suena. Vive siempre en el mismo hilo (el de [`crate::media`]),
/// así que puede guardar objetos que no se pueden pasar entre hilos (COM, D-Bus…).
pub trait MediaSource {
    fn devices(&mut self) -> Result<Vec<AudioDevice>, String>;
    /// `id` vacío = la salida predeterminada.
    fn volume(&mut self, id: &str, action: VolumeAction);
    fn media(&mut self) -> Result<Option<MediaInfo>, String>;
    fn media_action(&mut self, action: MediaAction);
}
