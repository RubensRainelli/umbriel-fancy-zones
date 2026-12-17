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

//! Persistenza atomica dei file JSON di configurazione e stato.
//!
//! - Config: `~/.config/umbriel-fancy-zones/` (4 file, schemi in schemas/).
//! - Stato runtime: `~/.local/state/umbriel-fancy-zones/state.json`.
//!
//! Regole (docs/ipc-protocol.md §8): scrittura sempre temp + `rename`
//! atomico; file mancanti/corrotti all'avvio → default documentati + log,
//! mai crash.

use crate::log;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Percorsi di persistenza del daemon.
#[derive(Debug, Clone)]
pub struct Store {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let config_dir = std::env::var("UMBRIEL_FZ_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new(&home).join(".config/umbriel-fancy-zones"));
        let state_dir = std::env::var("UMBRIEL_FZ_STATE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new(&home).join(".local/state/umbriel-fancy-zones"));
        Self { config_dir, state_dir }
    }

    pub fn config_path(&self, name: &str) -> PathBuf {
        self.config_dir.join(name)
    }

    pub fn state_path(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }

    /// Scrittura atomica: temp nella stessa directory + rename.
    pub fn write_json_atomic(path: &Path, value: &Value) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("creo directory {}: {}", parent.display(), e))?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(value)
            .map_err(|e| format!("serializzazione JSON: {}", e))?;
        fs::write(&tmp, text.as_bytes())
            .map_err(|e| format!("scrivo {}: {}", tmp.display(), e))?;
        fs::rename(&tmp, path)
            .map_err(|e| format!("rename {} → {}: {}", tmp.display(), path.display(), e))?;
        Ok(())
    }

    /// Carica un JSON; se manca o è corrotto logga e ritorna il default.
    pub fn load_or_default(path: &Path, default: Value, what: &str) -> Value {
        match fs::read_to_string(path) {
            Err(_) => {
                log::info(&format!(
                    "{}: file assente ({}), uso default",
                    what,
                    path.display()
                ));
                default
            }
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(v) => v,
                Err(e) => {
                    log::warn(&format!(
                        "{}: file corrotto ({}), uso default: {}",
                        what,
                        path.display(),
                        e
                    ));
                    default
                }
            },
        }
    }
}

/// Default documentati dei 4 file di config (validi contro gli schemi).
pub fn default_custom_layouts() -> Value {
    json!({
        "version": 1,
        "layouts": [
            {
                "id": "grid-2x2-gap",
                "name": "Griglia 2x2 (gap 8px)",
                "type": "grid",
                "rows": 2,
                "columns": 2,
                "spacing": { "around": 8, "between": 8 },
                "source": "custom"
            }
        ]
    })
}

pub fn default_applied_layouts() -> Value {
    json!({ "version": 1, "bindings": [], "defaultLayoutId": "grid-2x2" })
}

pub fn default_hotkeys() -> Value {
    json!({ "version": 1, "bindings": [] })
}

pub fn default_app_history() -> Value {
    json!({ "version": 1, "entries": [] })
}

/// Default dello stato runtime (cursori di cycling + ultimo layout per output).
pub fn default_state() -> Value {
    json!({
        "version": 1,
        "windowZones": {},
        "lastLayoutByOutput": {}
    })
}

/// Timestamp ISO 8601 UTC (es. 2026-12-17T14:30:00Z), senza dipendenze.
pub fn now_iso8601() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs.div_euclid(86400));
    let tod = secs.rem_euclid(86400);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Algoritmo "civil_from_days" (Howard Hinnant): giorni dall'epoch → data.
pub fn civil_from_days_pub(z: i64) -> (i64, u32, u32) {
    civil_from_days(z)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_e_load() {
        let dir = std::env::temp_dir().join("umbriel-fz-test-store");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("test.json");
        let v = json!({ "version": 1, "x": [1, 2, 3] });
        Store::write_json_atomic(&path, &v).unwrap();
        let loaded = Store::load_or_default(&path, json!({}), "test");
        assert_eq!(loaded, v);
        // Il file tmp non deve restare.
        assert!(!dir.join("test.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_corrotto_default() {
        let dir = std::env::temp_dir().join("umbriel-fz-test-store2");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.json");
        fs::write(&path, b"{corrotto!!!").unwrap();
        let loaded = Store::load_or_default(&path, json!({ "fallback": true }), "test");
        assert_eq!(loaded, json!({ "fallback": true }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn iso8601_format() {
        let s = now_iso8601();
        assert_eq!(s.len(), 20);
        assert!(s.ends_with('Z'));
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[10..11], "T");
    }

    #[test]
    fn civil_from_days_note() {
        // 1970-01-01
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2026-12-17 (giorni dall'epoch: 20804)
        assert_eq!(civil_from_days(20804), (2026, 12, 17));
    }
}