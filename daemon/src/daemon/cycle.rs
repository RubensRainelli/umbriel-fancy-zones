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

//! Cycling zone per finestra con wrap (docs/architecture.md §4c).
//!
//! Cursor `{layoutId, zoneIndex}` per finestra in `d.st`
//! (`cycle_index: HashMap<String, usize>`, 0-based), persistito in
//! `state.json`. Ogni ciclo applica la zona successiva/precedente del
//! layout attivo (con wrap) e pusha l'evento `cycle.state` per l'OSD.

use crate::daemon::{str_field, Daemon};
use crate::daemon::snap;
use serde_json::{json, Value};

/// Handler `cycle-next`: zona successiva nel layout attivo (wrap).
pub fn handle_cycle_next(d: &Daemon, req: &Value) -> Value {
    cycle(d, req, false)
}

/// Handler `cycle-prev`: zona precedente nel layout attivo (wrap).
pub fn handle_cycle_prev(d: &Daemon, req: &Value) -> Value {
    cycle(d, req, true)
}

fn cycle(d: &Daemon, req: &Value, prev: bool) -> Value {
    let w = match snap::resolve_window(d, req) {
        Ok(w) => w,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let wid = w.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (output, workspace) = snap::window_out_ws(&w);
    let output_arg = str_field(req, "output").or(output);
    let area = match snap::usable_area_for(d, output_arg.as_deref()) {
        Ok(a) => a,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let layout = match snap::active_layout(d, output_arg.as_deref(), workspace.as_deref()) {
        Ok(l) => l,
        Err((code, msg)) => return snap::err_json(&code, &msg),
    };
    let zones = snap::layout_zones(&layout, area);
    let count = zones.len();
    if count == 0 {
        return snap::err_json("unknown-layout", &format!("layout '{}' senza zone", layout.id));
    }
    // Cursor: senza cursor si parte da indice 0 (next) o ultimo (prev).
    let idx = {
        let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        let cur = st.cycle_index.get(&wid).copied();
        match cur {
            Some(i) => {
                if prev {
                    (i + count - 1) % count
                } else {
                    (i + 1) % count
                }
            }
            None => {
                if prev {
                    count - 1
                } else {
                    0
                }
            }
        }
    };
    let zone = &zones[idx];
    if let Err((code, msg)) = snap::ensure_floating(d, &w) {
        return snap::err_json(&code, &msg);
    }
    if let Err((code, msg)) = snap::apply_rect(d, &wid, &zone.rect, area) {
        return snap::err_json(&code, &msg);
    }
    {
        let mut st = d.st.lock().unwrap_or_else(|e| e.into_inner());
        st.cycle_index.insert(wid.clone(), idx);
        st.window_zones.insert(wid.clone(), zone.id.clone());
    }
    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let _ = crate::daemon::state::save_state(&d.store, &st);
    d.hub.push_event(
        "cycle.state",
        json!({
            "windowId": wid,
            "layoutId": layout.id,
            "zoneId": zone.id,
            "zoneIndex": idx,
            "zoneCount": count,
        }),
    );
    json!({
        "ok": {
            "windowId": wid,
            "layoutId": layout.id,
            "zoneId": zone.id,
            "zoneIndex": idx,
            "zoneCount": count,
            "geometry": { "x": zone.rect.x, "y": zone.rect.y, "w": zone.rect.w, "h": zone.rect.h }
        }
    })
}
