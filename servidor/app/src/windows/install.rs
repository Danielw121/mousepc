//! Instalador integrado: el mismo `MousePC-Windows.exe` que se descarga de la web se instala,
//! se actualiza y se desinstala solo (sin permisos de administrador, solo para el usuario).
//!
//! - Instalado en `%LOCALAPPDATA%\Programs\MousePC\MousePC.exe`.
//! - Accesos en el menú Inicio y el escritorio.
//! - Registrado en Configuración → Aplicaciones (desinstala con `MousePC.exe --uninstall`).
//!
//! No se usa cuando corre empaquetado (Microsoft Store) ni en modo de pruebas.

use super::{autostart, dev_mode, message_box, tray, APP};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MousePC";
const EXE_NAME: &str = "MousePC.exe";
const MUTEX: &str = "Local\\MousePC_single_instance";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ID_INSTALL: i32 = 100;
const ID_PORTABLE: i32 = 101;

fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join(APP)
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    norm(a).to_string_lossy().eq_ignore_ascii_case(&norm(b).to_string_lossy())
}

/// Versión instalada (de Configuración → Aplicaciones), si hay una de este programa.
fn installed_version() -> Option<String> {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(UNINSTALL_KEY, KEY_READ).ok()?;
    let loc: String = k.get_value("InstallLocation").ok()?;
    if !Path::new(&loc).join(EXE_NAME).is_file() {
        return None; // p. ej. la versión Python anterior
    }
    k.get_value("DisplayVersion").ok()
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

fn shortcut_paths() -> Vec<PathBuf> {
    [FOLDERID_Programs, FOLDERID_Desktop]
        .iter()
        .filter_map(known_folder)
        .map(|d| d.join(format!("{APP}.lnk")))
        .collect()
}

fn make_shortcut(lnk: &Path, exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        if let Some(dir) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(w!("Controlar el mouse del PC desde el teléfono"))?;
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

fn dir_size_kb(dir: &Path) -> u32 {
    std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok()?.metadata().ok()).map(|m| m.len()).sum::<u64>())
        .unwrap_or(0) as u32
        / 1024
}

fn register(dir: &Path, exe: &Path) -> std::io::Result<()> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY)?;
    let exe_s = exe.display().to_string();
    k.set_value("DisplayName", &APP)?;
    k.set_value("DisplayVersion", &mousepc_core::version())?;
    k.set_value("Publisher", &APP)?;
    k.set_value("DisplayIcon", &format!("{exe_s},0"))?;
    k.set_value("InstallLocation", &dir.display().to_string())?;
    k.set_value("UninstallString", &format!("\"{exe_s}\" --uninstall"))?;
    k.set_value("URLInfoAbout", &"https://danielw121.github.io/mousepc/")?;
    k.set_value("NoModify", &1u32)?;
    k.set_value("NoRepair", &1u32)?;
    k.set_value("EstimatedSize", &dir_size_kb(dir))
}

/// MousePC está abierto (cualquier versión).
fn running() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(MUTEX)) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Cierra el MousePC que esté abierto. `false` si no se pudo.
fn close_running(interactive: bool) -> bool {
    if !running() {
        return true;
    }
    loop {
        unsafe {
            if let Ok(h) = FindWindowW(w!("MousePCTray"), None) {
                let _ = PostMessageW(Some(h), tray::WM_QUIT_APP, WPARAM(0), LPARAM(0));
            }
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !running() {
                std::thread::sleep(Duration::from_millis(300)); // que suelte el .exe
                return true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if !interactive {
            return false;
        }
        // Una versión anterior (Python) no entiende el aviso: que la cierre el usuario.
        let r = unsafe {
            MessageBoxW(
                None,
                w!("Hay un MousePC abierto que no se pudo cerrar solo.\n\nCiérralo: clic derecho en su icono junto al reloj → Salir. Después presiona Reintentar."),
                &HSTRING::from(APP),
                MB_RETRYCANCEL | MB_ICONWARNING,
            )
        };
        if r != IDRETRY {
            return false;
        }
        if !running() {
            return true;
        }
    }
}

/// Restos de la versión Python en la misma carpeta (runtime\ y app\).
fn remove_python_leftovers(dir: &Path) {
    if dir.join("app").join("mousepc_server.py").is_file() {
        let _ = std::fs::remove_dir_all(dir.join("app"));
        let _ = std::fs::remove_dir_all(dir.join("runtime"));
    }
}

struct Choice {
    button: i32,
    checked: bool,
}

fn task_dialog(
    main: &str,
    content: &str,
    buttons: &[(i32, &str)],
    verification: Option<(&str, bool)>,
    icon: PCWSTR,
) -> Choice {
    let main = HSTRING::from(main);
    let content = HSTRING::from(content);
    let title = HSTRING::from(APP);
    let texts: Vec<HSTRING> = buttons.iter().map(|(_, t)| HSTRING::from(*t)).collect();
    let btns: Vec<TASKDIALOG_BUTTON> = buttons
        .iter()
        .zip(&texts)
        .map(|((id, _), t)| TASKDIALOG_BUTTON { nButtonID: *id, pszButtonText: PCWSTR(t.as_ptr()) })
        .collect();
    let verif = verification.map(|(t, _)| HSTRING::from(t));
    let mut flags = TDF_USE_COMMAND_LINKS | TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW;
    if verification.is_some_and(|(_, on)| on) {
        flags |= TDF_VERIFICATION_FLAG_CHECKED;
    }
    let cfg = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: flags,
        dwCommonButtons: if buttons.is_empty() { TDCBF_OK_BUTTON } else { TDCBF_CANCEL_BUTTON },
        pszWindowTitle: PCWSTR(title.as_ptr()),
        Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: icon },
        pszMainInstruction: PCWSTR(main.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: btns.len() as u32,
        pButtons: btns.as_ptr(),
        nDefaultButton: buttons.first().map(|b| b.0).unwrap_or(0),
        pszVerificationText: verif.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        ..Default::default()
    };
    let mut button = IDCANCEL.0;
    let mut checked = windows::core::BOOL(0);
    unsafe {
        let _ = TaskDialogIndirect(&cfg, Some(&mut button), None, Some(&mut checked));
    }
    Choice { button, checked: checked.as_bool() }
}

/// Si el programa se abrió desde fuera de su carpeta (p. ej. Descargas), ofrece instalarlo
/// o actualizarlo. `true` si ya no hay que seguir (se instaló y abrió, o se canceló).
pub fn offer() -> bool {
    if autostart::is_packaged() || dev_mode() || std::env::args().any(|a| a == "--replace" || a == "--portable") {
        return false;
    }
    let Ok(me) = std::env::current_exe() else { return false };
    let dir = install_dir();
    let target = dir.join(EXE_NAME);
    if same_path(&me, &target) {
        return false; // ya es el instalado
    }
    let new = mousepc_core::version();
    let installed = installed_version();

    // La misma versión ya está instalada: abrir esa.
    if installed.as_deref() == Some(new) && target.is_file() {
        let _ = std::process::Command::new(&target).spawn();
        return true;
    }

    let (main, button) = match &installed {
        Some(old) => (format!("¿Actualizar MousePC {old} a la versión {new}?"), "Actualizar\nSe mantienen tu PIN y tus ajustes"),
        None => (format!("¿Instalar MousePC {new} en este PC?"), "Instalar\nRecomendado"),
    };
    let choice = task_dialog(
        &main,
        "MousePC recibe lo que haces en la app del teléfono y lo convierte en mouse, teclado, \
         volumen y controles de música. Se instala solo para tu usuario, sin permisos de \
         administrador, con accesos en el menú Inicio y en el escritorio. Se desinstala desde \
         Configuración → Aplicaciones.",
        &[(ID_INSTALL, button), (ID_PORTABLE, "Abrir sin instalar\nSolo esta vez, desde esta carpeta")],
        Some(("Iniciar MousePC con Windows", installed.is_none() || autostart::enabled())),
        TD_INFORMATION_ICON,
    );
    match choice.button {
        ID_PORTABLE => return false,
        ID_INSTALL => {}
        _ => return true,
    }

    if let Err(e) = install(&me, choice.checked, true) {
        message_box(None, &e, MB_ICONERROR);
        return true;
    }
    let _ = std::process::Command::new(install_dir().join(EXE_NAME)).arg("--installed").spawn();
    true
}

/// Copia el programa, crea los accesos, lo registra en Aplicaciones y el inicio con Windows.
/// `interactive`: si hay un MousePC viejo que no se cierra solo, pregunta al usuario.
fn install(me: &Path, autostart_on: bool, interactive: bool) -> Result<(), String> {
    let dir = install_dir();
    let target = dir.join(EXE_NAME);
    if !close_running(interactive) {
        return Err("MousePC sigue abierto; ciérralo e inténtalo de nuevo.".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    let mut copied = std::fs::copy(me, &target);
    for _ in 0..10 {
        if copied.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300)); // el .exe anterior aún se está cerrando
        copied = std::fs::copy(me, &target);
    }
    copied.map_err(|e| format!("No se pudo copiar MousePC a {}: {e}", dir.display()))?;
    remove_python_leftovers(&dir);
    for lnk in shortcut_paths() {
        let _ = make_shortcut(&lnk, &target);
    }
    register(&dir, &target).map_err(|e| format!("No se pudo registrar en Aplicaciones: {e}"))?;
    autostart::remove_all(); // también quita una tarea vieja que apunte a otro lado
    if autostart_on {
        autostart::set_run_entry(&target)?;
    }
    Ok(())
}

/// `MousePC-Windows.exe --install [--autostart]`: instala sin preguntar (para varios PCs).
/// Termina con código 0 si salió bien.
pub fn install_silent() -> i32 {
    let Ok(me) = std::env::current_exe() else { return 1 };
    let autostart_on = std::env::args().any(|a| a == "--autostart");
    match install(&me, autostart_on, false) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// `MousePC.exe --uninstall` (desde Configuración → Aplicaciones).
/// Con `--quiet` no pregunta nada (`--purge` borra también la configuración).
pub fn uninstall() {
    let quiet = std::env::args().any(|a| a == "--quiet");
    let purge = if quiet {
        std::env::args().any(|a| a == "--purge")
    } else {
        let choice = task_dialog(
            "¿Desinstalar MousePC?",
            "Se cierra MousePC y se quitan el programa, sus accesos directos y el inicio con Windows.",
            &[(ID_INSTALL, "Desinstalar")],
            Some(("Borrar también la configuración (PIN y ajustes)", false)),
            TD_WARNING_ICON,
        );
        if choice.button != ID_INSTALL {
            return;
        }
        choice.checked
    };
    if !close_running(!quiet) {
        return;
    }
    let task_left = !autostart::remove_all();
    for lnk in shortcut_paths() {
        let _ = std::fs::remove_file(lnk);
    }
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL_KEY);
    if purge {
        let _ = std::fs::remove_dir_all(mousepc_core::config::config_dir());
    }
    // Este mismo .exe está en uso: la carpeta se borra unos segundos después de cerrar.
    let dir = install_dir();
    if dir.join(EXE_NAME).is_file() {
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/c ping 127.0.0.1 -n 3 >nul & rmdir /s /q \"{}\"", dir.display()))
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    if quiet {
        return;
    }
    let mut msg = "MousePC se desinstaló.".to_string();
    if task_left {
        msg += "

Quedó la tarea \"MousePC\" para iniciar como administrador: bórrala desde el                 Programador de tareas (necesita permisos de administrador).";
    }
    message_box(None, &msg, MB_ICONINFORMATION);
}

/// Primera vez después de instalar: avisa dónde quedó.
pub fn welcome() {
    task_dialog(
        "MousePC está listo",
        "Quedó en los iconos ocultos de la barra de tareas (la flechita ^ junto al reloj): azul \
         esperando, verde con el teléfono conectado. Clic derecho en el icono para ver el PIN y la \
         configuración.\n\nAbre la app MousePC en el teléfono, conectado a la misma WiFi, y \
         elige este PC. Si Windows pregunta por el firewall, presiona Permitir.",
        &[],
        None,
        TD_INFORMATION_ICON,
    );
}
