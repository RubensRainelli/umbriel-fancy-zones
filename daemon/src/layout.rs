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

//! Definizioni layout: built-in riservati + custom da `custom-layouts.json`.
//!
//! Gli id reserved sono (docs/architecture.md §1): `rows-1`, `rows-2`,
//! `rows-3`, `columns-1`, `columns-2`, `columns-3`, `grid-2x2`, `grid-3x3`,
//! `priority-grid`, `focus`.

use crate::geom::{Spacing, ZoneSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Tipo di layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutKind {
    Grid {
        rows: usize,
        columns: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        row_weights: Vec<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        column_weights: Vec<f64>,
    },
    Canvas {
        zones: Vec<ZoneSpec>,
    },
}

/// Origine della definizione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutSource {
    BuiltIn,
    Custom,
}

/// Definizione completa di un layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutDef {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: LayoutKind,
    #[serde(default)]
    pub spacing: Spacing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    #[serde(default = "default_source")]
    pub source: LayoutSource,
}

fn default_source() -> LayoutSource {
    LayoutSource::Custom
}

impl LayoutDef {
    /// Id riservati built-in (non riutilizzabili da layout custom).
    pub fn is_reserved_id(id: &str) -> bool {
        matches!(
            id,
            "rows-1"
                | "rows-2"
                | "rows-3"
                | "columns-1"
                | "columns-2"
                | "columns-3"
                | "grid-2x2"
                | "grid-3x3"
                | "priority-grid"
                | "focus"
        )
    }

    /// Numero di zone del layout.
    pub fn zone_count(&self) -> usize {
        match &self.kind {
            LayoutKind::Grid { rows, columns, .. } => rows * columns,
            LayoutKind::Canvas { zones } => zones.len(),
        }
    }

    /// Serializzazione JSON conforme a schemas/custom-layouts.json.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Serializzazione nel formato FLAT dello schema (type: "grid"|"canvas"
    /// come stringa, rows/columns/rowWeights/columnWeights/zones al top
    /// level): è il formato che `validate_layout_value` (e il loader
    /// all'avvio) accetta. Usato SOLO per la persistenza (`customs_json`);
    /// `to_json` invece produce la forma serde taggata (`type: {grid:{...}}`),
    /// voluta dai payload verso il plugin (editor.open, layout.show).
    pub fn to_flat_json(&self) -> Value {
        let mut v = match &self.kind {
            LayoutKind::Grid { rows, columns, row_weights, column_weights } => {
                let mut g = json!({
                    "type": "grid",
                    "rows": rows,
                    "columns": columns,
                });
                if !row_weights.is_empty() {
                    g["rowWeights"] = json!(row_weights);
                }
                if !column_weights.is_empty() {
                    g["columnWeights"] = json!(column_weights);
                }
                g
            }
            LayoutKind::Canvas { zones } => json!({ "type": "canvas", "zones": zones }),
        };
        if let Some(obj) = v.as_object_mut() {
            obj.insert("id".into(), json!(self.id));
            obj.insert("name".into(), json!(self.name));
            obj.insert(
                "spacing".into(),
                json!({ "around": self.spacing.around, "between": self.spacing.between }),
            );
            if let Some(m) = &self.monitor {
                obj.insert("monitor".into(), json!(m));
            }
            obj.insert("source".into(), json!(self.source));
        }
        v
    }
}

/// Layout built-in con id riservati.
pub fn builtin_layouts() -> Vec<LayoutDef> {
    let grid = |id: &str, name: &str, rows: usize, columns: usize, rw: Vec<f64>, cw: Vec<f64>| LayoutDef {
        id: id.into(),
        name: name.into(),
        kind: LayoutKind::Grid { rows, columns, row_weights: rw, column_weights: cw },
        spacing: Spacing::default(),
        monitor: None,
        source: LayoutSource::BuiltIn,
    };
    vec![
        grid("rows-1", "1 riga", 1, 1, vec![], vec![]),
        grid("rows-2", "2 righe", 2, 1, vec![], vec![]),
        grid("rows-3", "3 righe", 3, 1, vec![], vec![]),
        grid("columns-1", "1 colonna", 1, 1, vec![], vec![]),
        grid("columns-2", "2 colonne", 1, 2, vec![], vec![]),
        grid("columns-3", "3 colonne", 1, 3, vec![], vec![]),
        grid("grid-2x2", "Griglia 2x2", 2, 2, vec![], vec![]),
        grid("grid-3x3", "Griglia 3x3", 3, 3, vec![], vec![]),
        // priority-grid: 2x2 con zona primaria più grande (pesi 2/3, 1/3).
        grid(
            "priority-grid",
            "Priority grid",
            2,
            2,
            vec![2.0 / 3.0, 1.0 / 3.0],
            vec![0.5, 0.5],
        ),
        // focus: zona unica a tutta area.
        grid("focus", "Focus", 1, 1, vec![], vec![]),
    ]
}

/// Registry dei layout: built-in + custom (dai file).
#[derive(Debug, Default)]
pub struct LayoutRegistry {
    builtins: Vec<LayoutDef>,
    customs: Vec<LayoutDef>,
}

impl LayoutRegistry {
    pub fn new() -> Self {
        Self { builtins: builtin_layouts(), customs: Vec::new() }
    }

    pub fn set_customs(&mut self, customs: Vec<LayoutDef>) {
        self.customs = customs;
    }

    /// Elenco ordinato: built-in (ordine riservato) seguiti dai custom.
    pub fn ordered(&self) -> Vec<&LayoutDef> {
        self.builtins.iter().chain(self.customs.iter()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&LayoutDef> {
        self.builtins
            .iter()
            .chain(self.customs.iter())
            .find(|l| l.id == id)
    }

    /// Aggiunge o sostituisce un layout custom (validazione a carico del
    /// chiamante). Ritorna errore se l'id è riservato.
    pub fn upsert_custom(&mut self, layout: LayoutDef) -> Result<(), String> {
        if LayoutDef::is_reserved_id(&layout.id) {
            return Err(format!(
                "id layout '{}' riservato ai built-in: il salvataggio crea un layout custom con altro id",
                layout.id
            ));
        }
        match self.customs.iter().position(|l| l.id == layout.id) {
            Some(idx) => self.customs[idx] = layout,
            None => self.customs.push(layout),
        }
        Ok(())
    }

    /// Rimuove un layout custom per id (`layout.delete`). Errore se l'id
    /// non corrisponde a nessun layout custom: i built-in non sono in
    /// `customs` (upsert_custom rifiuta gli id riservati) e quindi non
    /// sono eliminabili.
    pub fn remove_custom(&mut self, id: &str) -> Result<LayoutDef, String> {
        match self.customs.iter().position(|l| l.id == id) {
            Some(idx) => Ok(self.customs.remove(idx)),
            None => Err(format!(
                "layout '{}' non eliminabile: non è un layout custom (built-in riservati o inesistente)",
                id
            )),
        }
    }

    /// Indice del layout corrente per `current_id` (per next/prev con wrap).
    pub fn index_of(&self, current_id: Option<&str>) -> Option<usize> {
        let cur = current_id?;
        self.ordered().iter().position(|l| l.id == cur).map(|i| i)
    }

    /// Layout successivo (wrap) rispetto a `current_id`.
    pub fn next(&self, current_id: Option<&str>) -> Option<&LayoutDef> {
        let list = self.ordered();
        if list.is_empty() {
            return None;
        }
        let idx = match current_id.and_then(|c| self.index_of(Some(c))) {
            Some(i) => (i + 1) % list.len(),
            None => 0,
        };
        list.get(idx).copied()
    }

    /// Layout precedente (wrap).
    pub fn prev(&self, current_id: Option<&str>) -> Option<&LayoutDef> {
        let list = self.ordered();
        if list.is_empty() {
            return None;
        }
        let idx = match current_id.and_then(|c| self.index_of(Some(c))) {
            Some(i) => (i + list.len() - 1) % list.len(),
            None => list.len() - 1,
        };
        list.get(idx).copied()
    }

    /// Serializza i custom per la persistenza (custom-layouts.json).
    pub fn customs_json(&self) -> Value {
        // Formato FLAT dello schema (vedi LayoutDef::to_flat_json): il
        // loader all'avvio (validate_layout_value) accetta solo quello.
        json!({
            "version": 1,
            "layouts": self.customs.iter().map(|l| l.to_flat_json()).collect::<Vec<_>>(),
        })
    }
}

/// Valida un layout custom ricevuto (es. da editor.save): tipi, enum,
/// fraction ≤ 1, somma pesi grid = 1.0 ± 0.01.
pub fn validate_layout_value(v: &Value) -> Result<LayoutDef, String> {
    let id = v
        .get("id")
        .and_then(|x| x.as_str())
        .ok_or("layout senza id")?
        .to_string();
    if !regex_like_layout_id(&id) {
        return Err(format!("id layout '{}' non valido (pattern ^[a-z0-9][a-z0-9_-]{{0,63}}$)", id));
    }
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .ok_or("layout senza name")?
        .to_string();
    if name.is_empty() || name.chars().count() > 64 {
        return Err("name layout: atteso 1..64 caratteri".into());
    }
    let kind_str = v
        .get("type")
        .and_then(|x| x.as_str())
        .ok_or("layout senza type")?;
    let spacing = match v.get("spacing") {
        Some(sp) => Spacing {
            around: sp.get("around").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, 64),
            between: sp.get("between").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, 64),
        },
        None => Spacing::default(),
    };
    let monitor = v.get("monitor").and_then(|x| x.as_str()).map(|s| s.to_string());

    let kind = match kind_str {
        "grid" => {
            let rows = v
                .get("rows")
                .and_then(|x| x.as_u64())
                .ok_or("grid senza rows")? as usize;
            let columns = v
                .get("columns")
                .and_then(|x| x.as_u64())
                .ok_or("grid senza columns")? as usize;
            if !(1..=16).contains(&rows) || !(1..=16).contains(&columns) {
                return Err("grid: rows/columns devono essere 1..16".into());
            }
            let row_weights = parse_weights(v.get("rowWeights"), rows)?;
            let column_weights = parse_weights(v.get("columnWeights"), columns)?;
            crate::geom::validate_weights(&row_weights, rows)?;
            crate::geom::validate_weights(&column_weights, columns)?;
            LayoutKind::Grid { rows, columns, row_weights, column_weights }
        }
        "canvas" => {
            let zones_val = v
                .get("zones")
                .and_then(|x| x.as_array())
                .ok_or("canvas senza zones")?;
            if zones_val.is_empty() || zones_val.len() > 64 {
                return Err("canvas: zones deve avere 1..64 elementi".into());
            }
            let mut zones = Vec::new();
            for zv in zones_val {
                let zid = zv.get("id").and_then(|x| x.as_str()).ok_or("zona canvas senza id")?;
                let unit = zv.get("unit").and_then(|x| x.as_str()).unwrap_or("fraction");
                if unit != "fraction" && unit != "px" {
                    return Err(format!("zona '{}': unit '{}' non valida", zid, unit));
                }
                let num = |key: &str| -> Result<f64, String> {
                    zv.get(key)
                        .and_then(|x| x.as_f64())
                        .ok_or_else(|| format!("zona '{}': campo {} mancante o non numerico", zid, key))
                };
                zones.push(ZoneSpec {
                    id: zid.to_string(),
                    name: zv.get("name").and_then(|x| x.as_str()).map(|s| s.to_string()),
                    unit: unit.to_string(),
                    x: num("x")?,
                    y: num("y")?,
                    w: num("w")?,
                    h: num("h")?,
                });
            }
            crate::geom::validate_canvas_zones(&zones)?;
            LayoutKind::Canvas { zones }
        }
        other => return Err(format!("type layout sconosciuto: '{}' (atteso grid|canvas)", other)),
    };

    Ok(LayoutDef { id, name, kind, spacing, monitor, source: LayoutSource::Custom })
}

fn parse_weights(v: Option<&Value>, expected_len: usize) -> Result<Vec<f64>, String> {
    match v {
        None => Ok(vec![]),
        Some(arr) => {
            let vals = arr.as_array().ok_or("pesi: atteso array")?;
            if vals.len() > 16 {
                return Err("pesi: massimo 16 valori".into());
            }
            let mut out = Vec::new();
            for (i, item) in vals.iter().enumerate() {
                let f = item.as_f64().ok_or_else(|| format!("pesi[{}]: non numerico", i))?;
                out.push(f);
            }
            if !out.is_empty() && out.len() != expected_len {
                return Err(format!(
                    "pesi: attesi {} valori (righe/colonne), ricevuti {}",
                    expected_len,
                    out.len()
                ));
            }
            Ok(out)
        }
    }
}

/// Pattern id layout: ^[a-z0-9][a-z0-9_-]{0,63}$ (validazione manuale,
/// senza dipendenze regex).
fn regex_like_layout_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    let len = id.chars().count();
    if len > 64 {
        return false;
    }
    id.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Carica i layout custom da un documento JSON (custom-layouts.json).
/// Ritorna errore se il documento è invalido (il chiamante decide il default).
pub fn parse_custom_layouts_doc(doc: &Value) -> Result<Vec<LayoutDef>, String> {
    let layouts = doc
        .get("layouts")
        .and_then(|x| x.as_array())
        .ok_or("custom-layouts.json: campo 'layouts' mancante")?;
    let mut out = Vec::new();
    for lv in layouts {
        out.push(validate_layout_value(&normalize_layout_value(lv))?);
    }
    Ok(out)
}

/// Normalizza un layout custom nel formato flat atteso da
/// `validate_layout_value`. Accetta anche la forma serde taggata
/// (`"type": {"grid": {...}}` / `"type": {"canvas": {...}}`), che versioni
/// precedenti del daemon scrivevano in custom-layouts.json: viene
/// convertita in flat (type stringa + campi del body al top level, con
/// row_weights/column_weights → rowWeights/columnWeights).
fn normalize_layout_value(v: &Value) -> Value {
    let tagged = match v.get("type").and_then(|t| t.as_object()) {
        Some(obj) => obj,
        None => return v.clone(),
    };
    let Some((kind_name, body)) = tagged.iter().next() else {
        return v.clone();
    };
    let mut out = v.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.remove("type");
    }
    if let Some(body_obj) = body.as_object() {
        for (k, val) in body_obj {
            let key = match (kind_name.as_str(), k.as_str()) {
                ("grid", "row_weights") => "rowWeights",
                ("grid", "column_weights") => "columnWeights",
                _ => k.as_str(),
            };
            out[key] = val.clone();
        }
    }
    out["type"] = json!(kind_name);
    out
}

/// Mappa app_id → ultima zona/layout (history) e regole autoApply.
/// Entry usate sia da `rules` sia da `history` (vedi schema
/// app-zone-history.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    #[serde(rename = "appId")]
    pub app_id: String,
    #[serde(rename = "layoutId", default, skip_serializing_if = "Option::is_none")]
    pub layout_id: Option<String>,
    #[serde(rename = "zoneId", default, skip_serializing_if = "Option::is_none")]
    pub zone_id: Option<String>,
    #[serde(rename = "autoApply", default)]
    pub auto_apply: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(rename = "lastApplied")]
    pub last_applied: String,
    #[serde(rename = "applyCount", default)]
    pub apply_count: u64,
}

/// Binding (output, workspace) → layoutId (applied-layouts.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(rename = "layoutId")]
    pub layout_id: String,
    #[serde(rename = "updatedAt", default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Risoluzione del layout attivo per una finestra (ordinamento di
/// specificità dello schema applied-layouts.json):
/// 1. output+workspace, 2. output+workspace=null, 3. output=null+workspace,
/// 4. defaultLayoutId.
pub fn resolve_binding(
    bindings: &[Binding],
    default_layout_id: Option<&str>,
    output: Option<&str>,
    workspace: Option<&str>,
) -> Option<String> {
    let find = |ob: Option<&str>, wb: Option<&str>| {
        bindings.iter().find_map(|b| {
            let out_ok = match (b.output.as_deref(), ob) {
                (None, _) => true,
                (Some(bo), Some(o)) => bo == o,
                (Some(_), None) => false,
            };
            let ws_ok = match (b.workspace.as_deref(), wb) {
                (None, _) => true,
                (Some(bw), Some(w)) => bw == w,
                (Some(_), None) => false,
            };
            if out_ok && ws_ok {
                Some(b.layout_id.clone())
            } else {
                None
            }
        })
    };
    // 1. output+workspace (entrambi specificati e presenti nel binding)
    if let (Some(o), Some(w)) = (output, workspace) {
        if let Some(id) = bindings.iter().find_map(|b| {
            if b.output.as_deref() == Some(o) && b.workspace.as_deref() == Some(w) {
                Some(b.layout_id.clone())
            } else {
                None
            }
        }) {
            return Some(id);
        }
    }
    // 2. output+workspace=null
    if let Some(o) = output {
        if let Some(id) = find(Some(o), None) {
            // esclude il caso già coperto dal binding esatto
            return Some(id);
        }
    }
    // 3. output=null+workspace
    if let Some(w) = workspace {
        if let Some(id) = find(None, Some(w)) {
            return Some(id);
        }
    }
    // 4. default
    default_layout_id.map(|s| s.to_string())
}

/// Helper per test: mappa entry per app_id.
pub fn entries_map(entries: &[AppEntry]) -> HashMap<String, AppEntry> {
    entries.iter().map(|e| (e.app_id.clone(), e.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_ids_sono_riservati() {
        for id in [
            "rows-1", "rows-2", "rows-3", "columns-1", "columns-2", "columns-3",
            "grid-2x2", "grid-3x3", "priority-grid", "focus",
        ] {
            assert!(LayoutDef::is_reserved_id(id), "{} dovrebbe essere riservato", id);
        }
        assert!(!LayoutDef::is_reserved_id("grid-2x2-custom"));
        assert!(!LayoutDef::is_reserved_id("mio-layout"));
    }

    #[test]
    fn registry_next_prev_wrap() {
        let mut reg = LayoutRegistry::new();
        reg.upsert_custom(
            validate_layout_value(&serde_json::json!({
                "id": "custom-a", "name": "A", "type": "grid", "rows": 2, "columns": 2
            }))
            .unwrap(),
        )
        .unwrap();
        let ids: Vec<&str> = reg.ordered().iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids.len(), 11);
        assert_eq!(ids[0], "rows-1");
        assert_eq!(ids[10], "custom-a");

        let n = reg.next(Some("focus")).unwrap();
        assert_eq!(n.id, "custom-a"); // wrap da focus (ultimo built-in) al primo custom
        let n2 = reg.next(Some("custom-a")).unwrap();
        assert_eq!(n2.id, "rows-1"); // wrap completo
        let p = reg.prev(Some("rows-1")).unwrap();
        assert_eq!(p.id, "custom-a");
        let p2 = reg.prev(Some("custom-a")).unwrap();
        assert_eq!(p2.id, "focus");
        // Senza corrente: next → primo, prev → ultimo.
        assert_eq!(reg.next(None).unwrap().id, "rows-1");
        assert_eq!(reg.prev(None).unwrap().id, "custom-a");
    }

    #[test]
    fn registry_rifiuta_id_riservato() {
        let mut reg = LayoutRegistry::new();
        let layout = validate_layout_value(&serde_json::json!({
            "id": "grid-2x2", "name": "x", "type": "grid", "rows": 2, "columns": 2
        }))
        .unwrap();
        assert!(reg.upsert_custom(layout).is_err());
    }

    #[test]
    fn validate_layout_grid_ok() {
        let v = json!({
            "id": "grid-2x2-custom", "name": "Griglia 2x2", "type": "grid",
            "rows": 2, "columns": 2, "rowWeights": [0.6, 0.4], "columnWeights": [0.5, 0.5],
            "spacing": { "around": 8, "between": 8 }
        });
        let l = validate_layout_value(&v).unwrap();
        assert_eq!(l.id, "grid-2x2-custom");
        assert_eq!(l.zone_count(), 4);
        assert_eq!(l.spacing.around, 8);
    }

    #[test]
    fn validate_layout_grid_pesi_errati() {
        let v = json!({
            "id": "x-grid", "name": "x", "type": "grid", "rows": 2, "columns": 2,
            "rowWeights": [0.5, 0.4]
        });
        assert!(validate_layout_value(&v).is_err());
    }

    #[test]
    fn validate_layout_canvas_ok() {
        let v = json!({
            "id": "canvas-lr", "name": "Due colonne", "type": "canvas",
            "zones": [
                { "id": "left", "unit": "fraction", "x": 0, "y": 0, "w": 0.5, "h": 1 },
                { "id": "right", "unit": "fraction", "x": 0.5, "y": 0, "w": 0.5, "h": 1 }
            ]
        });
        let l = validate_layout_value(&v).unwrap();
        assert_eq!(l.zone_count(), 2);
    }

    #[test]
    fn validate_layout_canvas_fraction_errata() {
        let v = json!({
            "id": "canvas-bad", "name": "x", "type": "canvas",
            "zones": [ { "id": "z", "unit": "fraction", "x": 0, "y": 0, "w": 1.5, "h": 1 } ]
        });
        assert!(validate_layout_value(&v).is_err());
    }

    #[test]
    fn validate_layout_type_errato() {
        let v = json!({ "id": "x", "name": "x", "type": "circular" });
        assert!(validate_layout_value(&v).is_err());
        let v2 = json!({ "id": "X-Maiuscolo", "name": "x", "type": "grid", "rows": 1, "columns": 1 });
        assert!(validate_layout_value(&v2).is_err()); // id pattern
    }

    #[test]
    fn resolve_binding_specificita() {
        let bindings = vec![
            Binding { output: Some("DP-1".into()), workspace: Some("rec".into()), layout_id: "grid-2x2-custom".into(), updated_at: None },
            Binding { output: Some("DP-1".into()), workspace: None, layout_id: "columns-2".into(), updated_at: None },
            Binding { output: None, workspace: Some("rec".into()), layout_id: "focus".into(), updated_at: None },
        ];
        // Binding più specifico vince.
        assert_eq!(
            resolve_binding(&bindings, Some("grid-3x3".into()), Some("DP-1"), Some("rec")),
            Some("grid-2x2-custom".into())
        );
        // output+workspace=null.
        assert_eq!(
            resolve_binding(&bindings, Some("grid-3x3".into()), Some("DP-1"), Some("altro")),
            Some("columns-2".into())
        );
        // output=null+workspace.
        assert_eq!(
            resolve_binding(&bindings, Some("grid-3x3".into()), Some("HDMI-A-1"), Some("rec")),
            Some("focus".into())
        );
        // default.
        assert_eq!(
            resolve_binding(&bindings, Some("grid-3x3".into()), Some("HDMI-A-1"), Some("x")),
            Some("grid-3x3".into())
        );
        assert_eq!(resolve_binding(&bindings, None, None, None), None);
    }

    #[test]
    fn customs_json_roundtrip_flat() {
        let mut reg = LayoutRegistry::new();
        reg.upsert_custom(
            validate_layout_value(&serde_json::json!({
                "id": "custom-a", "name": "A", "type": "grid", "rows": 2, "columns": 2,
                "rowWeights": [0.6, 0.4], "spacing": { "around": 8, "between": 4 }
            }))
            .unwrap(),
        )
        .unwrap();
        reg.upsert_custom(
            validate_layout_value(&serde_json::json!({
                "id": "custom-c", "name": "C", "type": "canvas",
                "zones": [
                    { "id": "left", "unit": "fraction", "x": 0, "y": 0, "w": 0.5, "h": 1 },
                    { "id": "right", "unit": "fraction", "x": 0.5, "y": 0, "w": 0.5, "h": 1 }
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let doc = reg.customs_json();
        // Il file deve essere nel formato flat dello schema.
        let layouts = doc.get("layouts").and_then(|x| x.as_array()).unwrap();
        assert_eq!(layouts[0].get("type").and_then(|t| t.as_str()), Some("grid"));
        assert_eq!(
            layouts[0].get("rowWeights").and_then(|w| w.as_array()).map(|a| a.len()),
            Some(2)
        );
        assert_eq!(layouts[1].get("type").and_then(|t| t.as_str()), Some("canvas"));
        // Round-trip: il documento scritto deve essere rileggibile dal loader.
        let back = parse_custom_layouts_doc(&doc).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].id, "custom-a");
        assert_eq!(back[0].spacing.around, 8);
        assert_eq!(back[1].id, "custom-c");
        assert_eq!(back[1].zone_count(), 2);
    }

    #[test]
    fn normalize_accetta_forma_taggata() {
        // Forma serde taggata (scritta da versioni precedenti del daemon):
        // deve essere convertita in flat e validata.
        let tagged = serde_json::json!({
            "id": "legacy-canvas", "name": "Legacy",
            "type": { "canvas": { "zones": [
                { "id": "z", "unit": "fraction", "x": 0, "y": 0, "w": 1, "h": 1 }
            ] } },
            "spacing": { "around": 0, "between": 0 }
        });
        let def = validate_layout_value(&normalize_layout_value(&tagged)).unwrap();
        assert_eq!(def.id, "legacy-canvas");
        assert_eq!(def.zone_count(), 1);
        let tagged_grid = serde_json::json!({
            "id": "legacy-grid", "name": "Legacy grid",
            "type": { "grid": { "rows": 2, "columns": 2, "row_weights": [0.5, 0.5], "column_weights": [] } }
        });
        let def2 = validate_layout_value(&normalize_layout_value(&tagged_grid)).unwrap();
        assert_eq!(def2.zone_count(), 4);
        // Forma flat: invariata.
        let flat = serde_json::json!({
            "id": "flat-ok", "name": "F", "type": "grid", "rows": 1, "columns": 1
        });
        let def3 = validate_layout_value(&normalize_layout_value(&flat)).unwrap();
        assert_eq!(def3.id, "flat-ok");
    }

    #[test]
    fn remove_custom_ok_e_errore() {
        let mut reg = LayoutRegistry::new();
        reg.upsert_custom(
            validate_layout_value(&serde_json::json!({
                "id": "custom-a", "name": "A", "type": "grid", "rows": 2, "columns": 2
            }))
            .unwrap(),
        )
        .unwrap();
        let removed = reg.remove_custom("custom-a").unwrap();
        assert_eq!(removed.id, "custom-a");
        assert!(reg.get("custom-a").is_none());
        // Built-in: non in customs → errore.
        assert!(reg.remove_custom("grid-2x2").is_err());
        // Già rimosso → errore.
        assert!(reg.remove_custom("custom-a").is_err());
        // Dopo la rimozione il file persistito non lo contiene più.
        let doc = reg.customs_json();
        assert!(parse_custom_layouts_doc(&doc).unwrap().is_empty());
    }
}
