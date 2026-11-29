//! Parte común del servidor de MousePC: lo que es igual en Windows y en Linux.
//!
//! - [`config`]: configuración guardada (PIN, puerto, velocidades).
//! - [`server`]: servidor UDP, PIN y protocolo JSON que habla la app de Android.
//! - [`media`]: volumen por salida de audio y música/video, con un hilo propio.
//! - [`platform`]: lo que cada sistema tiene que implementar (mouse, teclado, audio).

pub mod config;
pub mod media;
pub mod platform;
pub mod server;

pub use config::Config;
pub use server::{Event, Server};

pub const APP: &str = "MousePC";
/// 2: volumen por dispositivo y música/video.
pub const PROTOCOL_VERSION: u32 = 2;

/// Versión del programa (en el CI viene de la etiqueta vX.Y.Z).
pub fn version() -> &'static str {
    option_env!("MOUSEPC_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// IPs de este equipo en la red local (sin 127.x ni 169.254.x).
pub fn local_ips(hostname: &str) -> Vec<String> {
    use std::net::{IpAddr, ToSocketAddrs};
    let mut ips: Vec<String> = (hostname, 0)
        .to_socket_addrs()
        .map(|it| {
            it.filter_map(|a| match a.ip() {
                IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => Some(v4.to_string()),
                _ => None,
            })
            .collect()
        })
        .unwrap_or_default();
    ips.sort();
    ips.dedup();
    ips
}
