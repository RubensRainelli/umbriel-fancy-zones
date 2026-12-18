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

//! Eventi overlay verso il plugin Noctalia (docs/ipc-protocol.md §4).
//!
//! `overlay.show` pusha al plugin le geometrie delle zone dell'layout attivo
//! (px logici già calcolati dal daemon); `overlay.hide` nasconde la layer;
//! `overlay.toggle` inverte lo stato. Lo stato "overlay visibile per output"
//! è locale al modulo (Mutex proprio, non in `DaemonState`).

use crate::daemon::{str_field, Daemon};
use crate::daemon::snap;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

/// Output con overlay visibile (stato locale del modulo).
fn overlay_outputs() -> &'static Mutex<HashSet<String>> {
    static ST: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    ST.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Output di destinazione: `--output <nome>` oppure output della finestra
/// focus (fallback: primo output enabled).
fn resolve_output(d: &Daemon, req: &Value) -> Result<String, (String, String)> {
    resolve_target(d, req).map(|(o, _)| o)
}

/// Target (output, workspace) per la risoluzione del layout attivo:
/// `--output`/`--workspace` dalla richiesta, altrimenti output+workspace
/// della finestra focus (fallback output: primo output enabled). Il
/// workspace è necessario perché `resolve_binding` possa matchare i
/// binding specifici per workspace (senza, si casca nel binding
/// globale/default — il bug dell'overlay "sempre columns-3").
fn resolve_target(d: &Daemon, req: &Value) -> Result<(String, Option<String>), (String, String)> {
    let (win_out, win_ws) = match snap::resolve_window(d, req) {
        Ok(w) => snap::window_out_ws(&w),
        Err(_) => (None, None),
    };
    let output = str_field(req, "output")
        .or(win_out)
        .or_else(|| {
            let st = d.umbriel.state();
            st.outputs
                .iter()
                .find(|o| o.get("enabled").and_then(|x| x.as_bool()) == Some(true))
                .or_else(|| st.outputs.first())
                .and_then(|o| o.get("name").and_then(|x| x.as_str()))
                .map(|s| s.to_string())
        });
    let output =
        output.ok_or_else(|| ("internal".to_string(), "nessun output disponibile".to_string()))?;
    let workspace = str_field(req, "workspace").or(win_ws);
    Ok((output, workspace))
}

/// Handler `overlay show`: push evento `overlay.show` con le geometrie zone.
pub fn handle_overlay_show(d: &Daemon, req: &Value) -> Value {
    let (output, workspace) = match resolve_target(d, req) {
        Ok(t) => t,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let layout = match snap::active_layout(d, Some(&output), workspace.as_deref()) {
        Ok(l) => l,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let area = match snap::usable_area_for(d, Some(&output)) {
        Ok(a) => a,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let zones = snap::layout_zones(&layout, area);
    let zones_json: Vec<Value> = zones
        .iter()
        .map(|z| {
            json!({
                "id": z.id,
                "name": z.name,
                "x": z.rect.x,
                "y": z.rect.y,
                "w": z.rect.w,
                "h": z.rect.h,
            })
        })
        .collect();
    let mode = str_field(req, "mode").unwrap_or_else(|| "display".to_string());
    d.hub.push_event(
        "overlay.show",
        json!({
            "output": output,
            "layoutId": layout.id,
            "layoutName": layout.name,
            "mode": mode,
            "zones": zones_json,
            "spacing": { "around": layout.spacing.around, "between": layout.spacing.between },
        }),
    );
    overlay_outputs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(output.clone());
    json!({ "ok": { "output": output, "layoutId": layout.id, "zoneCount": zones.len() } })
}

/// Handler `overlay hide`: push evento `overlay.hide {output}`.
pub fn handle_overlay_hide(d: &Daemon, req: &Value) -> Value {
    let output = match resolve_output(d, req) {
        Ok(o) => o,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    d.hub.push_event("overlay.hide", json!({ "output": output }));
    overlay_outputs().lock().unwrap_or_else(|e| e.into_inner()).remove(&output);
    json!({ "ok": { "output": output } })
}

/// Handler `overlay toggle`: inverte lo stato di visibilità dell'output.
pub fn handle_overlay_toggle(d: &Daemon, req: &Value) -> Value {
    let output = match resolve_output(d, req) {
        Ok(o) => o,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let visible = overlay_outputs().lock().unwrap_or_else(|e| e.into_inner()).contains(&output);
    if visible {
        handle_overlay_hide(d, req)
    } else {
        handle_overlay_show(d, req)
    }
}
