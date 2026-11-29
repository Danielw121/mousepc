//! Servidor UDP: descubrimiento, PIN, clientes y protocolo JSON de la app de Android.
//!
//! Mensajes del teléfono: `disc`, `hello{pin,name}`, `ping`, `bye`, `m{dx,dy}`, `c|d|u{b}`,
//! `s{v,h}`, `txt{s}`, `key{k}`, `vol{d,a,v}`, `media{a}`.
//! Respuestas: `here`, `ok|off`, `badpin`, `blocked{secs}`, `auth`, `pong`, `warn`, `st`.

use crate::media::{MediaHub, MediaState, SourceFactory};
use crate::platform::{Button, Input};
use crate::{Config, PROTOCOL_VERSION};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Sin mensajes durante este tiempo, el teléfono se da por desconectado.
pub const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
/// Intentos de PIN fallidos antes de bloquear la IP.
pub const MAX_BAD_PIN: u32 = 5;
pub const BLOCK_TIME: Duration = Duration::from_secs(60);
/// Tiempo entre avisos repetidos de "ventana de administrador".
pub const WARN_EVERY: Duration = Duration::from_secs(15);

/// Avisos para la interfaz (bandeja). Llegan desde otros hilos.
#[derive(Clone, Debug)]
pub enum Event {
    /// Cambió algo del estado (clientes, error, activado).
    Changed,
    /// Hay una ventana al frente que no se puede controlar.
    Blocked(String),
}

struct Client {
    addr: SocketAddr,
    name: String,
    last: Instant,
}

#[derive(Default)]
struct Net {
    sock: Option<Arc<UdpSocket>>,
    clients: Vec<Client>,
    bad_pin: HashMap<IpAddr, (u32, Option<Instant>)>,
    ax: f64,
    ay: f64,
    wx: f64,
    wy: f64,
    held: HashSet<Button>,
    error: Option<String>,
    fg_checked: Option<Instant>,
    last_warn: Option<Instant>,
}

struct Inner {
    cfg: Mutex<Config>,
    net: Mutex<Net>,
    input: Arc<dyn Input>,
    media: MediaHub,
    hostname: String,
    /// Corremos con permisos de administrador: no hace falta avisar de ventanas de admin.
    elevated: bool,
    on_event: Box<dyn Fn(Event) + Send + Sync>,
    running: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// El servidor. Se puede clonar y usar desde cualquier hilo.
#[derive(Clone)]
pub struct Server(Arc<Inner>);

impl Server {
    pub fn new(
        cfg: Config,
        input: Arc<dyn Input>,
        media: SourceFactory,
        hostname: String,
        elevated: bool,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new_cyclic(|weak: &Weak<Inner>| {
            let w = weak.clone();
            Inner {
                cfg: Mutex::new(cfg),
                net: Mutex::new(Net::default()),
                input,
                media: MediaHub::start(media, move |st| {
                    if let Some(i) = w.upgrade() {
                        i.send_state(st);
                    }
                }),
                hostname,
                elevated,
                on_event: Box::new(on_event),
                running: AtomicBool::new(false),
                thread: Mutex::new(None),
            }
        });
        Server(inner)
    }

    // ---- ciclo de vida ----

    /// Abre el puerto y empieza a escuchar.
    pub fn start(&self) -> Result<(), String> {
        let port = self.0.cfg.lock().unwrap().port;
        let sock = UdpSocket::bind(("0.0.0.0", port)).and_then(|s| {
            s.set_broadcast(true)?;
            s.set_read_timeout(Some(Duration::from_millis(500)))?;
            Ok(s)
        });
        let sock = match sock {
            Ok(s) => Arc::new(s),
            Err(e) => {
                let msg = format!("No se pudo abrir el puerto {port}: {e}");
                self.0.net.lock().unwrap().error = Some(msg.clone());
                (self.0.on_event)(Event::Changed);
                return Err(msg);
            }
        };
        {
            let mut net = self.0.net.lock().unwrap();
            net.error = None;
            net.sock = Some(sock.clone());
        }
        self.0.running.store(true, Ordering::SeqCst);
        let inner = self.0.clone();
        let handle = std::thread::Builder::new()
            .name("red".into())
            .spawn(move || inner.run(sock))
            .map_err(|e| e.to_string())?;
        *self.0.thread.lock().unwrap() = Some(handle);
        (self.0.on_event)(Event::Changed);
        Ok(())
    }

    pub fn stop(&self) {
        self.0.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.0.thread.lock().unwrap().take() {
            let _ = h.join();
        }
        let mut net = self.0.net.lock().unwrap();
        net.sock = None;
        self.0.release_all(&mut net);
        net.clients.clear();
        drop(net);
        self.0.media.set_wanted(false);
    }

    pub fn restart(&self) -> Result<(), String> {
        self.stop();
        self.start()
    }

    /// Desconecta a todos los teléfonos (tendrán que volver a mandar el PIN).
    pub fn kick_all(&self) {
        let mut net = self.0.net.lock().unwrap();
        self.0.release_all(&mut net);
        net.clients.clear();
        drop(net);
        self.0.clients_changed(false);
    }

    /// Suelta los botones del mouse que hayan quedado apretados.
    pub fn release_all(&self) {
        let mut net = self.0.net.lock().unwrap();
        self.0.release_all(&mut net);
    }

    // ---- configuración y estado ----

    pub fn config(&self) -> Config {
        self.0.cfg.lock().unwrap().clone()
    }

    /// Cambia y guarda la configuración.
    pub fn update_config(&self, f: impl FnOnce(&mut Config)) -> std::io::Result<()> {
        let mut cfg = self.0.cfg.lock().unwrap();
        f(&mut cfg);
        cfg.save()
    }

    pub fn hostname(&self) -> &str {
        &self.0.hostname
    }

    pub fn error(&self) -> Option<String> {
        self.0.net.lock().unwrap().error.clone()
    }

    pub fn has_clients(&self) -> bool {
        !self.0.net.lock().unwrap().clients.is_empty()
    }

    pub fn client_names(&self) -> Vec<String> {
        self.0.net.lock().unwrap().clients.iter().map(|c| c.name.clone()).collect()
    }

    pub fn status_text(&self) -> String {
        if self.error().is_some() {
            return "Error: puerto ocupado".into();
        }
        if !self.config().enabled {
            return "Desactivado".into();
        }
        let names = self.client_names();
        if names.is_empty() {
            "Esperando conexión…".into()
        } else {
            format!("Conectado: {}", names.join(", "))
        }
    }

    /// Procesa un mensaje como si hubiera llegado por la red (para pruebas).
    pub fn handle_message(&self, msg: &Value, addr: SocketAddr) {
        if let Some(m) = msg.as_object() {
            self.0.handle(m, addr);
        }
    }
}

impl Inner {
    fn run(self: Arc<Self>, sock: Arc<UdpSocket>) {
        let mut buf = [0u8; 8192];
        while self.running.load(Ordering::SeqCst) {
            match sock.recv_from(&mut buf) {
                Ok((n, addr)) => {
                    // Un paquete malo no debe tumbar el servidor.
                    if let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(&buf[..n]) {
                        self.handle(&m, addr);
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                // Windows avisa así cuando un paquete anterior no llegó; se ignora.
                Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            }
            self.expire_clients();
        }
    }

    fn send(&self, addr: SocketAddr, msg: &Value) {
        let sock = self.net.lock().unwrap().sock.clone();
        if let Some(s) = sock {
            let _ = s.send_to(msg.to_string().as_bytes(), addr);
        }
    }

    fn send_state(&self, st: &MediaState) {
        if !self.cfg.lock().unwrap().enabled {
            return;
        }
        let (sock, addrs) = {
            let net = self.net.lock().unwrap();
            (net.sock.clone(), net.clients.iter().map(|c| c.addr).collect::<Vec<_>>())
        };
        let Some(sock) = sock else { return };
        let bytes = st.to_message().to_string();
        for a in addrs {
            let _ = sock.send_to(bytes.as_bytes(), a);
        }
    }

    fn clients_changed(&self, any: bool) {
        self.media.set_wanted(any || !self.net.lock().unwrap().clients.is_empty());
        (self.on_event)(Event::Changed);
    }

    fn release_all(&self, net: &mut Net) {
        for b in net.held.drain() {
            self.input.mouse_button(b, false);
        }
    }

    fn expire_clients(&self) {
        let mut net = self.net.lock().unwrap();
        let before = net.clients.len();
        net.clients.retain(|c| c.last.elapsed() <= CLIENT_TIMEOUT);
        if net.clients.len() == before {
            return;
        }
        if net.clients.is_empty() {
            self.release_all(&mut net);
        }
        drop(net);
        self.clients_changed(false);
    }

    /// Si hay una ventana de administrador al frente, avisa al teléfono y a la bandeja.
    fn check_foreground(&self) {
        if self.elevated {
            return;
        }
        let now = Instant::now();
        {
            let mut net = self.net.lock().unwrap();
            if net.fg_checked.is_some_and(|t| now - t < Duration::from_millis(500)) {
                return;
            }
            net.fg_checked = Some(now);
        }
        let Some(name) = self.input.blocked_foreground() else { return };
        let addrs = {
            let mut net = self.net.lock().unwrap();
            if net.last_warn.is_some_and(|t| now - t <= WARN_EVERY) {
                return;
            }
            net.last_warn = Some(now);
            net.clients.iter().map(|c| c.addr).collect::<Vec<_>>()
        };
        let msg = json!({"t": "warn", "k": "admin", "app": name});
        for a in addrs {
            self.send(a, &msg);
        }
        (self.on_event)(Event::Blocked(name));
    }

    fn handle(&self, m: &Map<String, Value>, addr: SocketAddr) {
        let t = m.get("t").and_then(Value::as_str).unwrap_or("");
        let enabled = self.cfg.lock().unwrap().enabled;

        match t {
            "disc" => {
                let reply = json!({"t": "here", "name": self.hostname, "v": PROTOCOL_VERSION, "enabled": enabled});
                return self.send(addr, &reply);
            }
            "hello" => return self.hello(m, addr, enabled),
            _ => {}
        }

        // El resto solo para teléfonos que ya mandaron el PIN.
        let known = {
            let mut net = self.net.lock().unwrap();
            match net.clients.iter_mut().find(|c| c.addr == addr) {
                Some(c) => {
                    c.last = Instant::now();
                    true
                }
                None => false,
            }
        };
        if !known {
            return self.send(addr, &json!({"t": "auth"})); // la app vuelve a mandar "hello"
        }

        match t {
            "ping" => return self.send(addr, &json!({"t": "pong", "enabled": enabled})),
            "bye" => {
                let mut net = self.net.lock().unwrap();
                net.clients.retain(|c| c.addr != addr);
                if net.clients.is_empty() {
                    self.release_all(&mut net);
                }
                drop(net);
                return self.clients_changed(false);
            }
            _ => {}
        }
        if !enabled {
            return;
        }
        if matches!(t, "m" | "c" | "d" | "u" | "s" | "txt" | "key") {
            self.check_foreground();
        }

        let num = |k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
        let button = || Button::parse(m.get("b").and_then(Value::as_str).unwrap_or("l"));

        match t {
            "vol" | "media" => self.media.command(Value::Object(m.clone())),
            "m" => {
                let speed = self.cfg.lock().unwrap().speed;
                let mut net = self.net.lock().unwrap();
                net.ax += num("dx") * speed;
                net.ay += num("dy") * speed;
                let (ix, iy) = (net.ax.trunc(), net.ay.trunc());
                net.ax -= ix;
                net.ay -= iy;
                drop(net);
                if ix != 0.0 || iy != 0.0 {
                    self.input.mouse_move(ix as i32, iy as i32);
                }
            }
            "c" => {
                if let Some(b) = button() {
                    self.input.mouse_click(b);
                }
            }
            "d" => {
                if let Some(b) = button() {
                    self.net.lock().unwrap().held.insert(b);
                    self.input.mouse_button(b, true);
                }
            }
            "u" => {
                if let Some(b) = button() {
                    self.net.lock().unwrap().held.remove(&b);
                    self.input.mouse_button(b, false);
                }
            }
            "s" => {
                let sp = self.cfg.lock().unwrap().scroll_speed;
                let mut net = self.net.lock().unwrap();
                net.wy += num("v") * sp;
                net.wx += num("h") * sp;
                let (iy, ix) = (net.wy.trunc(), net.wx.trunc());
                net.wy -= iy;
                net.wx -= ix;
                drop(net);
                if iy != 0.0 {
                    self.input.wheel(iy as i32, false);
                }
                if ix != 0.0 {
                    self.input.wheel(ix as i32, true);
                }
            }
            "txt" => {
                let s: String = text("s").chars().take(500).collect();
                self.input.type_text(&s);
            }
            "key" => self.input.press_key(text("k")),
            _ => {}
        }
    }

    fn hello(&self, m: &Map<String, Value>, addr: SocketAddr, enabled: bool) {
        let ip = addr.ip();
        let now = Instant::now();
        let pin = match m.get("pin") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let mut net = self.net.lock().unwrap();
        let (tries, until) = net.bad_pin.get(&ip).copied().unwrap_or((0, None));
        if let Some(u) = until.filter(|u| now < *u) {
            drop(net);
            let secs = (u - now).as_secs();
            return self.send(addr, &json!({"t": "blocked", "secs": secs}));
        }
        if pin != self.cfg.lock().unwrap().pin {
            let tries = tries + 1;
            let entry = if tries >= MAX_BAD_PIN { (0, Some(now + BLOCK_TIME)) } else { (tries, None) };
            net.bad_pin.insert(ip, entry);
            drop(net);
            return self.send(addr, &json!({"t": "badpin"}));
        }
        net.bad_pin.remove(&ip);
        let name: String = match m.get("name").and_then(Value::as_str) {
            Some(n) => n.chars().take(40).collect(),
            None => ip.to_string(),
        };
        match net.clients.iter_mut().find(|c| c.addr == addr) {
            Some(c) => {
                c.name = name;
                c.last = now;
            }
            None => net.clients.push(Client { addr, name, last: now }),
        }
        drop(net);
        self.send(addr, &json!({"t": if enabled { "ok" } else { "off" }, "name": self.hostname}));
        if enabled {
            if let Some(st) = self.media.state() {
                self.send(addr, &st.to_message());
            }
        }
        self.clients_changed(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as M;

    #[derive(Default)]
    struct Rec(M<Vec<String>>);
    impl Input for Rec {
        fn mouse_move(&self, dx: i32, dy: i32) {
            self.0.lock().unwrap().push(format!("move {dx} {dy}"));
        }
        fn mouse_button(&self, b: Button, down: bool) {
            self.0.lock().unwrap().push(format!("{b:?} {down}"));
        }
        fn wheel(&self, a: i32, h: bool) {
            self.0.lock().unwrap().push(format!("wheel {a} {h}"));
        }
        fn press_key(&self, n: &str) {
            self.0.lock().unwrap().push(format!("key {n}"));
        }
        fn type_text(&self, t: &str) {
            self.0.lock().unwrap().push(format!("txt {t}"));
        }
    }

    fn server(rec: Arc<Rec>) -> Server {
        let cfg = Config { pin: "1234".into(), port: 0, speed: 1.5, ..Config::default() };
        Server::new(cfg, rec, Box::new(|| None), "pc".into(), true, |_| {})
    }

    #[test]
    fn pin_and_input() {
        let rec = Arc::new(Rec::default());
        let s = server(rec.clone());
        let a: SocketAddr = "10.0.0.2:4000".parse().unwrap();
        s.handle_message(&json!({"t": "m", "dx": 5, "dy": 0}), a);
        assert!(rec.0.lock().unwrap().is_empty(), "sin PIN no mueve");
        s.handle_message(&json!({"t": "hello", "pin": "0000"}), a);
        assert!(!s.has_clients());
        s.handle_message(&json!({"t": "hello", "pin": "1234", "name": "Pixel"}), a);
        assert_eq!(s.client_names(), vec!["Pixel".to_string()]);
        // 1.5x con restos: 1 -> 1.5 (1), 1 -> 1.5+0.5 (2)
        s.handle_message(&json!({"t": "m", "dx": 1, "dy": 0}), a);
        s.handle_message(&json!({"t": "m", "dx": 1, "dy": 0}), a);
        s.handle_message(&json!({"t": "d", "b": "l"}), a);
        s.handle_message(&json!({"t": "bye"}), a); // suelta el botón
        let log = rec.0.lock().unwrap().clone();
        assert_eq!(log, vec!["move 1 0", "move 2 0", "Left true", "Left false"]);
        assert!(!s.has_clients());
    }

    #[test]
    fn blocks_after_bad_pins() {
        let s = server(Arc::new(Rec::default()));
        let a: SocketAddr = "10.0.0.3:4000".parse().unwrap();
        for _ in 0..MAX_BAD_PIN {
            s.handle_message(&json!({"t": "hello", "pin": "9999"}), a);
        }
        s.handle_message(&json!({"t": "hello", "pin": "1234"}), a);
        assert!(!s.has_clients(), "bloqueado aunque ahora el PIN sea correcto");
    }
}
