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

//! Instradamento dei comandi JSON verso gli handler dei singoli moduli.
//!
//! Ogni comando `cmd` della richiesta (docs/ipc-protocol.md §2/§5) è
//! instradato all'handler `handle_*` del modulo corrispondente. Un panic
//! dentro un handler non abbatte il daemon: viene trasformato in errore
//! `internal` (codici di docs/ipc-protocol.md §1.1).

use super::{cycle, editor, hotkeys, layoutcmd, overlay, rules, snap, status};
use crate::daemon::Daemon;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Punto unico di instradamento: legge `req.cmd` e chiama l'handler.
pub fn handle_command(d: &Daemon, req: &Value) -> Value {
    let cmd = match req.get("cmd").and_then(|v| v.as_str()) {
        Some(c) => c,
        None => return error_resp(req, "missing 'cmd' field", "internal"),
    };
    match catch_unwind(AssertUnwindSafe(|| dispatch_inner(d, req, cmd))) {
        Ok(v) => v,
        Err(_) => error_resp(req, "internal error (handler panic)", "internal"),
    }
}

/// Match cmd → handler. Nomi degli handler fissi dalla convenzione di
/// progetto (vedi docs/ipc-protocol.md §2/§5).
fn dispatch_inner(d: &Daemon, req: &Value, cmd: &str) -> Value {
    match cmd {
        "ping" => status::handle_ping(d, req),
        "status" => status::handle_status(d, req),
        "snap" => snap::handle_snap(d, req),
        "cycle.next" => cycle::handle_cycle_next(d, req),
        "cycle.prev" | "cycle-prev" => cycle::handle_cycle_prev(d, req),
        "layout.list" => layoutcmd::handle_layout_list(d, req),
        "layout.show" => layoutcmd::handle_layout_show(d, req),
        "layout.next" => layoutcmd::handle_layout_next(d, req),
        "layout.prev" => layoutcmd::handle_layout_prev(d, req),
        "layout.apply" => layoutcmd::handle_layout_apply(d, req),
        "layout.delete" => layoutcmd::handle_layout_delete(d, req),
        "overlay.show" => overlay::handle_overlay_show(d, req),
        "overlay.hide" => overlay::handle_overlay_hide(d, req),
        "overlay.toggle" => overlay::handle_overlay_toggle(d, req),
        "editor.open" => editor::handle_editor_open(d, req),
        "editor.save" => editor::handle_editor_save(d, req),
        "editor.cancel" => editor::handle_editor_cancel(d, req),
        "rules.list" => rules::handle_rules_list(d, req),
        "rules.set" => rules::handle_rules_set(d, req),
        "rules.remove" => rules::handle_rules_remove(d, req),
        "history.show" => rules::handle_history_show(d, req),
        "history.clear" => rules::handle_history_clear(d, req),
        "hotkeys.apply" => hotkeys::handle_hotkeys_apply(d, req),
        "hotkeys.list" => hotkeys::handle_hotkeys_list(d, req),
        _ => json!({ "err": "unknown command", "code": "internal" }),
    }
}

/// Errore standard `{err, code}` conservando l'`id` della richiesta.
fn error_resp(req: &Value, msg: &str, code: &str) -> Value {
    let mut v = json!({ "err": msg, "code": code });
    if let Some(id) = req.get("id") {
        v["id"] = id.clone();
    }
    v
}
