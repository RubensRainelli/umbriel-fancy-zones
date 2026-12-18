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

//! Sessione editor in memoria: `editor open/save/cancel`
//! (docs/ipc-protocol.md §2, §4; docs/architecture.md §4e).
//!
//! La sessione (finestra target + layout bozza) vive in un `Mutex` di
//! modulo: il plugin invia `editor.save {layout:{...}}` oppure il daemon
//! usa la bozza memorizzata con `editor open --layout <id>`.

use super::layoutcmd::focused_window;
use super::{err, str_field, Daemon, R};
use crate::layout;
use crate::store::Store;
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};

/// Sessione editor corrente (None = nessuna sessione attiva).
#[derive(Clone)]
struct EditorSession {
    #[allow(dead_code)]
    window_id: Option<String>,
    layout: Option<Value>,
}

fn session() -> &'static Mutex<Option<EditorSession>> {
    static SESSION: OnceLock<Mutex<Option<EditorSession>>> = OnceLock::new();
    SESSION.get_or_init(|| Mutex::new(None))
}

fn wrap(r: R<Value>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err((code, msg)) => json!({ "err": msg, "code": code }),
    }
}

/// `editor open [--layout <layout-id>]`: push `editor.open` al plugin e
/// memorizza finestra target + layout bozza.
///
/// Il payload include anche `usableArea` ({x,y,w,h} in px logici) e
/// `outputName`: l'editor li usa per la conversione px↔frazione delle
/// dimensioni delle zone (input in px/% e display real-time in px).
pub fn handle_editor_open(d: &Daemon, req: &Value) -> Value {
    let layout_id = str_field(req, "layoutId").or_else(|| str_field(req, "layout"));
    let draft = match &layout_id {
        Some(id) => {
            let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
            match reg.get(id) {
                Some(l) => Some(l.to_json()),
                None => {
                    return wrap(Err(err(
                        "unknown-layout",
                        format!("layout '{}' inesistente", id),
                    )))
                }
            }
        }
        None => None,
    };
    let focused = focused_window(d);
    let window_id = focused
        .as_ref()
        .and_then(|w| w.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()));
    // Output di riferimento per la conversione px↔frazione: output della
    // finestra focus se disponibile, altrimenti il primo output abilitato.
    let focused_output = focused
        .as_ref()
        .and_then(|w| w.get("output").and_then(|x| x.as_str()).map(|s| s.to_string()));
    let usable_area = match super::snap::usable_area_for(d, focused_output.as_deref()) {
        Ok(a) => json!({ "x": a.x, "y": a.y, "w": a.w, "h": a.h }),
        Err(_) => Value::Null,
    };
    *session().lock().unwrap_or_else(|e| e.into_inner()) =
        Some(EditorSession { window_id: window_id.clone(), layout: draft.clone() });
    d.hub.push_event(
        "editor.open",
        json!({
            "layoutId": layout_id,
            "zones": draft.as_ref().and_then(|v| v.get("zones").cloned()).unwrap_or(Value::Null),
            "windowId": window_id,
            "usableArea": usable_area,
            "outputName": focused_output,
            // Socket del companion pixel-stream: il plugin editor lo usa
            // come path di ui.pixelStream (superficie input con coordinate
            // del puntatore). Vedi daemon/companion.rs.
            "companionSocket": super::companion::socket_path().to_string_lossy(),
        }),
    );
    wrap(Ok(json!({ "opened": true, "layoutId": layout_id, "windowId": window_id })))
}

/// `editor save`: valida il layout (tipi, enum, fraction ≤ 1, somma pesi
/// grid = 1.0 ± 0.01), persiste in `custom-layouts.json`, applica alla
/// finestra focus come snap e chiude l'editor (`editor.closed {saved:true}`).
pub fn handle_editor_save(d: &Daemon, req: &Value) -> Value {
    // Layout: dalla richiesta (plugin, campo `layout`), da un file JSON
    // (`file`, usato da `fzctl editor save --file <path>`), oppure dalla
    // bozza di sessione.
    let layout_val = match req.get("layout").cloned() {
        Some(v) => v,
        None => match str_field(req, "file") {
            Some(path) => match std::fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => v,
                    Err(e) => {
                        return wrap(Err(err(
                            "internal",
                            format!("editor save: file '{}' non è JSON valido: {}", path, e),
                        )))
                    }
                },
                Err(e) => {
                    return wrap(Err(err(
                        "internal",
                        format!("editor save: leggo {}: {}", path, e),
                    )))
                }
            },
            None => {
                let s = session().lock().unwrap_or_else(|e| e.into_inner());
                match s.as_ref().and_then(|s| s.layout.clone()) {
                    Some(v) => v,
                    None => {
                        return wrap(Err(err(
                            "internal",
                            "editor save: nessun layout da salvare (aprire prima la sessione)",
                        )))
                    }
                }
            }
        },
    };
    let def = match layout::validate_layout_value(&layout_val) {
        Ok(def) => def,
        Err(e) => return wrap(Err(err("internal", format!("layout non valido: {}", e)))),
    };
    // Persistenza: upsert nel registry + scrittura atomica del file.
    {
        let mut reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = reg.upsert_custom(def.clone()) {
            return wrap(Err(err("internal", e)));
        }
        let doc = reg.customs_json();
        if let Err(e) = Store::write_json_atomic(&d.store.config_path("custom-layouts.json"), &doc)
        {
            return wrap(Err(err("internal", e)));
        }
    }
    // Applica alla finestra focus come snap (prima zona del nuovo layout).
    let mut applied = false;
    if let Some(w) = focused_window(d) {
        if let Some(id) = w.get("id").and_then(|x| x.as_str()) {
            applied = super::rules::snap_window(d, id, &def.id, Some("1")).is_ok();
        }
    }
    *session().lock().unwrap_or_else(|e| e.into_inner()) = None;
    d.hub.push_event("editor.closed", json!({ "saved": true }));
    wrap(Ok(json!({ "saved": true, "layoutId": def.id, "applied": applied })))
}

/// `editor cancel`: scarta la sessione e chiude l'editor
/// (`editor.closed {saved:false}`).
pub fn handle_editor_cancel(d: &Daemon, _req: &Value) -> Value {
    *session().lock().unwrap_or_else(|e| e.into_inner()) = None;
    d.hub.push_event("editor.closed", json!({ "saved": false }));
    wrap(Ok(json!({ "cancelled": true })))
}
