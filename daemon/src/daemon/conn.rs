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

//! Helper sulla connessione Umbriel (`UmbrielHandle`): finestra focus,
//! usable area dell'output di destinazione, azioni tipizzate con la
//! gestione errori di docs/architecture.md §7:
//! - `window-move-to` su finestra non floating → `window-toggle-floating`
//!   e ritentare una volta; se ripete, errore al client.
//! - Workspace in layout tiled → `workspace-set-layout stacking` di
//!   garanzia prima dello snap (best effort).

use crate::daemon::{err, R};
use crate::geom::{zone_to_actions, Rect, UsableArea};
use crate::umbriel::UmbrielHandle;
use serde_json::{json, Value};
use std::time::Duration;

/// Timeout delle azioni/query verso Umbriel (client timeout 2000 ms).
const TIMEOUT: Duration = Duration::from_millis(1500);

/// Mappa un errore string di `UmbrielHandle` nel codice standard IPC.
fn map_err(msg: String) -> (String, String) {
    let lower = msg.to_lowercase();
    if lower.contains("no focused window") {
        err("no-focused-window", msg)
    } else if lower.contains("socket-unavailable") || lower.contains("timeout") {
        err("socket-unavailable", msg)
    } else {
        err("internal", msg)
    }
}

/// Finestra focus (entry Umbriel, stesso shape di `windows`).
pub fn focused_window(h: &UmbrielHandle) -> R<Value> {
    match h.query("focused-window", TIMEOUT) {
        Ok(v) if !v.is_null() => Ok(v),
        Ok(_) => Err(err("no-focused-window", "nessuna finestra focus")),
        Err(msg) => Err(map_err(msg)),
    }
}

/// Window-id della finestra focus (o di `window` se fornito).
pub fn focused_window_id(h: &UmbrielHandle, window: Option<&str>) -> R<String> {
    if let Some(w) = window {
        return Ok(w.to_string());
    }
    let fw = focused_window(h)?;
    fw.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())
        .ok_or_else(|| err("no-focused-window", "focused-window senza campo id"))
}

/// Entry della finestra focus (o della finestra `window`): dai dati in
/// stato (snapshot subscribe), con query di fallback.
pub fn window_entry(h: &UmbrielHandle, window: Option<&str>) -> Option<Value> {
    let id = match window {
        Some(w) => w.to_string(),
        None => {
            let fw = focused_window(h).ok()?;
            fw.get("id")?.as_str()?.to_string()
        }
    };
    let st = h.state();
    st.windows
        .iter()
        .find(|w| w.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
        .cloned()
        .or_else(|| h.query("focused-window", TIMEOUT).ok())
}

/// `usable_area` dell'output di destinazione: `output` se fornito, altrimenti
/// l'output focusato (o il primo abilitato).
pub fn usable_area(h: &UmbrielHandle, output: Option<&str>) -> R<UsableArea> {
    let st = h.state();
    let outputs = &st.outputs;
    let found = match output {
        Some(name) => outputs.iter().find(|o| o.get("name").and_then(|v| v.as_str()) == Some(name)),
        None => outputs
            .iter()
            .find(|o| o.get("focused").and_then(|v| v.as_bool()) == Some(true))
            .or_else(|| {
                outputs.iter().find(|o| {
                    o.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true)
                        && o.get("powered").and_then(|v| v.as_bool()).unwrap_or(true)
                })
            }),
    };
    let o = found.ok_or_else(|| {
        err(
            "internal",
            match output {
                Some(n) => format!("output '{}' non trovato negli snapshot Umbriel", n),
                None => "nessun output attivo disponibile".to_string(),
            },
        )
    })?;
    let ua = o.get("usable_area").ok_or_else(|| {
        err("internal", "entry output senza campo usable_area")
    })?;
    let area = UsableArea {
        x: ua.get("x").and_then(|v| v.as_i64()).unwrap_or(0),
        y: ua.get("y").and_then(|v| v.as_i64()).unwrap_or(0),
        w: ua.get("width").and_then(|v| v.as_i64()).unwrap_or(0),
        h: ua.get("height").and_then(|v| v.as_i64()).unwrap_or(0),
    };
    if area.w <= 0 || area.h <= 0 {
        return Err(err("internal", "usable area dell'output vuota (output disabilitato?)"));
    }
    Ok(area)
}

fn action(h: &UmbrielHandle, payload: Value) -> Result<Value, String> {
    h.action(payload, TIMEOUT)
}

/// Garanzie prima dello snap (best effort, errori loggati non fatali):
/// - finestra non floating → `window-toggle-floating`;
/// - workspace in layout tiled → `workspace-set-layout stacking`.
pub fn ensure_snap_ready(h: &UmbrielHandle, window: Option<&str>) {
    let entry = match window_entry(h, window) {
        Some(e) => e,
        None => return,
    };
    let floating = entry.get("floating").and_then(|v| v.as_bool()).unwrap_or(true);
    if !floating {
        let mut p = json!({ "cmd": "action", "action": "window-toggle-floating" });
        if let Some(id) = entry.get("id").and_then(|v| v.as_str()) {
            p["window"] = json!(id);
        }
        if let Err(e) = action(h, p) {
            crate::log::warn(&format!("window-toggle-floating di garanzia fallita: {}", e));
        }
    }
    // Workspace tiled → stacking di garanzia.
    let ws_name = entry.get("workspace").and_then(|v| v.as_str());
    if let Some(ws) = ws_name {
        let st = h.state();
        let tiled = st.workspaces.iter().any(|w| {
            w.get("name").and_then(|v| v.as_str()) == Some(ws)
                && matches!(
                    w.get("layout").and_then(|v| v.as_str()),
                    Some("scrolling") | Some("dwindle") | Some("master")
                )
        });
        if tiled {
            let p = json!({ "cmd": "action", "action": "workspace-set-layout", "layout": "stacking" });
            if let Err(e) = action(h, p) {
                crate::log::warn(&format!("workspace-set-layout stacking di garanzia fallita: {}", e));
            }
        }
    }
}

/// Applica una zona alla finestra: resize (extent primario/secundario come
/// frazioni della usable area) poi move `top_left` con offset relativi.
/// Le extent agiscono SOLO sulla finestra focus (Umbriel 1.1.0 rifiuta il
/// campo `window` per `window-set-primary/secondary-extent`): se il target
/// non è focusato, viene messo a fuoco prima (no-op se già focusato).
/// Se il move fallisce perché la finestra non è floating, esegue
/// `window-toggle-floating` e ritenta una sola volta.
pub fn apply_zone(h: &UmbrielHandle, window: Option<&str>, rect: &Rect, area: UsableArea) -> R<()> {
    if let Some(w) = window {
        let focused_id = {
            let st = h.state();
            st.windows
                .iter()
                .find(|x| x.get("focused").and_then(|v| v.as_bool()) == Some(true))
                .and_then(|x| x.get("id").and_then(|v| v.as_str()))
                .map(|s| s.to_string())
        };
        if focused_id.as_deref() != Some(w) {
            let p = json!({ "cmd": "action", "action": "window-focus", "window": w });
            action(h, p).map_err(map_err)?;
        }
    }
    let (primary, secondary, dx, dy) = zone_to_actions(rect, area);
    let mut move_payload = json!({
        "cmd": "action",
        "action": "window-move-to",
        "anchor": "top_left",
        "x": dx,
        "y": dy,
    });
    if let Some(w) = window {
        move_payload["window"] = json!(w);
    }

    // Ordine: resize → move (il move clampa nella usable area).
    for (name, fraction) in [
        ("window-set-primary-extent", primary),
        ("window-set-secondary-extent", secondary),
    ] {
        // Niente campo `window`: le extent agiscono solo sulla finestra focus.
        let p = json!({ "cmd": "action", "action": name, "fraction": fraction });
        if let Err(e) = action(h, p) {
            return Err(map_err(e));
        }
    }

    match action(h, move_payload.clone()) {
        Ok(_) => Ok(()),
        Err(e) => {
            let lower = e.to_lowercase();
            if lower.contains("floating") || lower.contains("tiled") || lower.contains("tile") {
                // Finestra non floating: toggle e ritentare una volta.
                let mut t = json!({ "cmd": "action", "action": "window-toggle-floating" });
                if let Some(w) = window {
                    t["window"] = json!(w);
                }
                let _ = action(h, t);
                action(h, move_payload).map_err(map_err)?;
                Ok(())
            } else {
                Err(map_err(e))
            }
        }
    }
}
