//
// Personal and Educational Free License (PEF License / PEFL)
// Version 1.0 - 2026-05-26
// Copyright (c) 2026 Rubens Rainelli
//
// Contact Details:
//   Email: rubens@rainelli.it
//   GitHub: https://github.com/RubensRainelli/
//   Tel: (+39) 342 811 5882
//
// Personal and educational free use permitted.
// Corporate, business or enterprise use prohibited without written authorization and fee.
// The full license can be found in the LICENSE file.
//

//! Server del daemon: socket UNIX, fallback TCP e mailbox su file.
//!
//! - UNIX: `$XDG_RUNTIME_DIR/umbriel-fz.sock` (override `UMBRIEL_FZ_SOCKET`).
//! - TCP fallback: `127.0.0.1` porta effimera, scritta in
//!   `$XDG_RUNTIME_DIR/umbriel-fz/port` (permessi 0600).
//! - Mailbox: `$XDG_RUNTIME_DIR/umbriel-fz/mailbox/` (override
//!   `UMBRIEL_FZ_MAILBOX`, fallback `/tmp/umbriel-fz/mailbox`):
//!   - legge `req-<id>.json` (il plugin li scrive con tmp+rename),
//!     li cancella dopo il consumo e scrive `resp-<id>.json`;
//!   - scrive eventi push in `evt-<n>.json` (fallback del bridge Luau).

use crate::log;
use crate::store::Store;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Tipo del gestore richieste: req JSON → resp JSON (stesso `id`).
pub type Handler = Arc<dyn Fn(&Value) -> Value + Send + Sync>;

/// Hub per gli eventi push: broadcast verso i client socket + file mailbox.
#[derive(Clone)]
pub struct Hub {
    clients: Arc<Mutex<Vec<Sender<Value>>>>,
    mailbox_dir: PathBuf,
    evt_counter: Arc<AtomicU64>,
}

impl Hub {
    pub fn new(mailbox_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&mailbox_dir);
        Self {
            clients: Arc::new(Mutex::new(Vec::new())),
            mailbox_dir,
            evt_counter: Arc::new(AtomicU64::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
            )),
        }
    }

    pub fn mailbox_dir(&self) -> &Path {
        &self.mailbox_dir
    }

    fn register(&self, tx: Sender<Value>) {
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).push(tx);
    }

    /// Push evento verso i client socket persistenti + mailbox (evt-<n>.json).
    pub fn push_event(&self, event: &str, payload: Value) {
        let msg = json!({ "event": event, "payload": payload });
        {
            let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            clients.retain(|tx| tx.send(msg.clone()).is_ok());
        }
        // File mailbox per il plugin Luau (fallback del bridge).
        let n = self.evt_counter.fetch_add(1, Ordering::Relaxed);
        let path = self.mailbox_dir.join(format!("evt-{}.json", n));
        if let Err(e) = Store::write_json_atomic(&path, &json!({ "event": event, "payload": payload })) {
            log::warn(&format!("scrivo evt file {}: {}", path.display(), e));
        }
        self.cleanup_mailbox();
    }

    /// Se la mailbox accumula troppi evt (plugin assente), elimina i più vecchi.
    fn cleanup_mailbox(&self) {
        let entries = match fs::read_dir(&self.mailbox_dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        let mut evt_files: Vec<(u64, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                let id = name
                    .strip_prefix("evt-")
                    .and_then(|n| n.strip_suffix(".json"))?
                    .parse::<u64>()
                    .ok()?;
                Some((id, entry.path()))
            })
            .collect();
        if evt_files.len() > 64 {
            evt_files.sort_by_key(|(id, _)| *id);
            let to_remove = evt_files.len() - 32;
            for (_, path) in evt_files.into_iter().take(to_remove) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

/// Percorso della mailbox (allineato a plugin/transport.luau).
pub fn mailbox_dir() -> PathBuf {
    if let Ok(p) = std::env::var("UMBRIEL_FZ_MAILBOX") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(xdg).join("umbriel-fz/mailbox")
}

/// Percorso del socket UNIX del daemon (override `UMBRIEL_FZ_SOCKET`).
pub fn daemon_socket_path() -> PathBuf {
    if let Ok(p) = std::env::var("UMBRIEL_FZ_SOCKET") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(xdg).join("umbriel-fz.sock")
}

/// Avvia i tre server (UNIX, TCP, mailbox). Blocca finché il listener vive.
pub fn run_servers(hub: Hub, handler: Handler) {
    // --- Mailbox ---
    let hub_mb = hub.clone();
    let handler_mb = handler.clone();
    std::thread::Builder::new()
        .name("fz-mailbox".into())
        .spawn(move || mailbox_loop(&hub_mb, handler_mb))
        .expect("spawn mailbox");

    // --- UNIX ---
    let sock_path = daemon_socket_path();
    // Rimuove un socket stale (se nessun daemon risponde).
    if sock_path.exists() {
        // Prova a connettersi: se risponde, un altro daemon è attivo.
        match UnixStream::connect(&sock_path) {
            Ok(mut s) => {
                s.set_read_timeout(Some(Duration::from_millis(150))).ok();
                let _ = s.write_all(b"{\"cmd\":\"ping\"}\n");
                let mut probe = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                match probe.read_line(&mut line) {
                    Ok(_) => {
                        eprintln!(
                            "umbriel-fz: un daemon è già in esecuzione su {} — esco",
                            sock_path.display()
                        );
                        std::process::exit(1);
                    }
                    Err(_) => {
                        // Socket stale: rimuovi e riprendi.
                        let _ = fs::remove_file(&sock_path);
                    }
                }
            }
            Err(_) => {
                let _ = fs::remove_file(&sock_path);
            }
        }
    }
    let listener = match UnixListener::bind(&sock_path) {
        Ok(l) => l,
        Err(e) => {
            log::error(&format!("bind {}: {}", sock_path.display(), e));
            std::process::exit(1);
        }
    };
    log::info(&format!("socket UNIX: {}", sock_path.display()));

    let hub_u = hub.clone();
    let handler_u = handler.clone();
    std::thread::Builder::new()
        .name("fz-unix".into())
        .spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        let hub = hub_u.clone();
                        let handler = handler_u.clone();
                        std::thread::Builder::new()
                            .name("fz-client".into())
                            .spawn(move || {
                                if let Err(e) = serve_stream(stream, &hub, &handler) {
                                    log::debug(&format!("client UNIX: {}", e));
                                }
                            })
                            .ok();
                    }
                    Err(e) => log::warn(&format!("accept UNIX: {}", e)),
                }
            }
        })
        .expect("spawn unix listener");

    // --- TCP fallback ---
    let tcp_listener = match std::net::TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            log::warn(&format!("bind TCP 127.0.0.1:0 fallito (fallback non disponibile): {}", e));
            return;
        }
    };
    let port = tcp_listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let port_dir = PathBuf::from(
        std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string()),
    )
    .join("umbriel-fz");
    let _ = fs::create_dir_all(&port_dir);
    let port_file = port_dir.join("port");
    if let Err(e) = fs::write(&port_file, port.to_string()) {
        log::warn(&format!("scrivo {}: {}", port_file.display(), e));
    } else {
        let _ = fs::set_permissions(&port_file, fs::Permissions::from_mode(0o600));
        log::info(&format!("TCP fallback 127.0.0.1:{} (porta in {})", port, port_file.display()));
    }

    let hub_t = hub.clone();
    let handler_t = handler.clone();
    std::thread::Builder::new()
        .name("fz-tcp".into())
        .spawn(move || {
            for stream in tcp_listener.incoming() {
                match stream {
                    Ok(stream) => {
                        stream.set_nonblocking(false).ok();
                        let hub = hub_t.clone();
                        let handler = handler_t.clone();
                        std::thread::Builder::new()
                            .name("fz-client".into())
                            .spawn(move || {
                                if let Err(e) = serve_tcp_stream(stream, &hub, &handler) {
                                    log::debug(&format!("client TCP: {}", e));
                                }
                            })
                            .ok();
                    }
                    Err(e) => log::warn(&format!("accept TCP: {}", e)),
                }
            }
        })
        .expect("spawn tcp listener");
}

/// Serve una connessione UNIX (JSON-line, req/resp con id + eventi push).
fn serve_stream(stream: UnixStream, hub: &Hub, handler: &Handler) -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel::<Value>();
    hub.register(tx);
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut line = String::new();
    loop {
        // Eventi push in uscita.
        while let Ok(evt) = rx.try_recv() {
            write_json_line(&mut writer, &evt)?;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(req) => {
                        let resp = handler(&req);
                        write_json_line(&mut writer, &resp)?;
                    }
                    Err(e) => {
                        let resp = json!({ "id": null, "err": format!("JSON non valido: {}", e), "code": "internal" });
                        write_json_line(&mut writer, &resp)?;
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => break,
        }
    }
    Ok(())
}

/// Serve una connessione TCP (stesso protocollo).
fn serve_tcp_stream(stream: std::net::TcpStream, hub: &Hub, handler: &Handler) -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel::<Value>();
    hub.register(tx);
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut line = String::new();
    loop {
        while let Ok(evt) = rx.try_recv() {
            write_json_line(&mut writer, &evt)?;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(req) => {
                        let resp = handler(&req);
                        write_json_line(&mut writer, &resp)?;
                    }
                    Err(e) => {
                        let resp = json!({ "id": null, "err": format!("JSON non valido: {}", e), "code": "internal" });
                        write_json_line(&mut writer, &resp)?;
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => break,
        }
    }
    Ok(())
}

fn write_json_line<W: Write>(w: &mut W, v: &Value) -> std::io::Result<()> {
    let mut s = serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string());
    s.push('\n');
    w.write_all(s.as_bytes())?;
    w.flush()
}

/// Loop mailbox: poll di req-<id>.json ogni 100 ms.
fn mailbox_loop(hub: &Hub, handler: Handler) {
    let dir = hub.mailbox_dir().to_path_buf();
    log::info(&format!("mailbox: {}", dir.display()));
    loop {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let id = match name.strip_prefix("req-").and_then(|n| n.strip_suffix(".json")) {
                    Some(id) => id.to_string(),
                    None => continue,
                };
                let path = entry.path();
                // Consuma il file: leggilo e rimuovilo prima di processare
                // (evita double-processing su poll successivi).
                let text = match fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(_) => {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                };
                let _ = fs::remove_file(&path);
                match serde_json::from_str::<Value>(&text) {
                    Ok(req) => {
                        let resp = handler(&req);
                        let resp_path = dir.join(format!("resp-{}.json", id));
                        if let Err(e) = Store::write_json_atomic(&resp_path, &resp) {
                            log::warn(&format!("scrivo {}: {}", resp_path.display(), e));
                        }
                    }
                    Err(e) => {
                        log::warn(&format!("req-{}.json non valido: {}", id, e));
                        let resp_path = dir.join(format!("resp-{}.json", id));
                        let _ = Store::write_json_atomic(
                            &resp_path,
                            &json!({ "id": id.parse::<i64>().unwrap_or(0), "err": format!("richiesta non valida: {}", e), "code": "internal" }),
                        );
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}