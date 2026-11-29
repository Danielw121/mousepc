//! MousePC: el programa que corre en el PC y recibe lo que manda el teléfono.
//! Cada sistema tiene su módulo; la parte común está en `mousepc-core`.

// Sin ventana de consola en Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

fn main() {
    #[cfg(windows)]
    windows::main();
    #[cfg(not(windows))]
    eprintln!("MousePC todavía no está disponible para este sistema.");
}
