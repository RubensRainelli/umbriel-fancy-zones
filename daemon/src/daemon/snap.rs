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

//! Snap zona singola e multi-zona (bbox) + verifica postuma (tolleranza 8 px).
//! Flusso (docs/architecture.md §6): usable_area → rettangoli zona →
//! `window-set-primary/secondary-extent` (clamp 0.1..1.0) poi
//! `window-move-to top_left` (resize→move). Divergenza > 8 px → un
//! ritentativo, poi evento `clamp-hint`.
use crate::daemon::{err, str_field, Daemon, R};
use crate::geom::{self, Rect, ResolvedZone, UsableArea};
use crate::layout::{self, AppEntry, LayoutDef, LayoutKind};
use crate::store;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
const ACTION_TIMEOUT: Duration = Duration::from_millis(1500);
const TOLERANCE_PX: i64 = 8;
const VERIFY_TIMEOUT: Duration = Duration::from_millis(600);
pub fn err_json(code: &str, msg: &str) -> Value { json!({ "err": msg, "code": code }) }
pub fn act(d: &Daemon, payload: Value) -> R<Value> {
    d.umbriel.action(payload, ACTION_TIMEOUT).map_err(|e| err("internal", e))
}
/// Finestra di destinazione: `--window <id>` o finestra focus (snapshot, fallback query `focused-window`).
pub fn resolve_window(d: &Daemon, req: &Value) -> R<Value> {
    if let Some(id) = str_field(req, "window") {
        let st = d.umbriel.state();
        if let Some(w) = st.windows.iter().find(|w| w.get("id").and_then(|x| x.as_str()) == Some(id.as_str())) {
            return Ok(w.clone());
        }
        return Err(err("no-focused-window", format!("finestra '{}' non trovata", id)));
    }
    let st = d.umbriel.state();
    if let Some(w) = st.windows.iter().find(|w| w.get("focused").and_then(|x| x.as_bool()) == Some(true)) {
        return Ok(w.clone());
    }
    d.umbriel.query("focused-window", Duration::from_millis(500)).map_err(|e| err("no-focused-window", e))
}
pub fn window_out_ws(w: &Value) -> (Option<String>, Option<String>) {
    let f = |k: &str| w.get(k).and_then(|x| x.as_str()).map(|s| s.to_string());
    (f("output"), f("workspace"))
}
/// `usable_area` dell'output di destinazione (`--output` o output finestra focus).
pub fn usable_area_for(d: &Daemon, output: Option<&str>) -> R<UsableArea> {
    let st = d.umbriel.state();
    let pick = |name: Option<&str>| -> Option<Value> {
        match name {
            Some(n) => st.outputs.iter().find(|o| o.get("name").and_then(|x| x.as_str()) == Some(n)).cloned(),
            None => st.outputs.iter().find(|o| o.get("enabled").and_then(|x| x.as_bool()) == Some(true))
                .or_else(|| st.outputs.first()).cloned(),
        }
    };
    let o = pick(output).ok_or_else(|| err("internal", "nessun output disponibile"))?;
    let ua = o.get("usable_area").ok_or_else(|| err("internal", "output senza usable_area"))?;
    let num = |k: &str| ua.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    Ok(UsableArea { x: num("x"), y: num("y"), w: num("width"), h: num("height") })
}
/// Layout attivo per (output, workspace) via binding + default.
pub fn active_layout(d: &Daemon, output: Option<&str>, workspace: Option<&str>) -> R<LayoutDef> {
    let id = {
        let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        layout::resolve_binding(&st.bindings, st.default_layout_id.as_deref(), output, workspace)
            .ok_or_else(|| err("unknown-layout", "nessun layout attivo per questo output/workspace"))?
    };
    let reg = d.registry.lock().unwrap_or_else(|e| e.into_inner());
    reg.get(&id).cloned().ok_or_else(|| err("unknown-layout", format!("layout '{}' non trovato", id)))
}
/// Rettangoli zona del layout sulla usable area. Grid: id = indice 1-based; canvas: id della zona.
pub fn layout_zones(layout: &LayoutDef, area: UsableArea) -> Vec<ResolvedZone> {
    match &layout.kind {
        LayoutKind::Grid { rows, columns, row_weights, column_weights } => geom::grid_rects(
            *rows, *columns, row_weights, column_weights, &layout.spacing, area,
        ).into_iter().enumerate()
            .map(|(i, rect)| ResolvedZone { id: (i + 1).to_string(), name: None, rect }).collect(),
        LayoutKind::Canvas { zones } => zones.iter()
            .map(|z| ResolvedZone { id: z.id.clone(), name: z.name.clone(), rect: geom::canvas_rect(z, area) }).collect(),
    }
}
/// Garantisce finestra floating: workspace tiled → `workspace-set-layout stacking`, altrimenti `window-toggle-floating`.
pub fn ensure_floating(d: &Daemon, w: &Value) -> R<()> {
    let is_floating = |v: &Value| v.get("floating").and_then(|x| x.as_bool()) == Some(true);
    if is_floating(w) { return Ok(()); }
    let ws = w.get("workspace").and_then(|x| x.as_str());
    let tiled = {
        let st = d.umbriel.state();
        st.workspaces.iter().any(|wsx| {
            (ws.is_none() || wsx.get("id").and_then(|x| x.as_str()) == ws || wsx.get("name").and_then(|x| x.as_str()) == ws)
                && matches!(wsx.get("layout").and_then(|x| x.as_str()), Some("scrolling") | Some("dwindle") | Some("master"))
        })
    };
    let wid = w.get("id").and_then(|x| x.as_str()).unwrap_or("");
    if tiled {
        act(d, json!({ "cmd": "action", "action": "workspace-set-layout", "layout": "stacking" }))?;
    } else {
        act(d, json!({ "cmd": "action", "action": "window-toggle-floating", "window": wid }))?;
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(50));
        let st = d.umbriel.state();
        if let Some(cur) = st.windows.iter().find(|x| x.get("id").and_then(|v| v.as_str()) == Some(wid)) {
            if is_floating(cur) { return Ok(()); }
        }
    }
    Err(err("not-floating", "finestra non floating dopo toggle/stacking"))
}
/// Mette a fuoco la finestra target se non è già quella focusata: le extent
/// (`window-set-primary/secondary-extent`) agiscono SOLO sulla finestra
/// focus e Umbriel 1.1.0 rifiuta il campo `window` per quelle azioni.
/// `window-move-to` tollera invece il campo `window`.
pub fn ensure_focused(d: &Daemon, window_id: &str) -> R<()> {
    let focused_id = {
        let st = d.umbriel.state();
        st.windows
            .iter()
            .find(|w| w.get("focused").and_then(|x| x.as_bool()) == Some(true))
            .and_then(|w| w.get("id").and_then(|x| x.as_str()))
            .map(|s| s.to_string())
    };
    if focused_id.as_deref() == Some(window_id) {
        return Ok(());
    }
    act(d, json!({ "cmd": "action", "action": "window-focus", "window": window_id }))?;
    Ok(())
}
/// Applica un rettangolo alla finestra: resize→move (architecture.md §6).
pub fn apply_rect(d: &Daemon, window_id: &str, rect: &Rect, area: UsableArea) -> R<()> {
    ensure_focused(d, window_id)?;
    let (primary, secondary, dx, dy) = geom::zone_to_actions(rect, area);
    // Niente campo `window` sulle extent: agiscono solo sulla finestra focus.
    act(d, json!({ "cmd": "action", "action": "window-set-primary-extent", "fraction": primary }))?;
    act(d, json!({ "cmd": "action", "action": "window-set-secondary-extent", "fraction": secondary }))?;
    act(d, json!({ "cmd": "action", "action": "window-move-to", "anchor": "top_left", "x": dx, "y": dy, "window": window_id }))?;
    Ok(())
}
/// Verifica postuma: attende un nuovo snapshot `windows` e confronta la geometria entro `TOLERANCE_PX`.
pub fn verify_geometry(d: &Daemon, window_id: &str, rect: &Rect) -> bool {
    let seq0 = d.umbriel.state().windows_seq;
    let start = Instant::now();
    while start.elapsed() < VERIFY_TIMEOUT {
        std::thread::sleep(Duration::from_millis(40));
        let st = d.umbriel.state();
        if st.windows_seq != seq0 {
            if let Some(w) = st.windows.iter().find(|x| x.get("id").and_then(|v| v.as_str()) == Some(window_id)) {
                let near = |k: &str, expect: i64| {
                    w.get(k).and_then(|v| v.as_i64()).map(|got| (got - expect).abs() <= TOLERANCE_PX).unwrap_or(true)
                };
                return near("x", rect.x) && near("y", rect.y) && near("w", rect.w) && near("h", rect.h);
            }
        }
    }
    true
}
/// Aggiorna finestra→zona in `d.st` e persiste history (app-zone-history.json + state.json).
pub fn record_zone(d: &Daemon, w: &Value, layout_id: &str, zone_id: &str) {
    let wid = w.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let app_id = w.get("app_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let now = store::now_iso8601();
    {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        if !wid.is_empty() { st.window_zones.insert(wid, zone_id.to_string()); }
        if !app_id.is_empty() {
            match st.entries.iter_mut().find(|e| e.app_id == app_id) {
                Some(e) => { e.layout_id = Some(layout_id.to_string()); e.zone_id = Some(zone_id.to_string()); e.last_applied = now; e.apply_count += 1; }
                None => st.entries.push(AppEntry {
                    app_id, layout_id: Some(layout_id.to_string()), zone_id: Some(zone_id.to_string()),
                    auto_apply: false, workspace: None, output: None, last_applied: now, apply_count: 1,
                }),
            }
        }
    }
    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let _ = crate::daemon::state::save_state(&d.store, &st);
}
/// Handler `snap`: zona singola (`--zone <id|indice>`) o bbox multi-zona (`--zones <id,id,...>`).
pub fn handle_snap(d: &Daemon, req: &Value) -> Value {
    let w = match resolve_window(d, req) { Ok(w) => w, Err((code, msg)) => return err_json(&code, &msg) };
    let wid = w.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (output, workspace) = window_out_ws(&w);
    let output_arg = str_field(req, "output").or(output);
    let area = match usable_area_for(d, output_arg.as_deref()) { Ok(a) => a, Err((code, msg)) => return err_json(&code, &msg) };
    let layout = match active_layout(d, output_arg.as_deref(), workspace.as_deref()) { Ok(l) => l, Err((code, msg)) => return err_json(&code, &msg) };
    let zones = layout_zones(&layout, area);
    let (rect, zone_label) = match str_field(req, "zones") {
        Some(list) => {
            let mut rects = Vec::new();
            for spec in list.split(',') {
                match geom::resolve_zone(&zones, spec.trim()) {
                    Some(i) => rects.push(zones[i].rect),
                    None => return err_json("unknown-zone", &format!("zona '{}' non trovata nel layout '{}'", spec.trim(), layout.id)),
                }
            }
            match geom::bbox_union(&rects) {
                Some(r) => (r, list),
                None => return err_json("unknown-zone", "elenco zone vuoto"),
            }
        }
        None => {
            let spec = str_field(req, "zone").unwrap_or_else(|| "1".to_string());
            match geom::resolve_zone(&zones, &spec) {
                Some(i) => (zones[i].rect, zones[i].id.clone()),
                None => return err_json("unknown-zone", &format!("zona '{}' non trovata nel layout '{}'", spec, layout.id)),
            }
        }
    };
    if let Err((code, msg)) = ensure_floating(d, &w) { return err_json(&code, &msg); }
    if let Err((code, msg)) = apply_rect(d, &wid, &rect, area) { return err_json(&code, &msg); }
    // Verifica postuma: un ritentativo, poi evento `clamp-hint`.
    if !verify_geometry(d, &wid, &rect) {
        let _ = apply_rect(d, &wid, &rect, area);
        if !verify_geometry(d, &wid, &rect) {
            d.hub.push_event("error", json!({ "code": "clamp-hint",
                "message": format!("geometria finestra divergente dalla zona '{}' di più di {} px", zone_label, TOLERANCE_PX) }));
        }
    }
    record_zone(d, &w, &layout.id, &zone_label);
    json!({ "ok": { "windowId": wid, "layoutId": layout.id, "zoneId": zone_label,
        "geometry": { "x": rect.x, "y": rect.y, "w": rect.w, "h": rect.h } } })
}
