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

//! Comandi layout: `layout list/show/next/prev/apply`
//! (docs/ipc-protocol.md §2–§3). next/prev/apply NON eseguono azioni
//! dirette su finestre: aggiornano il binding (output, workspace) →
//! layoutId, persistono `applied-layouts.json` e pushano `layout.changed`.

use super::{err, str_field, Daemon, R};
use crate::layout::{resolve_binding, Binding, LayoutDef, LayoutKind, LayoutSource};
use crate::store::{self, Store};
use serde_json::{json, Value};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1000);

/// Avvolge il risultato interno nel formato risposta IPC.
fn wrap(r: R<Value>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err((code, msg)) => json!({ "err": msg, "code": code }),
    }
}

/// Finestra focus: dal proprio snapshot, fallback query `focused-window`.
pub fn focused_window(d: &Daemon) -> Option<Value> {
    {
        let st = d.umbriel.state();
        if let Some(w) = st
            .windows
            .iter()
            .find(|w| w.get("focused").and_then(|f| f.as_bool()) == Some(true))
        {
            return Some(w.clone());
        }
    }
    d.umbriel.query("focused-window", TIMEOUT).ok()
}

/// Nome del workspace di una finestra (id → nome via snapshot `workspaces`).
pub fn workspace_name_of(d: &Daemon, w: &Value) -> Option<String> {
    let id = w.get("workspace").and_then(|x| x.as_str())?;
    let st = d.umbriel.state();
    st.workspaces.iter().find_map(|ws| {
        if ws.get("id").and_then(|x| x.as_str()) == Some(id) {
            ws.get("name").and_then(|x| x.as_str()).map(|s| s.to_string())
        } else {
            None
        }
    })
}

/// Documento applied-layouts.json corrente (default se mancante/corrotto).
fn applied_doc(d: &Daemon) -> Value {
    Store::load_or_default(
        &d.store.config_path("applied-layouts.json"),
        store::default_applied_layouts(),
        "applied-layouts.json",
    )
}

/// Persiste i binding in applied-layouts.json (preserva defaultLayoutId).
fn persist_bindings(d: &Daemon, bindings: &[Binding]) -> Result<(), String> {
    let mut doc = applied_doc(d);
    doc["bindings"] = serde_json::to_value(bindings).map_err(|e| e.to_string())?;
    Store::write_json_atomic(&d.store.config_path("applied-layouts.json"), &doc)
}

/// Upsert del binding (output, workspace) → layoutId in memoria + su disco.
fn upsert_binding(
    d: &Daemon,
    output: Option<&str>,
    workspace: Option<&str>,
    layout_id: &str,
) -> Result<(), (String, String)> {
    let bindings = {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        let now = store::now_iso8601();
        match st
            .bindings
            .iter_mut()
            .find(|b| b.output.as_deref() == output && b.workspace.as_deref() == workspace)
        {
            Some(b) => {
                b.layout_id = layout_id.to_string();
                b.updated_at = Some(now);
            }
            None => st.bindings.push(Binding {
                output: output.map(|s| s.to_string()),
                workspace: workspace.map(|s| s.to_string()),
                layout_id: layout_id.to_string(),
                updated_at: Some(now),
            }),
        }
        st.bindings.clone()
    };
    persist_bindings(d, &bindings).map_err(|e| err("internal", e))
}

/// Push evento `layout.changed` verso il plugin (docs/ipc-protocol.md §4).
fn push_layout_changed(
    d: &Daemon,
    output: Option<&str>,
    workspace: Option<&str>,
    layout: &LayoutDef,
) {
    d.hub.push_event(
        "layout.changed",
        json!({
            "output": output,
            "workspace": workspace,
            "layoutId": layout.id,
            "layoutName": layout.name,
        }),
    );
}

/// `layout list`: layout built-in + custom con id e nome.
pub fn handle_layout_list(d: &Daemon, _req: &Value) -> Value {
    let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
    let layouts: Vec<Value> = reg
        .ordered()
        .iter()
        .map(|l| {
            let kind = match &l.kind {
                LayoutKind::Grid { .. } => "grid",
                LayoutKind::Canvas { .. } => "canvas",
            };
            json!({
                "id": l.id,
                "name": l.name,
                "source": l.source,
                "type": kind,
                "zones": l.zone_count(),
            })
        })
        .collect();
    wrap(Ok(json!({ "layouts": layouts })))
}

/// `layout show <layout-id>`: dettagli geometria di un layout.
pub fn handle_layout_show(d: &Daemon, req: &Value) -> Value {
    let id = match str_field(req, "layoutId").or_else(|| str_field(req, "id")) {
        Some(id) => id,
        None => return wrap(Err(err("internal", "layout show: manca layoutId"))),
    };
    let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
    match reg.get(&id) {
        None => wrap(Err(err("unknown-layout", format!("layout '{}' inesistente", id)))),
        Some(l) => {
            let mut v = l.to_json();
            if let Some(obj) = v.as_object_mut() {
                obj.insert("zones".into(), json!(l.zone_count()));
            }
            wrap(Ok(v))
        }
    }
}

/// Implementazione comune di layout next/prev: cambia il binding per
/// l'output della finestra focus (o quello indicato in richiesta).
fn cycle_layout(d: &Daemon, req: &Value, dir: i32) -> R<Value> {
    let focused = focused_window(d)
        .ok_or_else(|| err("no-focused-window", "nessuna finestra focus"))?;
    let output = str_field(req, "output").or_else(|| {
        focused
            .get("output")
            .and_then(|o| o.as_str())
            .map(|s| s.to_string())
    });
    let workspace = workspace_name_of(d, &focused);

    let current = {
        let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        let default_id = applied_doc(d)
            .get("defaultLayoutId")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        resolve_binding(
            &st.bindings,
            default_id.as_deref(),
            output.as_deref(),
            workspace.as_deref(),
        )
    };

    let next = {
        let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
        let l = if dir > 0 {
            reg.next(current.as_deref())
        } else {
            reg.prev(current.as_deref())
        };
        l.cloned()
    };
    let next = next.ok_or_else(|| err("unknown-layout", "registry layout vuoto"))?;

    upsert_binding(d, output.as_deref(), workspace.as_deref(), &next.id)?;
    push_layout_changed(d, output.as_deref(), workspace.as_deref(), &next);
    Ok(json!({
        "layoutId": next.id,
        "layoutName": next.name,
        "output": output,
        "workspace": workspace,
    }))
}

/// `layout next`: layout successivo per l'output della finestra focus.
pub fn handle_layout_next(d: &Daemon, req: &Value) -> Value {
    wrap(cycle_layout(d, req, 1))
}

/// `layout prev`: layout precedente per l'output della finestra focus.
pub fn handle_layout_prev(d: &Daemon, req: &Value) -> Value {
    wrap(cycle_layout(d, req, -1))
}

/// `layout apply <layout-id> [--output <nome>] [--workspace <nome>]`.
pub fn handle_layout_apply(d: &Daemon, req: &Value) -> Value {
    let layout_id = match str_field(req, "layoutId").or_else(|| str_field(req, "layout")) {
        Some(id) => id,
        None => return wrap(Err(err("internal", "layout apply: manca layoutId"))),
    };
    let exists = d
        .registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&layout_id)
        .is_some();
    if !exists {
        return wrap(Err(err(
            "unknown-layout",
            format!("layout '{}' inesistente", layout_id),
        )));
    }
    let output = str_field(req, "output");
    let workspace = str_field(req, "workspace");
    if let Err(e) = upsert_binding(d, output.as_deref(), workspace.as_deref(), &layout_id) {
        return wrap(Err(e));
    }
    let layout = d
        .registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&layout_id)
        .cloned();
    if let Some(l) = &layout {
        push_layout_changed(d, output.as_deref(), workspace.as_deref(), l);
    }
    wrap(Ok(json!({
        "layoutId": layout_id,
        "output": output,
        "workspace": workspace,
    })))
}

/// `layout delete <layout-id>`: elimina un layout personalizzato.
/// Rimozione dal registry + riscrittura atomica di custom-layouts.json
/// (formato flat dello schema, vedi LayoutDef::to_flat_json). I built-in
/// non sono eliminabili; i binding (applied-layouts.json) che puntavano
/// al layout eliminato vengono rimossi, così lo stato non resta dangling.
pub fn handle_layout_delete(d: &Daemon, req: &Value) -> Value {
    let id = match str_field(req, "layoutId").or_else(|| str_field(req, "id")) {
        Some(id) => id,
        None => return wrap(Err(err("internal", "layout delete: manca layoutId"))),
    };
    // Verifica esistenza + origine prima di rimuovere.
    {
        let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
        match reg.get(&id) {
            None => {
                return wrap(Err(err(
                    "unknown-layout",
                    format!("layout '{}' inesistente", id),
                )))
            }
            Some(l) if l.source != LayoutSource::Custom => {
                return wrap(Err(err(
                    "internal",
                    format!("layout '{}' è built-in: i built-in non sono eliminabili", id),
                )))
            }
            Some(_) => {}
        }
    }
    // Rimozione dal registry + persistenza atomica del file.
    {
        let mut reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = reg.remove_custom(&id) {
            return wrap(Err(err("internal", e)));
        }
        let doc = reg.customs_json();
        if let Err(e) = Store::write_json_atomic(&d.store.config_path("custom-layouts.json"), &doc)
        {
            return wrap(Err(err("internal", e)));
        }
    }
    // Binding dangling: se qualche binding puntava al layout eliminato,
    // rimuoverlo (resolve_binding cadrà sulla specificità successiva).
    {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        let before = st.bindings.len();
        st.bindings.retain(|b| b.layout_id != id);
        if st.bindings.len() != before {
            let bindings = st.bindings.clone();
            if let Err(e) = persist_bindings(d, &bindings) {
                return wrap(Err(err("internal", e)));
            }
        }
    }
    wrap(Ok(json!({ "deleted": true, "layoutId": id })))
}
