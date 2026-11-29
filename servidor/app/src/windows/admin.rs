//! Ventanas de administrador.
//!
//! Windows no deja que un programa normal mande clics/teclas a una ventana que corre como
//! administrador (p. ej. el Administrador de tareas). Lo detectamos para avisar, y MousePC
//! puede volver a abrirse como administrador.

use std::sync::OnceLock;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Nivel de integridad del proceso (0x2000 normal, 0x3000 administrador).
fn integrity(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut tok = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut tok).ok()?;
        let tok = Handle(tok);
        let mut need = 0u32;
        let _ = GetTokenInformation(tok.0, TokenIntegrityLevel, None, 0, &mut need);
        if need == 0 {
            return None;
        }
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        GetTokenInformation(tok.0, TokenIntegrityLevel, Some(buf.as_mut_ptr().cast()), need, &mut need).ok()?;
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(sid, count as u32 - 1))
    }
}

fn own_integrity() -> u32 {
    static OWN: OnceLock<u32> = OnceLock::new();
    *OWN.get_or_init(|| integrity(unsafe { GetCurrentProcess() }).unwrap_or(0x2000))
}

/// MousePC corre como administrador.
pub fn is_admin() -> bool {
    static ADMIN: OnceLock<bool> = OnceLock::new();
    *ADMIN.get_or_init(|| unsafe { IsUserAnAdmin().as_bool() })
}

/// Nombre del programa al frente si Windows no nos deja controlarlo; `None` si se puede.
pub fn blocked_foreground() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        // Sin datos: mejor no avisar de más.
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let level = integrity(h.0)?;
        if level <= own_integrity() {
            return None;
        }
        let mut buf = [0u16; 260];
        let mut n = buf.len() as u32;
        let name = match QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n) {
            Ok(()) => {
                let path = String::from_utf16_lossy(&buf[..n as usize]);
                path.rsplit('\\').next().unwrap_or(&path).to_string()
            }
            Err(_) => "una ventana de administrador".into(),
        };
        Some(name)
    }
}

/// Abre MousePC como administrador (Windows pregunta). `true` si el usuario aceptó.
pub fn relaunch_elevated() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let r = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("runas"),
            &HSTRING::from(exe.as_os_str()),
            &HSTRING::from("--replace"),
            None,
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}
