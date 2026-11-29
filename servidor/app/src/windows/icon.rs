//! Icono del mouse para la bandeja, dibujado en código (un color por estado).

use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum State {
    Off,
    Idle,
    Connected,
    Error,
}

impl State {
    fn color(self) -> [f32; 3] {
        let hex = match self {
            State::Off => 0x8a8a8a,
            State::Idle => 0x4f8cff,
            State::Connected => 0x2ecc71,
            State::Error => 0xe74c3c,
        };
        [(hex >> 16 & 0xff) as f32 / 255.0, (hex >> 8 & 0xff) as f32 / 255.0, (hex & 0xff) as f32 / 255.0]
    }
}

/// Distancia (en unidades de la cuadrícula de 64) al borde de un rectángulo redondeado.
fn rounded_rect(p: (f32, f32), c: (f32, f32), half: (f32, f32), r: f32) -> f32 {
    let qx = (p.0 - c.0).abs() - (half.0 - r);
    let qy = (p.1 - c.1).abs() - (half.1 - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Distancia al segmento a-b.
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (px, py, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - a.0, b.1 - a.1);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    ((px - bx * h).powi(2) + (py - by * h).powi(2)).sqrt()
}

/// Pinta `rgb` con opacidad `a` encima del píxel (alfa sin premultiplicar).
fn over(px: &mut [f32; 4], rgb: [f32; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let out_a = a + px[3] * (1.0 - a);
    for i in 0..3 {
        px[i] = (rgb[i] * a + px[i] * px[3] * (1.0 - a)) / out_a;
    }
    px[3] = out_a;
}

/// Píxeles BGRA de `size`×`size`.
pub fn render(state: State, size: u32) -> Vec<u8> {
    let scale = size as f32 / 64.0;
    // Cobertura suavizada a partir de la distancia (convertida a píxeles).
    let cover = |d: f32| (0.5 - d * scale).clamp(0.0, 1.0);
    let white = [1.0, 1.0, 1.0];
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let mut px = [0.0f32; 4];
            let body = rounded_rect(p, (32.0, 32.0), (18.0, 28.0), 17.0);
            over(&mut px, white, cover(body)); // borde blanco de 3
            over(&mut px, state.color(), cover(body + 3.0));
            let lines = segment(p, (32.0, 6.0), (32.0, 28.0)).min(segment(p, (16.0, 28.0), (48.0, 28.0))) - 1.5;
            over(&mut px, white, cover(lines));
            if state == State::Off {
                over(&mut px, State::Error.color(), cover(segment(p, (8.0, 56.0), (56.0, 8.0)) - 3.0));
            }
            let b = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[b(px[2]), b(px[1]), b(px[0]), b(px[3])]);
        }
    }
    out
}

pub fn create(state: State, size: u32) -> HICON {
    let pixels = render(state, size);
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32), // de arriba hacia abajo
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return HICON::default();
        };
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
