//! MousePC para Windows: mouse/teclado (SendInput), volumen (Core Audio), música (controles
//! multimedia de Windows), icono de bandeja y ventana de configuración en Win32 puro.

mod admin;
mod audio;
mod autostart;
mod icon;
mod input;
mod install;
mod settings;
mod tray;

use std::time::{Duration, Instant};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MESSAGEBOX_STYLE, MB_ICONINFORMATION};

pub const APP: &str = mousepc_core::APP;

/// Modo de pruebas: con `MOUSEPC_CONFIG_DIR` puede correr al lado del MousePC normal.
pub(crate) fn dev_mode() -> bool {
    std::env::var_os("MOUSEPC_CONFIG_DIR").is_some()
}

/// `true` si somos el único MousePC. Con `wait` espera a que el anterior termine de cerrarse.
fn single_instance(wait: Duration) -> bool {
    let name = if dev_mode() { "Local\\MousePC_single_instance_dev" } else { "Local\\MousePC_single_instance" };
    let deadline = Instant::now() + wait;
    loop {
        unsafe {
            let h = CreateMutexW(None, false, &HSTRING::from(name));
            if h.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS {
                // Queda abierto hasta que el programa termine.
                return true;
            }
            if let Ok(h) = h {
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Nombre del equipo (el que ve el teléfono).
fn hostname() -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        if GetComputerNameExW(ComputerNameDnsHostname, Some(PWSTR(buf.as_mut_ptr())), &mut n).is_ok() {
            return String::from_utf16_lossy(&buf[..n as usize]);
        }
    }
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

pub fn message_box(owner: Option<HWND>, text: &str, style: MESSAGEBOX_STYLE) {
    unsafe {
        MessageBoxW(owner, &HSTRING::from(text), &HSTRING::from(APP), style);
    }
}

pub fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    if std::env::args().any(|a| a == "--uninstall") {
        install::uninstall();
        return;
    }
    if std::env::args().any(|a| a == "--install") {
        std::process::exit(install::install_silent());
    }
    // Abierto desde Descargas u otra carpeta: ofrece instalarlo o actualizarlo.
    if install::offer() {
        return;
    }
    let replace = std::env::args().any(|a| a == "--replace");
    if !single_instance(if replace { Duration::from_secs(10) } else { Duration::ZERO }) {
        // Ya está abierto (p. ej. desde el menú Inicio): que muestre su configuración.
        if tray::show_running_settings() {
            return;
        }
        message_box(
            None,
            "MousePC ya está abierto. Búscalo en los iconos ocultos de la barra de tareas.",
            MB_ICONINFORMATION,
        );
        return;
    }
    tray::run();
}
