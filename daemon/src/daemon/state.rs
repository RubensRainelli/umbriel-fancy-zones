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

//! Stato in memoria del daemon + persistenza atomica dei 4 file JSON.
//!
//! File letti/scritti in `~/.config/umbriel-fancy-zones/` (schemi in
//! `schemas/`): `applied-layouts.json`, `app-zone-history.json`,
//! `layout-hotkeys.json` + stato runtime `state.json` (cursori cycling e
//! finestra→zona). File mancanti/corrotti → default documentati + log,
//! mai crash. Scrittura sempre temp + rename (via `Store`).

use crate::layout::{AppEntry, Binding};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

fn default_true() -> bool {
    true
}

/// Azione di un binding hotkey (schemas/layout-hotkeys.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyAction {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zones: Option<Vec<String>>,
    #[serde(rename = "layoutId", default, skip_serializing_if = "Option::is_none")]
    pub layout_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
}

/// Binding chord → azione (una entry di layout-hotkeys.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hotkey {
    pub chord: String,
    pub action: HotkeyAction,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Stato completo del daemon: ciò che è in memoria e viene persistito.
#[derive(Debug, Clone)]
pub struct DaemonState {
    /// Binding (output, workspace) → layoutId (applied-layouts.json).
    pub bindings: Vec<Binding>,
    /// Regole app_id + history (app-zone-history.json).
    pub entries: Vec<AppEntry>,
    /// Chord → azione (layout-hotkeys.json).
    pub hotkeys: Vec<Hotkey>,
    /// Layout usato quando nessun binding corrisponde.
    pub default_layout_id: Option<String>,
    /// window id → zona corrente (id o indice 1-based come stringa).
    pub window_zones: HashMap<String, String>,
    /// window id → indice 0-based della zona (cursore di cycling).
    pub cycle_index: HashMap<String, usize>,
    /// output name → ultimo layout applicato.
    pub last_layout_by_output: HashMap<String, String>,
}

impl Default for DaemonState {
    fn default() -> Self {
        Self {
            bindings: Vec::new(),
            entries: Vec::new(),
            hotkeys: Vec::new(),
            default_layout_id: Some("grid-2x2".to_string()),
            window_zones: HashMap::new(),
            cycle_index: HashMap::new(),
            last_layout_by_output: HashMap::new(),
        }
    }
}

fn parse_map(v: &Value, key: &str) -> HashMap<String, String> {
    v.get(key)
        .and_then(|x| serde_json::from_value::<HashMap<String, String>>(x.clone()).ok())
        .unwrap_or_default()
}

/// Carica lo stato dai 4 file JSON. Ogni file mancante/corrotto → default
/// + log (mai crash).
pub fn load_state(store: &Store) -> DaemonState {
    let mut st = DaemonState::default();

    // applied-layouts.json: bindings + defaultLayoutId.
    let doc = Store::load_or_default(
        &store.config_path("applied-layouts.json"),
        crate::store::default_applied_layouts(),
        "applied-layouts.json",
    );
    if let Ok(b) = serde_json::from_value::<Vec<Binding>>(
        doc.get("bindings").cloned().unwrap_or(Value::Array(vec![])),
    ) {
        st.bindings = b;
    } else {
        crate::log::warn("applied-layouts.json: 'bindings' non valido, uso vuoto");
    }
    st.default_layout_id = doc
        .get("defaultLayoutId")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    // app-zone-history.json: entries (regole + history).
    let doc = Store::load_or_default(
        &store.config_path("app-zone-history.json"),
        crate::store::default_app_history(),
        "app-zone-history.json",
    );
    if let Ok(e) = serde_json::from_value::<Vec<AppEntry>>(
        doc.get("entries").cloned().unwrap_or(Value::Array(vec![])),
    ) {
        st.entries = e;
    } else {
        crate::log::warn("app-zone-history.json: 'entries' non valido, uso vuoto");
    }

    // layout-hotkeys.json: chord → azione.
    let doc = Store::load_or_default(
        &store.config_path("layout-hotkeys.json"),
        crate::store::default_hotkeys(),
        "layout-hotkeys.json",
    );
    if let Ok(h) = serde_json::from_value::<Vec<Hotkey>>(
        doc.get("bindings").cloned().unwrap_or(Value::Array(vec![])),
    ) {
        st.hotkeys = h;
    } else {
        crate::log::warn("layout-hotkeys.json: 'bindings' non valido, uso vuoto");
    }

    // state.json runtime: finestra→zona + ultimo layout per output.
    let doc = Store::load_or_default(&store.state_path(), crate::store::default_state(), "state.json");
    st.window_zones = parse_map(&doc, "windowZones");
    st.last_layout_by_output = parse_map(&doc, "lastLayoutByOutput");

    st
}

/// Persiste lo stato nei 4 file con scrittura atomica (temp + rename).
/// Gli errori di scrittura sono loggati, non propagati (il daemon non
/// deve morire per un disco pieno).
pub fn save_state(store: &Store, st: &DaemonState) {
    let bindings = serde_json::to_value(&st.bindings).unwrap_or(Value::Array(vec![]));
    let doc = serde_json::json!({
        "version": 1,
        "bindings": bindings,
        "defaultLayoutId": st.default_layout_id,
    });
    if let Err(e) = Store::write_json_atomic(&store.config_path("applied-layouts.json"), &doc) {
        crate::log::warn(&format!("salvo applied-layouts.json: {}", e));
    }

    let entries = serde_json::to_value(&st.entries).unwrap_or(Value::Array(vec![]));
    let doc = serde_json::json!({ "version": 1, "entries": entries });
    if let Err(e) = Store::write_json_atomic(&store.config_path("app-zone-history.json"), &doc) {
        crate::log::warn(&format!("salvo app-zone-history.json: {}", e));
    }

    let hotkeys = serde_json::to_value(&st.hotkeys).unwrap_or(Value::Array(vec![]));
    let doc = serde_json::json!({ "version": 1, "bindings": hotkeys });
    if let Err(e) = Store::write_json_atomic(&store.config_path("layout-hotkeys.json"), &doc) {
        crate::log::warn(&format!("salvo layout-hotkeys.json: {}", e));
    }

    let doc = serde_json::json!({
        "version": 1,
        "windowZones": st.window_zones,
        "lastLayoutByOutput": st.last_layout_by_output,
    });
    if let Err(e) = Store::write_json_atomic(&store.state_path(), &doc) {
        crate::log::warn(&format!("salvo state.json: {}", e));
    }
}