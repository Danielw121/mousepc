//! Mouse y teclado con SendInput, más el aviso de ventanas de administrador.

use mousepc_core::platform::{Button, Input};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct WinInput;

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn button_flags(b: Button) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    match b {
        Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

/// Tecla virtual y si es "extendida" (flechas, inicio, multimedia…).
fn special_key(name: &str) -> Option<(u16, bool)> {
    Some(match name {
        "enter" => (0x0D, false),
        "backspace" => (0x08, false),
        "tab" => (0x09, false),
        "esc" => (0x1B, false),
        "space" => (0x20, false),
        "left" => (0x25, true),
        "up" => (0x26, true),
        "right" => (0x27, true),
        "down" => (0x28, true),
        "delete" => (0x2E, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "pageup" => (0x21, true),
        "pagedown" => (0x22, true),
        "win" => (0x5B, true),
        "volup" => (0xAF, true),
        "voldown" => (0xAE, true),
        "mute" => (0xAD, true),
        "playpause" => (0xB3, true),
        "next" => (0xB0, true),
        "prev" => (0xB1, true),
        _ => return None,
    })
}

impl Input for WinInput {
    fn mouse_move(&self, dx: i32, dy: i32) {
        send(&[mouse(MOUSEEVENTF_MOVE, dx, dy, 0)]);
    }

    fn mouse_button(&self, b: Button, down: bool) {
        let (d, u) = button_flags(b);
        send(&[mouse(if down { d } else { u }, 0, 0, 0)]);
    }

    fn mouse_click(&self, b: Button) {
        let (d, u) = button_flags(b);
        send(&[mouse(d, 0, 0, 0), mouse(u, 0, 0, 0)]);
    }

    fn wheel(&self, amount: i32, horizontal: bool) {
        let f = if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL };
        send(&[mouse(f, 0, 0, amount)]);
    }

    fn press_key(&self, name: &str) {
        let Some((vk, ext)) = special_key(name) else { return };
        let f = if ext { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        send(&[key(vk, 0, f), key(vk, 0, f | KEYEVENTF_KEYUP)]);
    }

    fn type_text(&self, text: &str) {
        for ch in text.chars() {
            if ch == '\n' {
                self.press_key("enter");
                continue;
            }
            let mut units = [0u16; 2];
            for &u in ch.encode_utf16(&mut units).iter() {
                send(&[key(0, u, KEYEVENTF_UNICODE), key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
            }
        }
    }

    fn blocked_foreground(&self) -> Option<String> {
        super::admin::blocked_foreground()
    }
}
