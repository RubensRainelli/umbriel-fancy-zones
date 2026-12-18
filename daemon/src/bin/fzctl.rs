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

//! `fzctl` — CLI sottile per il daemon `umbriel-fz` (docs/ipc-protocol.md §2).
//! Ogni subcomando (tranne `daemon`) invia una richiesta JSON-line al socket
//! del daemon e stampa la risposta (testo o `--json`). Timeout 2 s, nessun hang.
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;
const TIMEOUT: Duration = Duration::from_millis(2000); // §1.1 ipc-protocol
const USAGE: &str = "\
fzctl — CLI del daemon umbriel-fz (Noctalia-Umbriel FancyZones)
Uso: fzctl <comando> [argomenti] [--flag valore] [--json]
  daemon | ping | status [--json] | cycle-next | cycle-prev [--window <id>]
  snap [--zone <id>] [--zones <a,b,c>] [--window <id>] [--output <nome>]
  layout list [--json] | show <layout-id> [--json] | next | prev [--output <nome>] | apply <layout-id> [--output <nome>] [--workspace <nome>] | delete <layout-id>
  overlay show | hide | toggle [--output <nome>]
  editor open [--layout <layout-id>] | save --file <path> | cancel
  rules list [--json] | set <app-id> --layout <id> [--zone <id>] [--workspace <nome>] [--output <nome>] [--auto-apply] | remove <app-id>
  history show | clear [<app-id>] [--json] | hotkeys apply | list [--json]
Env: UMBRIEL_FZ_SOCKET (override socket), XDG_RUNTIME_DIR (default /tmp).
";
struct Args { pos: Vec<String>, flags: Vec<(String, Option<String>)> }
impl Args {
    fn parse(args: &[String]) -> Self {
        let mut pos = Vec::new();
        let mut flags = Vec::new();
        let mut i = 0;
        while i < args.len() {
            if let Some(name) = args[i].strip_prefix("--") {
                let val = args.get(i + 1).filter(|n| !n.starts_with("--")).cloned();
                let step = if val.is_some() { 2 } else { 1 };
                flags.push((name.to_string(), val));
                i += step;
            } else { pos.push(args[i].clone()); i += 1; }
        }
        Self { pos, flags }
    }
    fn flag(&self, name: &str) -> Option<String> {
        self.flags.iter().find(|(n, _)| n == name).and_then(|(_, v)| v.clone())
    }
    fn has(&self, name: &str) -> bool { self.flags.iter().any(|(n, _)| n == name) }
    fn pos_at(&self, i: usize, what: &str) -> String {
        self.pos.get(i).cloned().unwrap_or_else(|| die(&format!("parametro mancante: {}", what)))
    }
}
fn die(msg: &str) -> ! { eprintln!("fzctl: {}", msg); std::process::exit(1) }
enum Conn { U(UnixStream), T(std::net::TcpStream) }
impl Conn {
    fn read_line(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize> {
        buf.clear();
        let mut b = [0u8; 1];
        loop {
            let n = match self { Conn::U(s) => s.read(&mut b), Conn::T(s) => s.read(&mut b) }?;
            if n == 0 { return Ok(0); }
            buf.push(b[0]);
            if b[0] == b'\n' { return Ok(buf.len()); }
        }
    }
    fn write_all(&mut self, v: &[u8]) -> std::io::Result<()> { match self { Conn::U(s) => s.write_all(v), Conn::T(s) => s.write_all(v) } }
    fn flush(&mut self) -> std::io::Result<()> { match self { Conn::U(s) => s.flush(), Conn::T(s) => s.flush() } }
}
fn put_flags(p: &mut Value, a: &Args, keys: &[&str]) {
    for k in keys { if let Some(v) = a.flag(k) { p[k] = json!(v); } }
}
fn opt(a: &Args, key: &str) -> Value {
    let mut p = json!({});
    if let Some(v) = a.flag(key) { p[key] = json!(v); }
    p
}
fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() { eprint!("{}", USAGE); std::process::exit(1); }
    if argv[0] == "--help" || argv[0] == "-h" || argv[0] == "help" { print!("{}", USAGE); std::process::exit(0); }
    if argv[0] == "daemon" { umbriel_fz::daemon::run_daemon(); }
    let a = Args::parse(&argv[1..]);
    if a.has("help") || a.has("h") { print!("{}", USAGE); std::process::exit(0); }
    let as_json = a.has("json");
    let (cmd, payload) = build_request(&argv[0], &a);
    match send(&cmd, &payload) {
        Ok(resp) => std::process::exit(report(&resp, as_json)),
        Err(e) => die(&e),
    }
}
fn build_request(head: &str, a: &Args) -> (String, Value) {
    let act = a.pos.first().cloned().unwrap_or_default();
    match head {
        "ping" => ("ping".into(), json!({})),
        "status" => ("status".into(), if a.has("json") { json!({ "json": true }) } else { json!({}) }),
        "snap" => { let mut p = json!({}); put_flags(&mut p, a, &["zone", "zones", "window", "output"]); ("snap".into(), p) }
        "cycle-next" => ("cycle.next".into(), opt(a, "window")),
        "cycle-prev" => ("cycle.prev".into(), opt(a, "window")),
        "layout" => match act.as_str() {
            "list" => ("layout.list".into(), json!({})),
            "show" => ("layout.show".into(), json!({ "layoutId": a.pos_at(1, "<layout-id>") })),
            "next" => ("layout.next".into(), opt(a, "output")),
            "prev" => ("layout.prev".into(), opt(a, "output")),
            "apply" => { let mut p = json!({ "layoutId": a.pos_at(1, "<layout-id>") }); put_flags(&mut p, a, &["output", "workspace"]); ("layout.apply".into(), p) }
            "delete" => ("layout.delete".into(), json!({ "layoutId": a.pos_at(1, "<layout-id>") })),
            other => die(&format!("azione layout sconosciuta: {}", other)),
        },
        "overlay" => match act.as_str() {
            "show" | "hide" | "toggle" => (format!("overlay.{}", act), opt(a, "output")),
            other => die(&format!("azione overlay sconosciuta: {}", other)),
        },
        "editor" => match act.as_str() {
            "open" => { let mut p = json!({}); if let Some(v) = a.flag("layout") { p["layoutId"] = json!(v); } ("editor.open".into(), p) }
            "save" => ("editor.save".into(), json!({ "file": a.flag("file").unwrap_or_else(|| die("editor save richiede --file <path>")) })),
            "cancel" => ("editor.cancel".into(), json!({})),
            other => die(&format!("azione editor sconosciuta: {}", other)),
        },
        "rules" => match act.as_str() {
            "list" => ("rules.list".into(), json!({})),
            "set" => {
                let app = a.pos_at(1, "<app-id>");
                let layout = a.flag("layout").unwrap_or_else(|| die("rules set richiede --layout <id>"));
                let mut p = json!({ "appId": app, "layoutId": layout });
                put_flags(&mut p, a, &["zone", "workspace", "output"]);
                if a.has("auto-apply") { p["autoApply"] = json!(true); }
                ("rules.set".into(), p)
            }
            "remove" => ("rules.remove".into(), json!({ "appId": a.pos_at(1, "<app-id>") })),
            other => die(&format!("azione rules sconosciuta: {}", other)),
        },
        "history" => match act.as_str() {
            "show" | "clear" => { let mut p = json!({}); if let Some(app) = a.pos.get(1) { p["appId"] = json!(app); } (format!("history.{}", act), p) }
            other => die(&format!("azione history sconosciuta: {}", other)),
        },
        "hotkeys" => match act.as_str() {
            "apply" | "list" => (format!("hotkeys.{}", act), json!({})),
            other => die(&format!("azione hotkeys sconosciuta: {}", other)),
        },
        other => die(&format!("comando sconosciuto: {} — usa fzctl --help", other)),
    }
}
static NEXT_ID: AtomicU64 = AtomicU64::new(0);
fn send(cmd: &str, payload: &Value) -> Result<Value, String> {
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1;
    let mut req = json!({ "id": n, "cmd": cmd });
    if let Some(obj) = payload.as_object() { for (k, v) in obj { req[k] = v.clone(); } }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(exchange(&req)); });
    rx.recv_timeout(TIMEOUT).map_err(|_| "timeout: il daemon non risponde entro 2 s".to_string())?
}
fn exchange(req: &Value) -> Result<Value, String> {
    let mut conn = connect()?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    conn.write_all(line.as_bytes()).map_err(|e| format!("scrittura al socket: {}", e))?;
    conn.flush().ok();
    let want = req.get("id").cloned().unwrap_or(Value::Null);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match conn.read_line(&mut buf) {
            Ok(0) => return Err("connessione chiusa dal daemon senza risposta".into()),
            Ok(_) => {}
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => return Err("timeout: il daemon non risponde entro 2 s".into()),
            Err(e) => return Err(format!("lettura dal socket: {}", e)),
        }
        let text = String::from_utf8_lossy(&buf).trim().to_string();
        if text.is_empty() { continue; }
        if let Ok(resp) = serde_json::from_str::<Value>(&text) {
            if resp.get("event").is_none() && resp.get("id").map(|i| i == &want).unwrap_or(true) { return Ok(resp); }
        }
    }
}
fn connect() -> Result<Conn, String> {
    let sock = socket_path();
    if let Ok(s) = UnixStream::connect(&sock) { s.set_read_timeout(Some(TIMEOUT)).ok(); return Ok(Conn::U(s)); }
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    let port_file = std::path::Path::new(&xdg).join("umbriel-fz/port");
    let tcp_err = match fs::read_to_string(&port_file) {
        Ok(port) => match port.trim().parse::<u16>().map_err(|e| e.to_string()).and_then(|p| {
            let s = std::net::TcpStream::connect(("127.0.0.1", p)).map_err(|e| e.to_string())?;
            s.set_read_timeout(Some(TIMEOUT)).ok();
            Ok::<_, String>(s)
        }) { Ok(s) => return Ok(Conn::T(s)), Err(e) => e },
        Err(e) => e.to_string(),
    };
    Err(format!("daemon non raggiungibile (UNIX {}: nessuna risposta; TCP {}: {}) — il daemon è in esecuzione? (fzctl daemon)", sock.display(), port_file.display(), tcp_err))
}
fn socket_path() -> std::path::PathBuf {
    let p = std::env::var("UMBRIEL_FZ_SOCKET").ok().filter(|p| !p.is_empty());
    if let Some(p) = p { return p.into(); }
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    std::path::Path::new(&xdg).join("umbriel-fz.sock")
}
fn report(resp: &Value, as_json: bool) -> i32 {
    if as_json { println!("{}", resp); }
    if let Some(e) = resp.get("err").and_then(|v| v.as_str()) {
        if !as_json { eprintln!("fzctl: {} [{}]", e, resp.get("code").and_then(|v| v.as_str()).unwrap_or("internal")); }
        return 1;
    }
    if !as_json {
        match resp.get("ok") { Some(Value::String(s)) => println!("{}", s), Some(v) => println!("{}", v), None => println!("ok") };
    }
    0
}
