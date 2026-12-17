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

//! Regole per app_id, history e auto-apply debounced.
//!
//! `on_snapshot` è chiamato dal consumer snapshot di mod.rs: per ogni
//! finestra il cui `app_id` corrisponde a una entry `autoApply=true` di
//! `st.entries` esegue snap automatico (debounce: finestra stabile per
//! ≥2 snapshot consecutivi) + eventuale `window-move-to-workspace`.
//! `snap_window` è l'helper di snap condiviso (usato anche da editor.rs).

use super::{err, snap, str_field, Daemon, R};
use crate::geom::{self, ResolvedZone, UsableArea};
use crate::layout::{AppEntry, LayoutDef, LayoutKind};
use crate::store::{self, Store};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1000);

fn wrap(r: R<Value>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err((code, msg)) => json!({ "err": msg, "code": code }),
    }
}

fn map_umbriel_err(e: String) -> (String, String) {
    if e.contains("no focused window") {
        err("no-focused-window", e)
    } else if e == "socket-unavailable" {
        err("socket-unavailable", "connessione Umbriel non disponibile")
    } else {
        err("internal", e)
    }
}

/// Usable area di un output (campo `usable_area` delle entry outputs).
fn usable_area(d: &Daemon, output: Option<&str>) -> Option<UsableArea> {
    let pick = |o: &Value| -> Option<UsableArea> {
        let ua = o.get("usable_area")?;
        Some(UsableArea {
            x: ua.get("x")?.as_i64()?,
            y: ua.get("y")?.as_i64()?,
            w: ua.get("width")?.as_i64()?,
            h: ua.get("height")?.as_i64()?,
        })
    };
    let st = d.umbriel.state();
    match output {
        Some(name) => st
            .outputs
            .iter()
            .find(|o| o.get("name").and_then(|x| x.as_str()) == Some(name))
            .and_then(pick),
        None => st.outputs.iter().find_map(|o| pick(o)),
    }
}

/// Rettangoli zona di un layout: grid → id "1".."N"; canvas → id zona.
fn zone_rects(def: &LayoutDef, area: UsableArea) -> Vec<ResolvedZone> {
    match &def.kind {
        LayoutKind::Grid { rows, columns, row_weights, column_weights } => {
            geom::grid_rects(*rows, *columns, row_weights, column_weights, &def.spacing, area)
                .into_iter()
                .enumerate()
                .map(|(i, rect)| ResolvedZone { id: (i + 1).to_string(), name: None, rect })
                .collect()
        }
        LayoutKind::Canvas { zones } => zones
            .iter()
            .map(|z| ResolvedZone { id: z.id.clone(), name: z.name.clone(), rect: geom::canvas_rect(z, area) })
            .collect(),
    }
}

/// Snap di una finestra su una zona del layout: calcola la geometria dalla
/// usable area dell'output e invia le azioni Umbriel (resize → move).
pub fn snap_window(d: &Daemon, window_id: &str, layout_id: &str, zone: Option<&str>) -> R<Value> {
    let def = {
        let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
        reg.get(layout_id)
            .cloned()
            .ok_or_else(|| err("unknown-layout", format!("layout '{}' inesistente", layout_id)))?
    };
    let win = {
        let st = d.umbriel.state();
        st.windows
            .iter()
            .find(|w| w.get("id").and_then(|x| x.as_str()) == Some(window_id))
            .cloned()
    };
    let output = win
        .as_ref()
        .and_then(|w| w.get("output").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .or_else(|| def.monitor.clone());
    let area = usable_area(d, output.as_deref())
        .ok_or_else(|| err("internal", format!("usable area non disponibile per output {:?}", output)))?;
    let zones = zone_rects(&def, area);
    let idx = geom::resolve_zone(&zones, zone.unwrap_or("1")).ok_or_else(|| {
        err("unknown-zone", format!("zona '{}' non valida nel layout '{}'", zone.unwrap_or("1"), def.id))
    })?;
    let rect = zones[idx].rect;
    let (primary, secondary, dx, dy) = geom::zone_to_actions(&rect, area);

    // Garanzia floating (best effort): lo snap richiede finestra floating.
    let floating = win.as_ref().and_then(|w| w.get("floating").and_then(|x| x.as_bool()));
    if floating == Some(false) {
        let _ = d.umbriel.action(
            json!({ "cmd": "action", "action": "window-toggle-floating", "window": window_id }),
            TIMEOUT,
        );
    }
    // Le extent (`window-set-primary/secondary-extent`) agiscono solo sulla
    // finestra focus e Umbriel 1.1.0 rifiuta il campo `window`: focus prima.
    snap::ensure_focused(d, window_id)?;
    // Ordine consigliato: resize prima, move dopo (docs §6).
    for act in [
        json!({ "cmd": "action", "action": "window-set-primary-extent", "fraction": primary }),
        json!({ "cmd": "action", "action": "window-set-secondary-extent", "fraction": secondary }),
        json!({ "cmd": "action", "action": "window-move-to", "anchor": "top_left", "x": dx, "y": dy, "window": window_id }),
    ] {
        d.umbriel.action(act, TIMEOUT).map_err(map_umbriel_err)?;
    }
    Ok(json!({
        "windowId": window_id,
        "layoutId": def.id,
        "zoneId": zones[idx].id,
        "geometry": { "x": rect.x, "y": rect.y, "w": rect.w, "h": rect.h },
    }))
}

// --- Debounce auto-apply (stato di modulo, non persistito) ---------------

/// Per finestra: (firma geometria, conteggio consecutivi, già applicata).
fn debounce() -> &'static Mutex<HashMap<String, (String, u32, bool)>> {
    static M: OnceLock<Mutex<HashMap<String, (String, u32, bool)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

fn window_signature(w: &Value) -> String {
    let g = |k: &str| w.get(k).map(|v| v.to_string()).unwrap_or_default();
    format!("{}|{}|{}|{}|{}", g("x"), g("y"), g("w"), g("h"), g("output"))
}

fn persist_entries(d: &Daemon, entries: &[AppEntry]) -> Result<(), String> {
    Store::write_json_atomic(
        &d.store.config_path("app-zone-history.json"),
        &json!({ "version": 1, "entries": entries }),
    )
}

/// Consumer snapshot (mod.rs): auto-apply debounced delle regole.
pub fn on_snapshot(d: &Daemon, snap: &Value) {
    let windows = match snap.get("windows").and_then(|x| x.as_array()) {
        Some(a) => a.clone(),
        None => return,
    };
    let rules: Vec<AppEntry> = {
        let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        st.entries.iter().filter(|e| e.auto_apply).cloned().collect()
    };
    if rules.is_empty() {
        return;
    }
    for w in &windows {
        let app_id = match w.get("app_id").and_then(|x| x.as_str()) {
            Some(a) => a,
            None => continue,
        };
        let entry = match rules.iter().find(|e| e.app_id == app_id) {
            Some(e) => e.clone(),
            None => continue,
        };
        let layout_id = match &entry.layout_id {
            Some(id) => id.clone(),
            None => continue,
        };
        let win_id = match w.get("id").and_then(|x| x.as_str()) {
            Some(id) => id.to_string(),
            None => continue,
        };
        // Debounce: applica solo dopo ≥2 snapshot consecutivi stabili.
        let sig = window_signature(w);
        let should_apply = {
            let mut m = debounce().lock().unwrap_or_else(|e| e.into_inner());
            match m.get(&win_id) {
                Some((s, count, applied)) if s == &sig && !*applied => {
                    let c = count + 1;
                    if c >= 2 {
                        m.insert(win_id.clone(), (sig.clone(), c, true));
                        true
                    } else {
                        m.insert(win_id.clone(), (sig.clone(), c, false));
                        false
                    }
                }
                _ => {
                    m.insert(win_id.clone(), (sig.clone(), 1, false));
                    false
                }
            }
        };
        if !should_apply {
            continue;
        }
        // Eventuale spostamento sul workspace della regola.
        if let Some(ws) = &entry.workspace {
            let _ = d.umbriel.action(
                json!({ "cmd": "action", "action": "window-move-to-workspace", "name": ws, "window": win_id }),
                TIMEOUT,
            );
        }
        let _ = snap_window(d, &win_id, &layout_id, entry.zone_id.as_deref());
        // History: ultima applicazione (timestamp ISO 8601 + contatore).
        let entries = {
            let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = st.entries.iter_mut().find(|e| e.app_id == app_id) {
                e.layout_id = Some(layout_id);
                if entry.zone_id.is_some() {
                    e.zone_id = entry.zone_id.clone();
                }
                e.last_applied = store::now_iso8601();
                e.apply_count += 1;
            }
            st.entries.clone()
        };
        let _ = persist_entries(d, &entries);
    }
}

// --- Handler regole/history ------------------------------------------------

/// `rules list`: entry con autoApply=true.
pub fn handle_rules_list(d: &Daemon, _req: &Value) -> Value {
    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let rules: Vec<&AppEntry> = st.entries.iter().filter(|e| e.auto_apply).collect();
    wrap(Ok(json!({ "rules": rules })))
}

/// `rules set <app-id> --layout <id> [--zone] [--workspace] [--output] [--auto-apply]`.
pub fn handle_rules_set(d: &Daemon, req: &Value) -> Value {
    let app_id = match str_field(req, "appId").or_else(|| str_field(req, "app")) {
        Some(a) => a,
        None => return wrap(Err(err("internal", "rules set: manca appId"))),
    };
    let layout_id = match str_field(req, "layout").or_else(|| str_field(req, "layoutId")) {
        Some(l) => l,
        None => return wrap(Err(err("internal", "rules set: manca --layout"))),
    };
    let exists = d
        .registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&layout_id)
        .is_some();
    if !exists {
        return wrap(Err(err("unknown-layout", format!("layout '{}' inesistente", layout_id))));
    }
    let auto_apply = req
        .get("autoApply")
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
        || req.get("auto-apply").is_some();
    let entries = {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        match st.entries.iter_mut().find(|e| e.app_id == app_id) {
            Some(e) => {
                e.layout_id = Some(layout_id.clone());
                e.zone_id = str_field(req, "zone");
                e.workspace = str_field(req, "workspace");
                e.output = str_field(req, "output");
                e.auto_apply = auto_apply;
            }
            None => st.entries.push(AppEntry {
                app_id: app_id.clone(),
                layout_id: Some(layout_id.clone()),
                zone_id: str_field(req, "zone"),
                auto_apply,
                workspace: str_field(req, "workspace"),
                output: str_field(req, "output"),
                last_applied: store::now_iso8601(),
                apply_count: 0,
            }),
        }
        st.entries.clone()
    };
    if let Err(e) = persist_entries(d, &entries) {
        return wrap(Err(err("internal", e)));
    }
    wrap(Ok(json!({ "saved": true, "appId": app_id, "layoutId": layout_id, "autoApply": auto_apply })))
}

/// `rules remove <app-id>`: la regola cessa di applicarsi.
pub fn handle_rules_remove(d: &Daemon, req: &Value) -> Value {
    let app_id = match str_field(req, "appId").or_else(|| str_field(req, "app")) {
        Some(a) => a,
        None => return wrap(Err(err("internal", "rules remove: manca appId"))),
    };
    let entries = {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        let before = st.entries.len();
        st.entries.retain(|e| e.app_id != app_id);
        if st.entries.len() == before {
            return wrap(Ok(json!({ "removed": false, "appId": app_id })));
        }
        st.entries.clone()
    };
    if let Err(e) = persist_entries(d, &entries) {
        return wrap(Err(err("internal", e)));
    }
    wrap(Ok(json!({ "removed": true, "appId": app_id })))
}

/// `history show [<app-id>]`: ultima zona/layout per app.
pub fn handle_history_show(d: &Daemon, req: &Value) -> Value {
    let app_id = str_field(req, "appId").or_else(|| str_field(req, "app"));
    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let entries: Vec<&AppEntry> = match &app_id {
        Some(a) => st.entries.iter().filter(|e| &e.app_id == a).collect(),
        None => st.entries.iter().collect(),
    };
    wrap(Ok(json!({ "entries": entries })))
}

/// `history clear [<app-id>]`: azzera lastApplied/applyCount (le regole
/// autoApply restano).
pub fn handle_history_clear(d: &Daemon, req: &Value) -> Value {
    let app_id = str_field(req, "appId").or_else(|| str_field(req, "app"));
    let entries = {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        for e in st.entries.iter_mut() {
            if app_id.as_deref().map_or(true, |a| e.app_id == a) {
                e.last_applied = String::new();
                e.apply_count = 0;
            }
        }
        st.entries.clone()
    };
    if let Err(e) = persist_entries(d, &entries) {
        return wrap(Err(err("internal", e)));
    }
    wrap(Ok(json!({ "cleared": true, "appId": app_id })))
}