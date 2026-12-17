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

//! Hotkeys: materializzazione di `layout-hotkeys.json` come keybind in
//! `~/.config/umbriel/config.toml` (sezione `[keybinds]`, forma
//! `"chord" = { action = "spawn fzctl ..." }`) con `toml_edit` (preserva il
//! resto del file) + azione `config-reload` a Umbriel.
//!
//! `layout-hotkeys.json` è la fonte di verità; la config Umbriel è una
//! vista derivata (docs/ipc-protocol.md §6, schemas/layout-hotkeys.json).

use super::{err, Daemon, R};
use crate::geom::validate_chord;
use crate::log;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1500);

fn wrap(r: R<Value>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err((code, msg)) => json!({ "err": msg, "code": code }),
    }
}

/// Bind da materializzare: spawn di un comando fzctl oppure azione Umbriel
/// diretta (es. `focus-last` → `window-focus-last`).
enum Bind {
    Spawn(String),
    Direct(String),
}

/// Percorso della config utente di Umbriel (override env `UMBRIEL_CONFIG`).
fn umbriel_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("UMBRIEL_CONFIG") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".config/umbriel/config.toml")
}

/// Traduce un'azione dello schema layout-hotkeys.json in bind Umbriel.
fn action_to_bind(action: &Value) -> Result<Bind, (String, String)> {
    let t = action
        .get("type")
        .and_then(|x| x.as_str())
        .ok_or_else(|| err("internal", "hotkey action senza 'type'"))?;
    let window = action
        .get("window")
        .and_then(|x| x.as_str())
        .map(|s| format!(" --window {}", s))
        .unwrap_or_default();
    let cmd = match t {
        "snap-zone" => {
            let zone = action
                .get("zone")
                .and_then(|x| x.as_str())
                .ok_or_else(|| err("internal", "snap-zone senza 'zone'"))?;
            format!("fzctl snap --zone {}{}", zone, window)
        }
        "snap-bbox" => {
            let zones = action
                .get("zones")
                .and_then(|x| x.as_array())
                .ok_or_else(|| err("internal", "snap-bbox senza 'zones'"))?;
            let list: Vec<String> = zones
                .iter()
                .filter_map(|z| z.as_str())
                .map(|s| s.to_string())
                .collect();
            if list.len() < 2 {
                return Err(err("internal", "snap-bbox: servono almeno 2 zone"));
            }
            format!("fzctl snap --zones {}{}", list.join(","), window)
        }
        "cycle-next" => format!("fzctl cycle-next{}", window),
        "cycle-prev" => format!("fzctl cycle-prev{}", window),
        "layout-next" => "fzctl layout next".to_string(),
        "layout-prev" => "fzctl layout prev".to_string(),
        "layout-apply" => {
            let id = action
                .get("layoutId")
                .and_then(|x| x.as_str())
                .ok_or_else(|| err("internal", "layout-apply senza 'layoutId'"))?;
            format!("fzctl layout apply {}", id)
        }
        "overlay-toggle" => "fzctl overlay toggle".to_string(),
        "editor-open" => "fzctl editor open".to_string(),
        // focus-last non ha controparte fzctl: azione Umbriel diretta.
        "focus-last" => return Ok(Bind::Direct("window-focus-last".to_string())),
        other => {
            return Err(err(
                "internal",
                format!("tipo azione hotkey sconosciuto: '{}'", other),
            ))
        }
    };
    Ok(Bind::Spawn(cmd))
}

/// Estrae la lista dei binding da `st.hotkeys` (formato difensivo: array
/// oppure oggetto con campo `bindings`).
fn hotkey_bindings(d: &Daemon) -> Result<Vec<Value>, (String, String)> {
    let st = d.st.lock().unwrap_or_else(|e| e.into_inner());
    let v = serde_json::to_value(&st.hotkeys).unwrap_or_else(|_| json!([]));
    match &v {
        Value::Array(a) => Ok(a.clone()),
        Value::Object(_) => Ok(v
            .get("bindings")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default()),
        _ => Err(err("internal", "layout-hotkeys.json: formato inatteso")),
    }
}

/// `hotkeys apply`: valida chord (pattern + duplicati → `duplicate-chord`),
/// riscrive `[keybinds]` in config.toml e invia `config-reload`.
pub fn handle_hotkeys_apply(d: &Daemon, _req: &Value) -> Value {
    let bindings = match hotkey_bindings(d) {
        Ok(b) => b,
        Err(e) => return wrap(Err(e)),
    };
    // Validazione chord + rilevamento duplicati (tra binding enabled).
    let mut seen: Vec<String> = Vec::new();
    let mut entries: Vec<(String, Bind)> = Vec::new();
    for b in &bindings {
        let chord = match b.get("chord").and_then(|x| x.as_str()) {
            Some(c) => c.to_string(),
            None => return wrap(Err(err("internal", "hotkey binding senza 'chord'"))),
        };
        if let Err(e) = validate_chord(&chord) {
            return wrap(Err(err("internal", e)));
        }
        let enabled = b.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
        if !enabled {
            continue;
        }
        if seen.contains(&chord) {
            return wrap(Err(err("duplicate-chord", format!("chord '{}' duplicata", chord))));
        }
        seen.push(chord.clone());
        let action = b.get("action").cloned().unwrap_or(json!({}));
        match action_to_bind(&action) {
            Ok(bind) => entries.push((chord, bind)),
            Err((code, msg)) => return wrap(Err((code, msg))),
        }
    }

    // Riscrittura di [keybinds] in ~/.config/umbriel/config.toml.
    let path = umbriel_config_path();
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut doc: toml_edit::DocumentMut = match text.parse() {
        Ok(doc) => doc,
        Err(e) => {
            return wrap(Err(err(
                "internal",
                format!("config.toml Umbriel non valido ({}): {}", path.display(), e),
            )))
        }
    };
    {
        let kb_item = doc
            .as_table_mut()
            .entry("keybinds")
            .or_insert(toml_edit::table());
        let kb = match kb_item.as_table_mut() {
            Some(t) => t,
            None => {
                return wrap(Err(err(
                    "internal",
                    "sezione [keybinds] esistente non è una tabella",
                )))
            }
        };
        for (chord, bind) in &entries {
            let mut it = toml_edit::InlineTable::new();
            let action_str = match bind {
                Bind::Spawn(cmd) => format!("spawn {}", cmd),
                Bind::Direct(act) => act.clone(),
            };
            it.insert("action", toml_edit::Value::from(action_str));
            it.insert("repeat", toml_edit::Value::from(false));
            kb.insert(chord.as_str(), toml_edit::Item::Value(toml_edit::Value::from(it)));
        }
    }
    let out = doc.to_string();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("toml.tmp");
    if let Err(e) = fs::write(&tmp, out.as_bytes()).and_then(|_| fs::rename(&tmp, &path)) {
        return wrap(Err(err("internal", format!("scrittura config.toml: {}", e))));
    }

    // config-reload a Umbriel (la config è scritta comunque).
    let reload = d
        .umbriel
        .action(json!({ "cmd": "action", "action": "config-reload" }), TIMEOUT);
    if let Err(e) = &reload {
        log::warn(&format!("config-reload fallito ({}): config scritta comunque", e));
    }
    wrap(Ok(json!({
        "applied": entries.len(),
        "config": path.display().to_string(),
        "reload": reload.is_ok(),
    })))
}

/// `hotkeys list`: elenca i binding da `st.hotkeys`.
pub fn handle_hotkeys_list(d: &Daemon, _req: &Value) -> Value {
    match hotkey_bindings(d) {
        Ok(b) => wrap(Ok(json!({ "bindings": b }))),
        Err(e) => wrap(Err(e)),
    }
}
