//! Configuración guardada en `config.json` (el mismo archivo que usaba la versión Python,
//! así quien actualiza conserva su PIN).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub port: u16,
    pub pin: String,
    pub speed: f64,
    pub scroll_speed: f64,
    pub enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { port: 5005, pin: String::new(), speed: 1.0, scroll_speed: 1.0, enabled: true }
    }
}

/// Carpeta de configuración: `%APPDATA%\MousePC` en Windows, `~/.config/mousepc` en Linux.
/// `MOUSEPC_CONFIG_DIR` la cambia (para pruebas).
pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MOUSEPC_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    if cfg!(windows) {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home);
        base.join(crate::APP)
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config"));
        base.join("mousepc")
    }
}

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn is_valid_pin(pin: &str) -> bool {
    pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit())
}

/// PIN nuevo al azar de 4 dígitos.
pub fn random_pin() -> String {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    format!("{:04}", u32::from_le_bytes(b) % 10_000)
}

impl Config {
    pub fn path() -> PathBuf {
        config_dir().join("config.json")
    }

    /// Lee la configuración (o la crea) y la guarda con un PIN válido.
    pub fn load() -> Self {
        let mut cfg: Config = std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !is_valid_pin(&cfg.pin) {
            cfg.pin = random_pin();
        }
        if cfg.port < 1024 {
            cfg.port = 5005;
        }
        cfg.speed = cfg.speed.clamp(0.1, 5.0);
        cfg.scroll_speed = cfg.scroll_speed.clamp(0.1, 5.0);
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(Self::path(), json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_python_config() {
        let c: Config =
            serde_json::from_str(r#"{"port": 5006, "pin": "0042", "speed": 1, "scroll_speed": 1.5, "enabled": false}"#)
                .unwrap();
        assert_eq!(c, Config { port: 5006, pin: "0042".into(), speed: 1.0, scroll_speed: 1.5, enabled: false });
        let c: Config = serde_json::from_str(r#"{"pin": null}"#).unwrap_or_default();
        assert_eq!(c.port, 5005);
    }

    #[test]
    fn pins() {
        assert!(is_valid_pin("0123"));
        assert!(!is_valid_pin("123"));
        assert!(!is_valid_pin("12a4"));
        for _ in 0..50 {
            assert!(is_valid_pin(&random_pin()));
        }
    }
}
