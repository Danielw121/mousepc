//! Iniciar con Windows.
//!
//! - Instalado desde la Microsoft Store (paquete MSIX): la "tarea de inicio" del paquete
//!   (`MousePCStartup` en el manifiesto). El usuario también la ve en el Administrador de
//!   tareas. Iniciar como administrador no se puede en ese modo.
//! - Versión ZIP: la clave `Run` del registro, o una tarea programada para iniciar como
//!   administrador sin que Windows pregunte.

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "MousePC";
/// Tarea programada para iniciar como administrador (mismo nombre que la versión Python).
const TASK_NAME: &str = "MousePC";
/// Id de la tarea de inicio en el manifiesto MSIX.
const STARTUP_TASK_ID: &str = "MousePCStartup";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// MousePC está instalado como paquete (Microsoft Store / MSIX).
pub fn is_packaged() -> bool {
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| {
        let mut len = 0u32;
        let r = unsafe { GetCurrentPackageFullName(&mut len, None) };
        r != APPMODEL_ERROR_NO_PACKAGE
    })
}

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

fn launch_command() -> String {
    format!("\"{}\"", exe())
}

/// Valor `Run` del registro apuntando a `exe` (para el instalador).
pub fn set_run_entry(exe: &std::path::Path) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    k.set_value(VALUE, &format!("\"{}\"", exe.display())).map_err(|e| e.to_string())
}

/// Quita el inicio con Windows (registro y, si se puede, la tarea de administrador).
/// `false` si la tarea de administrador quedó porque hacen falta permisos.
pub fn remove_all() -> bool {
    let _ = set_run_key(false);
    !admin_task_exists() || schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]).is_ok_and(|o| o.status.success())
}

// ---- paquete MSIX ----

/// Las llamadas WinRT se hacen en un hilo aparte (COM multihilo) para no trabar la ventana.
fn on_mta<T: Send + 'static>(f: impl FnOnce() -> windows::core::Result<T> + Send + 'static) -> Result<T, String> {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        f()
    })
    .join()
    .map_err(|_| "error interno".to_string())?
    .map_err(|e| e.message())
}

fn task_state() -> Result<StartupTaskState, String> {
    on_mta(|| StartupTask::GetAsync(&STARTUP_TASK_ID.into())?.join()?.State())
}

// ---- versión ZIP ----

fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("schtasks").args(args).creation_flags(CREATE_NO_WINDOW).output()
}

pub fn admin_task_exists() -> bool {
    !is_packaged() && schtasks(&["/Query", "/TN", TASK_NAME]).is_ok_and(|o| o.status.success())
}

fn run_key_exists() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(VALUE))
        .is_ok()
}

fn set_run_key(on: bool) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    if on {
        k.set_value(VALUE, &launch_command()).map_err(|e| e.to_string())
    } else {
        let _ = k.delete_value(VALUE);
        Ok(())
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn create_admin_task() -> Result<(), String> {
    let user = xml_escape(&format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    ));
    // Sin límite de tiempo y también con batería (los valores por defecto de Windows lo cortarían).
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Inicia MousePC como administrador al entrar a Windows.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType>
    <RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command></Exec></Actions>
</Task>
"#,
        xml_escape(&exe())
    );
    let path = std::env::temp_dir().join(format!("mousepc-task-{}.xml", std::process::id()));
    let mut bytes = vec![0xFF, 0xFE]; // UTF-16 LE con BOM, como pide schtasks
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let r = schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &path.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&path);
    let o = r.map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr }).trim().to_string();
        Err(if msg.is_empty() { "schtasks falló".into() } else { msg })
    }
}

// ---- lo que usa la ventana de configuración ----

pub fn enabled() -> bool {
    if is_packaged() {
        return matches!(task_state(), Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy));
    }
    run_key_exists() || admin_task_exists()
}

/// Inicio con Windows: normal, o como administrador (solo versión ZIP).
pub fn set(on: bool, admin: bool) -> Result<(), String> {
    if is_packaged() {
        return on_mta(move || {
            let task = StartupTask::GetAsync(&STARTUP_TASK_ID.into())?.join()?;
            if on {
                task.RequestEnableAsync()?.join()
            } else {
                task.Disable()?;
                task.State()
            }
        })
        .and_then(|state| match (on, state) {
            (true, StartupTaskState::DisabledByUser) => Err(
                "Lo desactivaste en el Administrador de tareas. Actívalo ahí: Aplicaciones de inicio → MousePC.".into(),
            ),
            (true, StartupTaskState::DisabledByPolicy) => {
                Err("Una directiva de este equipo no deja que MousePC inicie con Windows.".into())
            }
            _ => Ok(()),
        });
    }
    if on && admin {
        if !super::admin::is_admin() {
            return Err("Para iniciar como administrador, primero abre MousePC como administrador \
                        (menú del icono → Ejecutar como administrador)."
                .into());
        }
        create_admin_task()?;
        return set_run_key(false);
    }
    if admin_task_exists() {
        let ok = schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]).is_ok_and(|o| o.status.success());
        if !ok {
            return Err("Para quitar el inicio como administrador, abre MousePC como administrador.".into());
        }
    }
    set_run_key(on)
}
