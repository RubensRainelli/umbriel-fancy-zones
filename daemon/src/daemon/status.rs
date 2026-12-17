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

//! Handler `ping` e `status` del daemon.
//!
//! - `ping` → `{"ok":"pong"}` (verifica di liveness, < 100 ms).
//! - `status` → `{"ok": {...}}` con layout attivi per (output, workspace),
//!   finestra focus, zona corrente, output. Con `--json` (campo `json: true`
//!   nella richiesta) il payload è l'oggetto completo; altrimenti una
//!   sintesi testuale in `text`.

use crate::daemon::{conn, Daemon};
use crate::layout::resolve_binding;
use serde_json::{json, Value};

/// `fzctl ping`: risponde sempre, anche se Umbriel è disconnesso.
pub fn handle_ping(_d: &Daemon, _req: &Value) -> Value {
    json!({ "ok": "pong" })
}

/// `fzctl status [--json]`.
pub fn handle_status(d: &Daemon, req: &Value) -> Value {
    let want_json = req.get("json").and_then(|v| v.as_bool()).unwrap_or(false);

    // Finestra focus (assente = non bloccante).
    let focused = conn::focused_window(&d.umbriel).ok();
    let focused_id = focused
        .as_ref()
        .and_then(|w| w.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()));

    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let registry = d.registry.lock().unwrap_or_else(|e| e.into_inner());

    // Output dagli snapshot Umbriel.
    let umb = d.umbriel.state();
    let outputs: Vec<Value> = umb
        .outputs
        .iter()
        .filter(|o| o.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true))
        .map(|o| {
            let ua = o.get("usable_area");
            json!({
                "name": o.get("name").cloned().unwrap_or(Value::Null),
                "focused": o.get("focused").cloned().unwrap_or(Value::Bool(false)),
                "usableArea": ua.cloned().unwrap_or(Value::Null),
            })
        })
        .collect();

    // Layout attivo per (output, workspace) della finestra focus.
    let focused_output = focused
        .as_ref()
        .and_then(|w| w.get("output").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let focused_workspace = focused
        .as_ref()
        .and_then(|w| w.get("workspace").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let active_layout = resolve_binding(
        &st.bindings,
        st.default_layout_id.as_deref(),
        focused_output.as_deref(),
        focused_workspace.as_deref(),
    );
    let active_layout_name = active_layout
        .as_deref()
        .and_then(|id| registry.get(id))
        .map(|l| l.name.clone());

    // Zona corrente della finestra focus.
    let current_zone = focused_id
        .as_deref()
        .and_then(|id| st.window_zones.get(id).cloned());

    let payload = json!({
        "connected": d.umbriel.is_connected(),
        "uptimeSecs": d.started.elapsed().as_secs(),
        "focused": focused.map(|w| json!({
            "id": w.get("id").cloned().unwrap_or(Value::Null),
            "appId": w.get("app_id").cloned().unwrap_or(Value::Null),
            "title": w.get("title").cloned().unwrap_or(Value::Null),
            "output": w.get("output").cloned().unwrap_or(Value::Null),
            "workspace": w.get("workspace").cloned().unwrap_or(Value::Null),
            "floating": w.get("floating").cloned().unwrap_or(Value::Null),
        })),
        "currentZone": current_zone,
        "activeLayout": active_layout,
        "activeLayoutName": active_layout_name,
        "outputs": outputs,
        "bindings": st.bindings,
        "counts": {
            "bindings": st.bindings.len(),
            "appEntries": st.entries.len(),
            "hotkeys": st.hotkeys.len(),
        },
    });

    if want_json {
        return json!({ "ok": payload });
    }
    // Sintesi testuale per `fzctl status` senza --json.
    let text = format!(
        "connesso: {} | focus: {} | zona: {} | layout: {} | binding: {} | app: {} | hotkeys: {}",
        if d.umbriel.is_connected() { "sì" } else { "no" },
        focused_id.as_deref().unwrap_or("—"),
        current_zone.as_deref().unwrap_or("—"),
        active_layout.as_deref().unwrap_or("—"),
        st.bindings.len(),
        st.entries.len(),
        st.hotkeys.len(),
    );
    json!({ "ok": payload, "text": text })
}