//! Icono en la bandeja (iconos ocultos, junto al reloj) con su menú.

use super::icon::{self, State};
use super::{admin, audio, hostname, input::WinInput, message_box, settings, APP};
use mousepc_core::{local_ips, Config, Event, Server};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_SERVER_CHANGED: u32 = WM_APP + 2;
pub const WM_SERVER_BLOCKED: u32 = WM_APP + 3;
/// Otra copia de MousePC pide abrir la configuración.
pub const WM_SHOW_SETTINGS: u32 = WM_APP + 4;
/// El instalador pide cerrar MousePC para reemplazarlo.
pub const WM_QUIT_APP: u32 = WM_APP + 5;

/// Si MousePC ya está corriendo, le pide que abra su ventana. `true` si lo encontró.
pub fn show_running_settings() -> bool {
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("MousePCTray"), None) else { return false };
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Le cedemos el permiso de pasar al frente (lo tenemos porque el usuario nos abrió).
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(hwnd), WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0)).is_ok()
    }
}

const ID_TOGGLE: usize = 10;
const ID_KICK: usize = 11;
const ID_SETTINGS: usize = 12;
const ID_ELEVATE: usize = 13;
const ID_QUIT: usize = 14;

pub struct App {
    pub server: Server,
    pub hwnd: HWND,
    blocked: Arc<Mutex<Option<String>>>,
    icons: RefCell<HashMap<State, HICON>>,
    taskbar_created: u32,
}

thread_local! {
    static APP_STATE: OnceCell<Rc<App>> = const { OnceCell::new() };
}

/// El estado del programa (solo desde el hilo de la ventana).
pub fn app() -> Option<Rc<App>> {
    APP_STATE.with(|a| a.get().cloned())
}

fn fill(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    let mut i = 0;
    for u in s.encode_utf16().take(n) {
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

impl App {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    fn state(&self) -> State {
        if self.server.error().is_some() {
            State::Error
        } else if !self.server.config().enabled {
            State::Off
        } else if self.server.has_clients() {
            State::Connected
        } else {
            State::Idle
        }
    }

    fn icon(&self, state: State) -> HICON {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        *self.icons.borrow_mut().entry(state).or_insert_with(|| icon::create(state, size))
    }

    fn add_icon(&self) {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = self.icon(self.state());
        fill(&mut d.szTip, APP);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
        self.refresh();
    }

    pub fn refresh(&self) {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_TIP;
        d.hIcon = self.icon(self.state());
        let admin = if admin::is_admin() { " (administrador)" } else { "" };
        fill(&mut d.szTip, &format!("{APP}{admin} – {}", self.server.status_text()));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    fn notify_blocked(&self, name: &str) {
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_WARNING;
        fill(&mut d.szInfoTitle, "MousePC no puede controlar esta ventana");
        fill(
            &mut d.szInfo,
            &format!(
                "{name} se abrió como administrador y Windows no deja controlarlo desde el teléfono.\n\
                 Clic derecho en el icono de MousePC → Ejecutar como administrador."
            ),
        );
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    fn toggle(&self) {
        let _ = self.server.update_config(|c| c.enabled = !c.enabled);
        if !self.server.config().enabled {
            self.server.release_all();
        }
        self.refresh();
    }

    pub fn quit(&self) {
        settings::close();
        self.server.stop();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn show_menu(&self) {
        let cfg = self.server.config();
        let ips = local_ips(self.server.hostname());
        let ip = if ips.is_empty() { "sin red".to_string() } else { ips.join(", ") };
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let add = |flags: MENU_ITEM_FLAGS, id: usize, text: &str| {
                let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text));
            };
            add(MF_STRING | MF_GRAYED, 0, &self.server.status_text());
            add(MF_STRING | MF_GRAYED, 0, &format!("PIN: {}   ·   Puerto: {}", cfg.pin, cfg.port));
            add(MF_STRING | MF_GRAYED, 0, &format!("IP: {ip}"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(MF_STRING | if cfg.enabled { MF_CHECKED } else { MF_UNCHECKED }, ID_TOGGLE, "Activado");
            add(
                MF_STRING | if self.server.has_clients() { MF_ENABLED } else { MF_GRAYED },
                ID_KICK,
                "Desconectar teléfonos",
            );
            add(MF_STRING, ID_SETTINGS, "Configuración…");
            let _ = SetMenuDefaultItem(menu, ID_SETTINGS as u32, 0);
            if !admin::is_admin() {
                add(MF_STRING, ID_ELEVATE, "Ejecutar como administrador");
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(MF_STRING, ID_QUIT, "Salir");

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            // Sin esto el menú no se cierra al hacer clic afuera.
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            self.command(cmd.0 as usize);
        }
    }

    fn command(&self, id: usize) {
        match id {
            ID_TOGGLE => self.toggle(),
            ID_KICK => self.server.kick_all(),
            ID_SETTINGS => settings::open(self),
            ID_ELEVATE => {
                if admin::relaunch_elevated() {
                    self.quit(); // la copia de administrador toma el relevo
                }
            }
            ID_QUIT => self.quit(),
            _ => {}
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(app) = app() {
        match msg {
            WM_TRAY => {
                match (lp.0 & 0xFFFF) as u32 {
                    WM_LBUTTONUP => settings::open(&app),
                    WM_RBUTTONUP | WM_CONTEXTMENU => app.show_menu(),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_QUIT_APP => {
                app.quit();
                return LRESULT(0);
            }
            WM_SHOW_SETTINGS => {
                settings::open(&app);
                return LRESULT(0);
            }
            WM_SERVER_CHANGED => {
                app.refresh();
                return LRESULT(0);
            }
            WM_SERVER_BLOCKED => {
                if let Some(name) = app.blocked.lock().unwrap().take() {
                    app.notify_blocked(&name);
                }
                return LRESULT(0);
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            m if m == app.taskbar_created => {
                // Explorer se reinició: hay que volver a poner el icono.
                app.add_icon();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn run() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: w!("MousePCTray"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("MousePCTray"),
            w!("MousePC"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            message_box(None, "No se pudo crear la ventana de MousePC.", MB_ICONERROR);
            return;
        };

        // Que una copia sin permisos de administrador pueda pedirle cosas a una con permisos.
        for m in [WM_SHOW_SETTINGS, WM_QUIT_APP] {
            let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
        }

        // El servidor avisa desde otros hilos: se pasa a esta ventana con mensajes.
        let h = hwnd.0 as isize;
        let blocked = Arc::new(Mutex::new(None));
        let b = blocked.clone();
        let server = Server::new(
            Config::load(),
            Arc::new(WinInput),
            Box::new(audio::create),
            hostname(),
            admin::is_admin(),
            move |ev| {
                let hwnd = HWND(h as *mut _);
                let msg = match ev {
                    Event::Changed => WM_SERVER_CHANGED,
                    Event::Blocked(name) => {
                        *b.lock().unwrap() = Some(name);
                        WM_SERVER_BLOCKED
                    }
                };
                let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
            },
        );
        let app = Rc::new(App {
            server,
            hwnd,
            blocked,
            icons: RefCell::new(HashMap::new()),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        });
        APP_STATE.with(|a| {
            let _ = a.set(app.clone());
        });
        app.add_icon();
        if let Err(e) = app.server.start() {
            message_box(None, &format!("{e}\n\nCambia el puerto en Configuración."), MB_ICONERROR);
        }
        app.refresh();
        drop(app);
        if std::env::args().any(|a| a == "--installed") {
            super::install::welcome();
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let dlg = settings::hwnd();
            if let Some(d) = dlg {
                if IsDialogMessageW(d, &msg).as_bool() {
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
