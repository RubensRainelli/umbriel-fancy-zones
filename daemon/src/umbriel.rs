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

//! Connessione persistente al socket Umbriel.
//!
//! - UNA connessione: `{"cmd":"subscribe","events":["windows","workspaces","outputs"]}`
//!   → stato iniziale + snapshot throttlati 16 ms (sostituire lo stato locale,
//!   mai mergiare); azioni `{"cmd":"action","action":"...",...}`.
//! - Reconnect con backoff 100 ms → 500 ms → 1 s → max 5 s.
//! - Durante la disconnessione le richieste dei client falliscono con
//!   `socket-unavailable` (nessuna coda).

use crate::log;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Stato di Umbriel aggiornato dagli snapshot (sostituzione integrale).
#[derive(Debug, Default)]
pub struct UmbrielState {
    pub windows: Vec<Value>,
    pub workspaces: Vec<Value>,
    pub outputs: Vec<Value>,
    pub connected: bool,
    /// Incrementato a ogni snapshot `windows` (per la verifica postuma).
    pub windows_seq: u64,
}

/// Comando verso il thread di connessione.
enum ConnCommand {
    /// Query di stato (es. `focused-window`): risposta = valore `ok`.
    Query { cmd: String, resp: Sender<Result<Value, String>> },
    /// Azione tipizzata `{"cmd":"action",...}`: risposta = valore `ok`.
    Action { payload: Value, resp: Sender<Result<Value, String>> },
}

/// Handle pubblico della connessione Umbriel.
#[derive(Clone)]
pub struct UmbrielHandle {
    cmd_tx: Sender<ConnCommand>,
    state: Arc<Mutex<UmbrielState>>,
    connected: Arc<AtomicBool>,
    evt_rx: Arc<Mutex<Option<Receiver<Value>>>>,
}

/// Percorso del socket Umbriel: `$UMBRIEL_SOCKET` oppure
/// `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock`.
pub fn umbriel_socket_path() -> Option<String> {
    if let Ok(p) = std::env::var("UMBRIEL_SOCKET") {
        if !p.is_empty() {
            return Some(p);
        }
    }
    let xdg = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    Some(format!("{}/umbriel-{}.sock", xdg, display))
}

impl UmbrielHandle {
    /// Avvia il thread di connessione (ritorna subito; il reconnect è interno).
    pub fn spawn() -> Self {
        let state = Arc::new(Mutex::new(UmbrielState::default()));
        let connected = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel::<ConnCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<Value>();

        let st = state.clone();
        let cn = connected.clone();
        std::thread::Builder::new()
            .name("umbriel-conn".into())
            .spawn(move || connection_loop(cmd_rx, st, cn, evt_tx))
            .expect("spawn umbriel-conn");

        Self {
            cmd_tx,
            state,
            connected,
            evt_rx: Arc::new(Mutex::new(Some(evt_rx))),
        }
    }

    /// Recupera il ricevitore degli snapshot (il daemon lo consuma per il
    /// debounce delle regole e la verifica postuma). Chiamato una sola volta.
    pub fn take_events(&self) -> Option<Receiver<Value>> {
        self.evt_rx.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub fn state(&self) -> MutexGuard<'_, UmbrielState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Query di stato (es. `focused-window`). Errore `socket-unavailable`
    /// se la connessione non è attiva; `timeout` se Umbriel non risponde.
    pub fn query(&self, cmd: &str, timeout: Duration) -> Result<Value, String> {
        self.dispatch(ConnCommand::Query { cmd: cmd.to_string(), resp: mk_sender() }, timeout)
    }

    /// Azione tipizzata `{"cmd":"action","action":...}`.
    pub fn action(&self, payload: Value, timeout: Duration) -> Result<Value, String> {
        self.dispatch(ConnCommand::Action { payload, resp: mk_sender() }, timeout)
    }

    fn dispatch(&self, cmd: ConnCommand, timeout: Duration) -> Result<Value, String> {
        if !self.connected.load(Ordering::Relaxed) {
            return Err("socket-unavailable".to_string());
        }
        // Sostituisce il sender segnaposto con uno reale e attende la risposta.
        let (tx, rx) = mpsc::channel();
        let cmd = match cmd {
            ConnCommand::Query { cmd, .. } => ConnCommand::Query { cmd, resp: tx },
            ConnCommand::Action { payload, .. } => ConnCommand::Action { payload, resp: tx },
        };
        self.cmd_tx
            .send(cmd)
            .map_err(|_| "socket-unavailable".to_string())?;
        let start = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(v) => return v,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if start.elapsed() >= timeout {
                        return Err("timeout".to_string());
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("socket-unavailable".to_string());
                }
            }
        }
    }
}

fn mk_sender() -> Sender<Result<Value, String>> {
    let (tx, _rx) = mpsc::channel();
    tx
}

/// Loop di connessione con reconnect a backoff.
fn connection_loop(
    cmd_rx: Receiver<ConnCommand>,
    state: Arc<Mutex<UmbrielState>>,
    connected: Arc<AtomicBool>,
    evt_tx: Sender<Value>,
) {
    let backoffs = [100u64, 500, 1000, 5000];
    let mut attempt = 0usize;

    loop {
        let path = match umbriel_socket_path() {
            Some(p) => p,
            None => {
                log::warn("UMBRIEL_SOCKET/XDG_RUNTIME_DIR non configurati, attendo 5 s");
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
        };

        match connect_and_run(&path, &cmd_rx, &state, &connected, &evt_tx) {
            Ok(()) => {
                attempt = 0;
            }
            Err(e) => {
                let wait = backoffs[attempt.min(backoffs.len() - 1)];
                attempt += 1;
                log::warn(&format!(
                    "connessione Umbriel persa ({}), reconnect tra {} ms",
                    e, wait
                ));
                connected.store(false, Ordering::Relaxed);
                {
                    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                    st.connected = false;
                }
                std::thread::sleep(Duration::from_millis(wait));
            }
        }
    }
}

fn connect_and_run(
    path: &str,
    cmd_rx: &Receiver<ConnCommand>,
    state: &Arc<Mutex<UmbrielState>>,
    connected: &Arc<AtomicBool>,
    evt_tx: &Sender<Value>,
) -> Result<(), String> {
    let stream = UnixStream::connect(path).map_err(|e| format!("connect {}: {}", path, e))?;
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .map_err(|e| format!("read timeout: {}", e))?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut writer = stream;

    // Subscribe: stato iniziale + snapshot.
    let sub = json!({ "cmd": "subscribe", "events": ["windows", "workspaces", "outputs"] });
    write_line(&mut writer, &sub)?;

    connected.store(true, Ordering::Relaxed);
    {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        st.connected = true;
    }
    log::info(&format!("connesso a Umbriel ({}), subscribe attivo", path));

    // Pending actions/query: FIFO (le risposte Umbriel non hanno id).
    let mut pending: Vec<Sender<Result<Value, String>>> = Vec::new();
    let mut subscribe_acked = false;

    loop {
        // 1. Comandi in ingresso dal daemon.
        while let Ok(cmd) = cmd_rx.try_recv() {
            let msg = match &cmd {
                ConnCommand::Query { cmd, .. } => json!({ "cmd": cmd }),
                ConnCommand::Action { payload, .. } => payload.clone(),
            };
            if write_line(&mut writer, &msg).is_err() {
                return Err("scrittura fallita".into());
            }
            match cmd {
                ConnCommand::Query { resp, .. } => pending.push(resp),
                ConnCommand::Action { resp, .. } => pending.push(resp),
            }
        }

        // 2. Lettura righe dal socket (timeout 200 ms per servire i comandi).
        match read_line(&mut reader) {
            Ok(Some(line)) => {
                let v: Value = match serde_json::from_str(&line) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                handle_message(v, &mut pending, &mut subscribe_acked, state, evt_tx);
            }
            Ok(None) => {
                return Err("EOF dal socket Umbriel".into());
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Timeout di lettura: nessun dato, continua.
            }
            Err(e) => {
                return Err(format!("lettura: {}", e));
            }
        }
    }
}

fn write_line<W: Write>(w: &mut W, v: &Value) -> Result<(), String> {
    let mut s = serde_json::to_string(v).map_err(|e| e.to_string())?;
    s.push('\n');
    w.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())
}

fn read_line<R: BufRead>(r: &mut R) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    let n = r.read_line(&mut line)?;
    if n == 0 {
        return Ok(None);
    }
    Ok(Some(line))
}

/// Tratta un messaggio ricevuto dal socket Umbriel:
/// - `{"ok":...}` / `{"err":...}` → risposta a pending action/query (FIFO);
/// - chiavi `windows`/`workspaces`/`outputs` → snapshot di stato;
/// - `{"event"/"type": "...", "data"/"payload": ...}` → snapshot per famiglia.
fn handle_message(
    v: Value,
    pending: &mut Vec<Sender<Result<Value, String>>>,
    subscribe_acked: &mut bool,
    state: &Arc<Mutex<UmbrielState>>,
    evt_tx: &Sender<Value>,
) {
    let obj = match v.as_object() {
        Some(o) => o,
        None => return,
    };

    // Risposta azione/query.
    if obj.contains_key("ok") || obj.contains_key("err") {
        if pending.is_empty() {
            if !*subscribe_acked {
                *subscribe_acked = true;
                log::debug("subscribe ack ricevuto");
            } else {
                log::debug("risposta inattesa da Umbriel (nessuna pending)");
            }
            return;
        }
        let resp = pending.remove(0);
        if let Some(err) = obj.get("err").and_then(|x| x.as_str()) {
            let _ = resp.send(Err(err.to_string()));
        } else {
            let _ = resp.send(Ok(obj.get("ok").cloned().unwrap_or(Value::Null)));
        }
        return;
    }

    // Snapshot di famiglia (forma diretta: {"windows": [...], ...}).
    let mut updated = false;
    {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = obj.get("windows").and_then(|x| x.as_array()) {
            st.windows = w.clone();
            st.windows_seq += 1;
            updated = true;
        }
        if let Some(w) = obj.get("workspaces").and_then(|x| x.as_array()) {
            st.workspaces = w.clone();
            updated = true;
        }
        if let Some(o) = obj.get("outputs").and_then(|x| x.as_array()) {
            st.outputs = o.clone();
            updated = true;
        }
    }
    if updated {
        notify_snapshot(state, evt_tx);
        return;
    }

    // Forma alternativa: {"event"|"type": "...", "data"|"payload": ...}.
    let name = obj
        .get("event")
        .or_else(|| obj.get("type"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if name.is_empty() {
        return;
    }
    let data = obj
        .get("data")
        .or_else(|| obj.get("payload"))
        .or_else(|| obj.get("state"))
        .cloned();
    {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        match name {
            "windows" => {
                if let Some(arr) = data.as_ref().and_then(|x| x.as_array()) {
                    st.windows = arr.clone();
                    st.windows_seq += 1;
                }
            }
            "workspaces" => {
                if let Some(arr) = data.as_ref().and_then(|x| x.as_array()) {
                    st.workspaces = arr.clone();
                }
            }
            "outputs" => {
                if let Some(arr) = data.as_ref().and_then(|x| x.as_array()) {
                    st.outputs = arr.clone();
                }
            }
            _ => {}
        }
    }
    notify_snapshot(state, evt_tx);
}

fn notify_snapshot(state: &Arc<Mutex<UmbrielState>>, evt_tx: &Sender<Value>) {
    let snap = {
        let st = state.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "windows": st.windows,
            "workspaces": st.workspaces,
            "outputs": st.outputs,
            "windows_seq": st.windows_seq,
        })
    };
    let _ = evt_tx.send(snap);
}