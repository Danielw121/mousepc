//! Ventana de configuración (Win32 nativo, con los estilos de Windows 10/11).

use super::icon::{self, State};
use super::tray::App;
use super::{admin, autostart, message_box, APP};
use mousepc_core::config::{is_valid_pin, random_pin};
use mousepc_core::local_ips;
use std::cell::Cell;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_PIN: i32 = 101;
const ID_NEWPIN: i32 = 102;
const ID_PORT: i32 = 103;
const ID_SPEED: i32 = 104;
const ID_SPEED_LBL: i32 = 105;
const ID_SCROLL: i32 = 106;
const ID_SCROLL_LBL: i32 = 107;
const ID_ENABLED: i32 = 108;
const ID_AUTOSTART: i32 = 109;
const ID_ADMIN: i32 = 110;
/// Textos en gris.
const ID_HINT: i32 = 120;
const ID_OK: i32 = IDOK.0;
// Estilos y mensajes que el crate no trae con estos nombres.
const SS_LEFT: u32 = 0;
const SS_NOPREFIX: u32 = 0x80;
const TBM_GETPOS: u32 = WM_USER;
const ID_CANCEL: i32 = IDCANCEL.0;

/// Ancho y alto del contenido, en píxeles a 96 ppp.
const WIDTH: i32 = 460;
const HEIGHT: i32 = 416;

#[derive(Clone, Copy)]
struct Win {
    hwnd: HWND,
    fonts: [HFONT; 3],
    admin_task_before: bool,
    icons: [HICON; 2],
}

thread_local! {
    static WIN: Cell<Option<Win>> = const { Cell::new(None) };
}

pub fn hwnd() -> Option<HWND> {
    WIN.with(|w| w.get()).map(|w| w.hwnd)
}

pub fn close() {
    if let Some(h) = hwnd() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

fn item(id: i32) -> HWND {
    let Some(h) = hwnd() else { return HWND::default() };
    unsafe { GetDlgItem(Some(h), id).unwrap_or_default() }
}

fn text(id: i32) -> String {
    let h = item(id);
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

fn set_text(id: i32, s: &str) {
    unsafe {
        let _ = SetWindowTextW(item(id), &HSTRING::from(s));
    }
}

fn checked(id: i32) -> bool {
    unsafe { SendMessageW(item(id), BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize }
}

fn slider(id: i32) -> f64 {
    unsafe { SendMessageW(item(id), TBM_GETPOS, None, None).0 as f64 / 10.0 }
}

fn update_slider_labels() {
    set_text(ID_SPEED_LBL, &format!("{:.1}x", slider(ID_SPEED)));
    set_text(ID_SCROLL_LBL, &format!("{:.1}x", slider(ID_SCROLL)));
}

pub fn open(app: &App) {
    if let Some(h) = hwnd() {
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    unsafe { create(app) };
}

unsafe fn create(app: &App) {
    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: hinst,
        lpszClassName: w!("MousePCSettings"),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: GetSysColorBrush(COLOR_WINDOW),
        ..Default::default()
    };
    RegisterClassW(&class); // si ya estaba registrada, falla sin problema
    let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
    });

    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let ex = WS_EX_CONTROLPARENT;
    let Ok(hwnd) = CreateWindowExW(
        ex,
        w!("MousePCSettings"),
        &HSTRING::from(format!("{APP} – Configuración")),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        100,
        100,
        None,
        None,
        Some(hinst),
        None,
    ) else {
        return;
    };

    // Todo se dibuja a escala según los ppp del monitor.
    let dpi = GetDpiForWindow(hwnd).max(96);
    let s = |v: i32| v * dpi as i32 / 96;
    let mut rc = RECT { left: 0, top: 0, right: s(WIDTH), bottom: s(HEIGHT) };
    let _ = AdjustWindowRectExForDpi(&mut rc, style, false, ex, dpi);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let mut work = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    let x = work.left + (work.right - work.left - w) / 2;
    let y = work.top + (work.bottom - work.top - h) / 2;
    let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER);

    // Fuente del sistema (Segoe UI) en normal, negrita y negrita grande.
    let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let _ = SystemParametersInfoForDpi(
        SPI_GETNONCLIENTMETRICS.0,
        ncm.cbSize,
        Some(&mut ncm as *mut _ as *mut _),
        0,
        dpi,
    );
    let mut lf = ncm.lfMessageFont;
    let normal = CreateFontIndirectW(&lf);
    lf.lfWeight = FW_BOLD.0 as i32;
    let bold = CreateFontIndirectW(&lf);
    lf.lfHeight = lf.lfHeight * 4 / 3;
    let big = CreateFontIndirectW(&lf);

    let icons = [
        icon::create(State::Idle, GetSystemMetricsForDpi(SM_CXICON, dpi) as u32),
        icon::create(State::Idle, GetSystemMetricsForDpi(SM_CXSMICON, dpi) as u32),
    ];
    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icons[0].0 as isize)));
    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icons[1].0 as isize)));

    let cfg = app.server.config();
    let packaged = autostart::is_packaged();
    let admin_task_before = autostart::admin_task_exists();
    WIN.with(|c| c.set(Some(Win { hwnd, fonts: [normal, bold, big], admin_task_before, icons })));

    let add = |class: PCWSTR, text: &str, style: u32, ex: u32, id: i32, r: (i32, i32, i32, i32), font: HFONT| {
        let child = CreateWindowExW(
            WINDOW_EX_STYLE(ex),
            class,
            &HSTRING::from(text),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            s(r.0),
            s(r.1),
            s(r.2),
            s(r.3),
            Some(hwnd),
            Some(HMENU(id as isize as *mut _)),
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        SendMessageW(child, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        child
    };
    let label = |text: &str, id: i32, r, font| add(w!("STATIC"), text, SS_LEFT | SS_NOPREFIX, 0, id, r, font);
    let tab = WS_TABSTOP.0;
    let check = |text: &str, id: i32, r, on: bool| {
        let c = add(w!("BUTTON"), text, BS_AUTOCHECKBOX as u32 | tab, 0, id, r, normal);
        SendMessageW(c, BM_SETCHECK, Some(WPARAM(if on { BST_CHECKED.0 } else { BST_UNCHECKED.0 } as usize)), None);
        c
    };
    let edit = |text: &str, id: i32, r, limit: usize, font| {
        let e = add(w!("EDIT"), text, ES_NUMBER as u32 | ES_CENTER as u32 | tab, WS_EX_CLIENTEDGE.0, id, r, font);
        SendMessageW(e, EM_LIMITTEXT, Some(WPARAM(limit)), None);
        e
    };
    let trackbar = |id: i32, r, value: f64| {
        let t = add(w!("msctls_trackbar32"), "", TBS_HORZ | TBS_NOTICKS | tab, 0, id, r, normal);
        SendMessageW(t, TBM_SETRANGE, Some(WPARAM(1)), Some(LPARAM(((30 << 16) | 2) as isize)));
        SendMessageW(t, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM((value * 10.0).round() as isize)));
        t
    };

    let ips = local_ips(app.server.hostname());
    let mut y = 16;
    label("Conecta el teléfono a la misma red WiFi que este PC.", ID_HINT, (16, y, 428, 20), normal);
    y += 32;
    label("IP de este PC:", 0, (16, y, 150, 20), normal);
    label(if ips.is_empty() { "sin red".into() } else { ips.join(", ") }.as_str(), 0, (170, y - 1, 274, 22), bold);
    y += 34;
    label("PIN (4 dígitos):", 0, (16, y + 4, 150, 20), normal);
    edit(&cfg.pin, ID_PIN, (170, y, 76, 28), 4, big);
    add(w!("BUTTON"), "Generar otro", BS_PUSHBUTTON as u32 | tab, 0, ID_NEWPIN, (256, y, 120, 28), normal);
    y += 40;
    label("Puerto UDP:", 0, (16, y + 3, 150, 20), normal);
    edit(&cfg.port.to_string(), ID_PORT, (170, y, 76, 26), 5, normal);
    y += 40;
    label("Velocidad del puntero:", 0, (16, y + 4, 150, 20), normal);
    trackbar(ID_SPEED, (164, y, 220, 30), cfg.speed);
    label("", ID_SPEED_LBL, (390, y + 4, 54, 20), normal);
    y += 36;
    label("Velocidad del scroll:", 0, (16, y + 4, 150, 20), normal);
    trackbar(ID_SCROLL, (164, y, 220, 30), cfg.scroll_speed);
    label("", ID_SCROLL_LBL, (390, y + 4, 54, 20), normal);
    update_slider_labels();
    y += 46;
    check("Control activado", ID_ENABLED, (16, y, 428, 22), cfg.enabled);
    y += 28;
    check("Iniciar con Windows", ID_AUTOSTART, (16, y, 428, 22), autostart::enabled());
    y += 28;
    if !packaged {
        let a = check(
            "…como administrador (controla también ventanas de administrador)",
            ID_ADMIN,
            (38, y, 406, 22),
            admin_task_before,
        );
        let _ = EnableWindow(a, admin::is_admin() || admin_task_before);
        y += 24;
        label(
            if admin::is_admin() {
                "Ahora corre como administrador."
            } else {
                "Para activarlo, abre MousePC como administrador desde el menú del icono."
            },
            ID_HINT,
            (38, y, 406, 20),
            normal,
        );
    }
    let by = HEIGHT - 16 - 30;
    label(&format!("Versión {}", mousepc_core::version()), ID_HINT, (16, by + 7, 150, 20), normal);
    add(w!("BUTTON"), "Cancelar", BS_PUSHBUTTON as u32 | tab, 0, ID_CANCEL, (WIDTH - 16 - 100 - 8 - 100, by, 100, 30), normal);
    add(w!("BUTTON"), "Guardar", BS_DEFPUSHBUTTON as u32 | tab, 0, ID_OK, (WIDTH - 16 - 100, by, 100, 30), normal);

    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(Some(item(ID_PIN)));
}

fn save() {
    let Some(app) = super::tray::app() else { return };
    let Some(win) = WIN.with(|w| w.get()) else { return };
    let owner = Some(win.hwnd);
    let pin = text(ID_PIN).trim().to_string();
    if !is_valid_pin(&pin) {
        message_box(owner, "El PIN debe tener 4 dígitos.", MB_ICONERROR);
        return;
    }
    let port = match text(ID_PORT).trim().parse::<u16>() {
        Ok(p) if p >= 1024 => p,
        _ => {
            message_box(owner, "Puerto inválido (1024–65535).", MB_ICONERROR);
            return;
        }
    };
    let server = &app.server;
    let old = server.config();
    let port_changed = port != old.port || server.error().is_some();
    let pin_changed = pin != old.pin;
    let enabled = checked(ID_ENABLED);
    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    let (speed, scroll) = (round2(slider(ID_SPEED)), round2(slider(ID_SCROLL)));
    if let Err(e) = server.update_config(|c| {
        c.pin = pin;
        c.port = port;
        c.speed = speed;
        c.scroll_speed = scroll;
        c.enabled = enabled;
    }) {
        message_box(owner, &format!("No se pudo guardar la configuración: {e}"), MB_ICONWARNING);
    }

    let want = checked(ID_AUTOSTART);
    let want_admin = want && checked(ID_ADMIN);
    if want != autostart::enabled() || want_admin != win.admin_task_before {
        if let Err(e) = autostart::set(want, want_admin) {
            message_box(owner, &format!("No se pudo cambiar el inicio automático: {e}"), MB_ICONWARNING);
        }
    }
    if port_changed {
        if let Err(e) = server.restart() {
            message_box(owner, &e, MB_ICONERROR);
        }
    } else if pin_changed {
        server.kick_all(); // los teléfonos tendrán que usar el PIN nuevo
    }
    if !enabled {
        server.release_all();
    }
    app.refresh();
    close();
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = (wp.0 & 0xFFFF) as i32;
                match id {
                    ID_OK => save(),
                    ID_CANCEL => close(),
                    ID_NEWPIN => set_text(ID_PIN, &random_pin()),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_HSCROLL => {
                update_slider_labels();
                return LRESULT(0);
            }
            WM_CTLCOLORSTATIC => {
                // Fondo igual al de la ventana; los textos de ayuda en gris.
                let hdc = HDC(wp.0 as *mut _);
                let child = HWND(lp.0 as *mut _);
                SetBkColor(hdc, COLORREF(GetSysColor(COLOR_WINDOW)));
                let color = if GetDlgCtrlID(child) == ID_HINT { COLORREF(0x555555) } else { COLORREF(GetSysColor(COLOR_WINDOWTEXT)) };
                SetTextColor(hdc, color);
                return LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize);
            }
            WM_CLOSE => {
                close();
                return LRESULT(0);
            }
            WM_DESTROY => {
                if let Some(w) = WIN.with(|c| c.take()) {
                    for f in w.fonts {
                        let _ = DeleteObject(f.into());
                    }
                    for i in w.icons {
                        let _ = DestroyIcon(i);
                    }
                }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
