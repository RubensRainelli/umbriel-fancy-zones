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

//! Motore geometrico delle zone — funzioni pure, nessun IO.
//!
//! Riferimenti: docs/architecture.md §6 (calcolo geometria),
//! docs/ipc-capabilities.md §4.3 (gap sizing → workaround).
//!
//! Convenzioni:
//! - `UsableArea` = `usable_area` dell'output di destinazione (px logici).
//! - I rettangoli di zona sono espressi in coordinate **absolute** dello
//!   schermo logico (usable area inclusa nell'origine).
//! - La conversione in azioni Umbriel produce:
//!   - `window-set-primary-extent  clamp(zw/uw, 0.1, 1.0)`
//!   - `window-set-secondary-extent clamp(zh/uh, 0.1, 1.0)`
//!   - `window-move-to top_left (zx-ux) (zy-uy)`

use serde::{Deserialize, Serialize};

/// Rettangolo in px logici (coordinate absolute dello schermo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// Area utile di un output (campo `usable_area` di Umbriel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsableArea {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// Spacing in px logici, incorporato nei rettangoli di zona.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spacing {
    /// Margine tra il bordo esterno delle zone e la usable area.
    #[serde(default)]
    pub around: i64,
    /// Spazio tra zone adiacenti.
    #[serde(default)]
    pub between: i64,
}

impl Default for Spacing {
    fn default() -> Self {
        Self { around: 0, between: 0 }
    }
}

/// Zona di un layout canvas (coordinate frazionarie o px).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// "fraction" (default) oppure "px".
    #[serde(default = "default_unit")]
    pub unit: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn default_unit() -> String {
    "fraction".to_string()
}

/// Zona risolta con id e geometria calcolata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedZone {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub rect: Rect,
}

/// Clamp della frazione di extent di Umbriel: 0.1..=1.0.
pub fn clamp_fraction(f: f64) -> f64 {
    if f.is_nan() {
        0.1
    } else {
        f.clamp(0.1, 1.0)
    }
}

/// Conversione px → frazione della usable area: `px / area_px`.
///
/// Usata dall'editor (plugin) per impostare la dimensione di una zona in px:
/// il valore in px viene diviso per la dimensione della usable area
/// sull'asse corrispondente (es. 1920 px su area 3440 → 0.55814).
/// Funzione pura: non clampa (vedi [`clamp_fraction`] per il clamp delle
/// extent Umbriel); il chiamante decide se limitare il risultato.
pub fn px_to_fraction(px: f64, area_px: i64) -> f64 {
    if area_px > 0 {
        px / area_px as f64
    } else {
        0.0
    }
}

/// Conversione frazione → px della usable area: `fraction * area_px`.
///
/// Inverso di [`px_to_fraction`]: usato per il display in tempo reale delle
/// dimensioni in px di una zona (frazione × usable area).
pub fn fraction_to_px(fraction: f64, area_px: i64) -> f64 {
    fraction * area_px as f64
}

/// Somma dei pesi (0 se vuoto).
fn weight_sum(weights: &[f64]) -> f64 {
    weights.iter().sum()
}

/// Converte una lista di pesi in frazioni relative (uniformi se vuota).
fn normalize_weights(weights: &[f64], count: usize) -> Vec<f64> {
    if weights.len() != count {
        // Pesi assenti o di lunghezza errata: split uniforme.
        return vec![1.0 / count as f64; count];
    }
    let sum = weight_sum(weights);
    if sum <= 0.0 || !sum.is_finite() {
        return vec![1.0 / count as f64; count];
    }
    weights.iter().map(|w| w / sum).collect()
}

/// Rettangoli di un grid R×C con pesi opzionali e spacing.
///
/// `cellW = (uw − 2·around − (C−1)·between) / C` (con pesi: proporzione
/// dei pesi sulla somma), analogamente per le righe.
///
/// Le posizioni sono calcolate sui bordi cumulativi arrotondati, così le
/// zone restano **contigue** (x_{j+1} = x_j + w_j quando between=0) e la
/// somma delle larghezze riempie esattamente l'area disponibile.
pub fn grid_rects(
    rows: usize,
    cols: usize,
    row_weights: &[f64],
    col_weights: &[f64],
    spacing: &Spacing,
    area: UsableArea,
) -> Vec<Rect> {
    assert!(rows >= 1 && cols >= 1, "grid richiede rows/cols >= 1");
    let rw = normalize_weights(row_weights, rows);
    let cw = normalize_weights(col_weights, cols);

    let around = spacing.around.max(0) as i64;
    let between = spacing.between.max(0) as i64;

    // Spazio disponibile dopo around/between.
    let between_total_w = between * (cols as i64 - 1).max(0);
    let between_total_h = between * (rows as i64 - 1).max(0);
    let avail_w = area.w - 2 * around - between_total_w;
    let avail_h = area.h - 2 * around - between_total_h;
    // Se lo spacing consuma tutta l'area, ripiega su area piena (no spacing).
    let (around, between, avail_w, avail_h) = if avail_w <= 0 || avail_h <= 0 {
        (0, 0, area.w, area.h)
    } else {
        (around, between, avail_w, avail_h)
    };

    // Larghezze/altezze delle colonne/righe in px f64.
    let col_ws: Vec<f64> = cw.iter().map(|f| f * avail_w as f64).collect();
    let row_hs: Vec<f64> = rw.iter().map(|f| f * avail_h as f64).collect();

    // Posizioni intere dei bordi: bordo j = origine + around + somma
    // larghezze precedenti + j*between (arrotondato).
    let col_pos: Vec<i64> = (0..cols)
        .map(|j| {
            let cum: f64 = col_ws[..j].iter().sum();
            (area.x as f64 + around as f64 + cum + between as f64 * j as f64).round() as i64
        })
        .collect();
    let row_pos: Vec<i64> = (0..rows)
        .map(|i| {
            let cum: f64 = row_hs[..i].iter().sum();
            (area.y as f64 + around as f64 + cum + between as f64 * i as f64).round() as i64
        })
        .collect();

    // Bordo destro/inferiore della usable area (per l'ultima colonna/riga).
    let right_edge = area.x + area.w - around;
    let bottom_edge = area.y + area.h - around;

    let mut rects = Vec::with_capacity(rows * cols);
    for i in 0..rows {
        for j in 0..cols {
            let x = col_pos[j];
            let w = if j + 1 < cols {
                col_pos[j + 1] - x - between
            } else {
                right_edge - x
            };
            let y = row_pos[i];
            let h = if i + 1 < rows {
                row_pos[i + 1] - y - between
            } else {
                bottom_edge - y
            };
            rects.push(Rect { x, y, w: w.max(1), h: h.max(1) });
        }
    }
    rects
}

/// Rettangolo di una zona canvas (fraction oppure px).
///
/// - `unit = "fraction"`: x/y/w/h sono frazioni 0..1 della usable area.
/// - `unit = "px"`: px logici relativi all'origine della usable area
///   dell'output di riferimento (vedi note in docs: scelta documentata).
pub fn canvas_rect(zone: &ZoneSpec, area: UsableArea) -> Rect {
    if zone.unit == "px" {
        Rect {
            x: (area.x + zone.x.round() as i64),
            y: (area.y + zone.y.round() as i64),
            w: zone.w.round() as i64,
            h: zone.h.round() as i64,
        }
    } else {
        Rect {
            x: (area.x as f64 + zone.x * area.w as f64).round() as i64,
            y: (area.y as f64 + zone.y * area.h as f64).round() as i64,
            w: (zone.w * area.w as f64).round() as i64,
            h: (zone.h * area.h as f64).round() as i64,
        }
    }
}

/// Bounding box minimo di un insieme di rettangoli (unione, senza spacing
/// interno). Ritorna None se l'elenco è vuoto.
pub fn bbox_union(rects: &[Rect]) -> Option<Rect> {
    let first = rects.first()?;
    let mut min_x = first.x;
    let mut min_y = first.y;
    let mut max_x = first.x + first.w;
    let mut max_y = first.y + first.h;
    for r in rects.iter().skip(1) {
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
        max_x = max_x.max(r.x + r.w);
        max_y = max_y.max(r.y + r.h);
    }
    Some(Rect {
        x: min_x,
        y: min_y,
        w: max_x - min_x,
        h: max_y - min_y,
    })
}

/// Conversione zona → azioni Umbriel:
/// `(primary_fraction, secondary_fraction, dx, dy)` dove
/// `dx = zx - ux`, `dy = zy - uy` (anchor `top_left`).
pub fn zone_to_actions(rect: &Rect, area: UsableArea) -> (f64, f64, i64, i64) {
    let primary = clamp_fraction(rect.w as f64 / area.w as f64);
    let secondary = clamp_fraction(rect.h as f64 / area.h as f64);
    (primary, secondary, rect.x - area.x, rect.y - area.y)
}

/// Risolve una zona per id oppure per indice 1-based.
/// Ritorna l'indice 0-based nella lista.
pub fn resolve_zone(zones: &[ResolvedZone], spec: &str) -> Option<usize> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    // Tentativo per id.
    if let Some(idx) = zones.iter().position(|z| z.id == spec) {
        return Some(idx);
    }
    // Tentativo per indice 1-based.
    if let Ok(n) = spec.parse::<i64>() {
        if n >= 1 && (n as usize) <= zones.len() {
            return Some(n as usize - 1);
        }
    }
    None
}

/// Valida la somma dei pesi di un grid: deve valere 1.0 ± 0.01.
pub fn validate_weights(weights: &[f64], expected_len: usize) -> Result<(), String> {
    if weights.is_empty() {
        return Ok(()); // pesi assenti = uniforme
    }
    if weights.len() != expected_len {
        return Err(format!(
            "pesi grid: attesi {} valori, ricevuti {}",
            expected_len,
            weights.len()
        ));
    }
    for w in weights {
        if !w.is_finite() || *w <= 0.0 || *w > 1.0 {
            return Err(format!("peso non valido: {} (atteso 0 < w <= 1)", w));
        }
    }
    let sum: f64 = weights.iter().sum();
    if (sum - 1.0).abs() > 0.01 {
        return Err(format!(
            "somma pesi grid = {:.4}, attesa 1.0 (± 0.01)",
            sum
        ));
    }
    Ok(())
}

/// Valida le zone canvas: con unit="fraction" ogni valore deve essere ≤ 1.
pub fn validate_canvas_zones(zones: &[ZoneSpec]) -> Result<(), String> {
    if zones.is_empty() {
        return Err("layout canvas senza zone".to_string());
    }
    let mut ids: Vec<&str> = Vec::new();
    for z in zones {
        if z.id.is_empty() {
            return Err("zona canvas con id vuoto".to_string());
        }
        if ids.contains(&z.id.as_str()) {
            return Err(format!("id zona duplicato nel canvas: '{}'", z.id));
        }
        ids.push(z.id.as_str());
        if z.unit == "fraction" {
            for (name, v) in [
                ("x", z.x),
                ("y", z.y),
                ("w", z.w),
                ("h", z.h),
            ] {
                if !v.is_finite() || v < 0.0 || v > 1.0 {
                    return Err(format!(
                        "zona canvas '{}': {} = {} non valido (fraction attesa 0..1)",
                        z.id, name, v
                    ));
                }
            }
            if z.w <= 0.0 || z.h <= 0.0 {
                return Err(format!(
                    "zona canvas '{}': w/h devono essere > 0",
                    z.id
                ));
            }
            // La zona non deve eccedere il canvas (x+w, y+h ≤ 1).
            if z.x + z.w > 1.0 + 1e-9 || z.y + z.h > 1.0 + 1e-9 {
                return Err(format!(
                    "zona canvas '{}': x+w = {:.4} o y+h = {:.4} eccedono il canvas (atteso ≤ 1)",
                    z.id,
                    z.x + z.w,
                    z.y + z.h
                ));
            }
        } else if z.unit == "px" {
            if z.w <= 0.0 || z.h <= 0.0 {
                return Err(format!("zona canvas '{}': w/h devono essere > 0", z.id));
            }
        } else {
            return Err(format!(
                "zona canvas '{}': unit sconosciuta '{}' (attesa fraction|px)",
                z.id, z.unit
            ));
        }
    }
    Ok(())
}

/// Valida una chord nel pattern aggiornato di Umbriel 1.1.0:
/// `^[A-Za-z0-9_]+(\+[A-Za-z0-9_]+)+$` (underscore ammessi, es. Mod+Page_Up).
pub fn validate_chord(chord: &str) -> Result<(), String> {
    let parts: Vec<&str> = chord.split('+').collect();
    if parts.len() < 2 {
        return Err(format!(
            "chord '{}' non valida: serve almeno un modificatore e un tasto (es. Mod+Shift+1)",
            chord
        ));
    }
    let valid_token = |t: &str| -> bool {
        !t.is_empty()
            && t
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    for p in &parts {
        if !valid_token(p) {
            return Err(format!(
                "chord '{}' non valida: token '{}' contiene caratteri non ammessi",
                chord, p
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Test unitari (offline, senza toccare il compositor)
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    /// Usable area dell'ambiente di riferimento: 3440x1360+0+34.
    fn ref_area() -> UsableArea {
        UsableArea { x: 0, y: 34, w: 3440, h: 1360 }
    }

    fn rect(x: i64, y: i64, w: i64, h: i64) -> Rect {
        Rect { x, y, w, h }
    }

    // --- Grid uniforme -----------------------------------------------------

    #[test]
    fn grid_2x2_uniforme_su_area_riferimento() {
        let rects = grid_rects(2, 2, &[], &[], &Spacing::default(), ref_area());
        assert_eq!(rects.len(), 4);
        // Colonne: 3440/2 = 1720; righe: 1360/2 = 680.
        assert_eq!(rects[0], rect(0, 34, 1720, 680));
        assert_eq!(rects[1], rect(1720, 34, 1720, 680));
        assert_eq!(rects[2], rect(0, 714, 1720, 680));
        assert_eq!(rects[3], rect(1720, 714, 1720, 680));
    }

    #[test]
    fn grid_3x3_uniforme() {
        let rects = grid_rects(3, 3, &[], &[], &Spacing::default(), ref_area());
        assert_eq!(rects.len(), 9);
        // 3440/3 = 1146.67 → arrotondati; 1360/3 = 453.33.
        assert_eq!(rects[0], rect(0, 34, 1147, 453));
        assert_eq!(rects[4], rect(1147, 487, 1146, 454)); // centro
        assert_eq!(rects[8].x + rects[8].w, 3440);
        assert_eq!(rects[8].y + rects[8].h, 34 + 1360);
    }

    #[test]
    fn grid_rows_2_e_columns_2() {
        let rows = grid_rects(2, 1, &[], &[], &Spacing::default(), ref_area());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], rect(0, 34, 3440, 680));
        assert_eq!(rows[1], rect(0, 714, 3440, 680));

        let cols = grid_rects(1, 2, &[], &[], &Spacing::default(), ref_area());
        assert_eq!(cols.len(), 2);
        assert_eq!(cols[0], rect(0, 34, 1720, 1360));
        assert_eq!(cols[1], rect(1720, 34, 1720, 1360));
    }

    // --- Grid con pesi ------------------------------------------------------

    #[test]
    fn grid_con_pesi_riga() {
        // 2 righe con pesi 0.6/0.4 su h=1360: 816 e 544.
        let rects = grid_rects(2, 1, &[0.6, 0.4], &[], &Spacing::default(), ref_area());
        assert_eq!(rects[0], rect(0, 34, 3440, 816));
        assert_eq!(rects[1], rect(0, 850, 3440, 544));
        assert_eq!(rects[1].y + rects[1].h, 34 + 1360);
    }

    #[test]
    fn grid_con_pesi_colonna() {
        // 2 colonne con pesi 0.7/0.3 su w=3440: 2408 e 1032.
        let rects = grid_rects(1, 2, &[], &[0.7, 0.3], &Spacing::default(), ref_area());
        assert_eq!(rects[0], rect(0, 34, 2408, 1360));
        assert_eq!(rects[1], rect(2408, 34, 1032, 1360));
        assert_eq!(rects[1].x + rects[1].w, 3440);
    }

    #[test]
    fn grid_pesi_normalizzati_se_non_sumano_1() {
        // Pesi 2/1 → normalizzati a 2/3 e 1/3.
        let rects = grid_rects(1, 2, &[], &[2.0, 1.0], &Spacing::default(), ref_area());
        assert_eq!(rects[0].w, 2293); // 3440 * 2/3 = 2293.33
        assert_eq!(rects[0].x + rects[0].w + rects[1].w, 3440);
    }

    // --- Spacing ------------------------------------------------------------

    #[test]
    fn grid_spacing_around_e_between() {
        // around=8, between=8 su 3440x1360:
        // avail_w = 3440 - 16 - 8 = 3416 → colonne 1708.
        // avail_h = 1360 - 16 - 8 = 1336 → righe 668.
        let sp = Spacing { around: 8, between: 8 };
        let rects = grid_rects(2, 2, &[], &[], &sp, ref_area());
        assert_eq!(rects[0], rect(8, 42, 1708, 668));
        assert_eq!(rects[1], rect(1724, 42, 1708, 668));
        assert_eq!(rects[2], rect(8, 718, 1708, 668));
        assert_eq!(rects[3], rect(1724, 718, 1708, 668));
        // Verifica: bordo tra due zone adiacenti = 8 px.
        assert_eq!(rects[1].x - (rects[0].x + rects[0].w), 8);
        assert_eq!(rects[2].y - (rects[0].y + rects[0].h), 8);
    }

    #[test]
    fn grid_spacing_degenere_fallback_area_piena() {
        // Spacing enorme: l'area disponibile sarebbe ≤ 0 → fallback senza spacing.
        let sp = Spacing { around: 1000, between: 1000 };
        let rects = grid_rects(2, 2, &[], &[], &sp, ref_area());
        assert_eq!(rects[0], rect(0, 34, 1720, 680));
    }

    // --- Canvas ---------------------------------------------------------------

    #[test]
    fn canvas_fraction() {
        let area = ref_area();
        let z = ZoneSpec {
            id: "left".into(),
            name: None,
            unit: "fraction".into(),
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        assert_eq!(canvas_rect(&z, area), rect(0, 34, 1720, 1360));
        let z2 = ZoneSpec { id: "right".into(), name: None, unit: "fraction".into(), x: 0.5, y: 0.0, w: 0.5, h: 1.0 };
        assert_eq!(canvas_rect(&z2, area), rect(1720, 34, 1720, 1360));
    }

    #[test]
    fn canvas_fraction_quarti() {
        let area = ref_area();
        let z = ZoneSpec { id: "q".into(), name: None, unit: "fraction".into(), x: 0.25, y: 0.5, w: 0.25, h: 0.5 };
        // x = 0.25*3440 = 860; y = 34 + 0.5*1360 = 714; w = 860; h = 680.
        assert_eq!(canvas_rect(&z, area), rect(860, 714, 860, 680));
    }

    #[test]
    fn canvas_px() {
        let area = ref_area();
        let z = ZoneSpec {
            id: "px".into(),
            name: None,
            unit: "px".into(),
            x: 100.0,
            y: 50.0,
            w: 640.0,
            h: 480.0,
        };
        // px relativi all'origine della usable area: (0+100, 34+50).
        assert_eq!(canvas_rect(&z, area), rect(100, 84, 640, 480));
    }

    // --- Bounding box multi-zona ----------------------------------------------

    #[test]
    fn bbox_unione_senza_spacing_interno() {
        let rects = vec![rect(0, 0, 100, 100), rect(200, 50, 150, 80)];
        let bbox = bbox_union(&rects).unwrap();
        assert_eq!(bbox, rect(0, 0, 350, 130));
    }

    #[test]
    fn bbox_zone_adiacenti_grid() {
        // Le zone 1 e 2 di un grid 2x2 (in alto): bbox = metà superiore.
        let rects = grid_rects(2, 2, &[], &[], &Spacing::default(), ref_area());
        let bbox = bbox_union(&[rects[0], rects[1]]).unwrap();
        assert_eq!(bbox, rect(0, 34, 3440, 680));
    }

    #[test]
    fn bbox_vuota_none() {
        assert!(bbox_union(&[]).is_none());
    }

    // --- Conversione in azioni Umbriel ----------------------------------------

    #[test]
    fn zone_to_actions_top_left() {
        let area = ref_area();
        // Zona 1 di grid-2x2: (0,34,1720,680) → offset (0,0), frazioni 0.5/0.5.
        let r = rect(0, 34, 1720, 680);
        let (p, s, dx, dy) = zone_to_actions(&r, area);
        assert!((p - 0.5).abs() < 1e-9);
        assert!((s - 0.5).abs() < 1e-9);
        assert_eq!((dx, dy), (0, 0));
    }

    #[test]
    fn zone_to_actions_offset_positivi() {
        let area = ref_area();
        let r = rect(1720, 714, 1720, 680);
        let (p, s, dx, dy) = zone_to_actions(&r, area);
        assert!((p - 0.5).abs() < 1e-9);
        assert!((s - 0.5).abs() < 1e-9);
        assert_eq!((dx, dy), (1720, 680));
    }

    #[test]
    fn clamp_extent_minimo() {
        let area = ref_area();
        // Zona molto stretta: 100/3440 = 0.029 → clamp a 0.1.
        let r = rect(0, 34, 100, 100);
        let (p, s, _, _) = zone_to_actions(&r, area);
        assert!((p - 0.1).abs() < 1e-9);
        assert!((s - 0.1).abs() < 1e-9);
    }

    #[test]
    fn clamp_extent_massimo() {
        let area = ref_area();
        // Zona più grande dell'area: clamp a 1.0.
        let r = rect(0, 34, 5000, 5000);
        let (p, s, _, _) = zone_to_actions(&r, area);
        assert!((p - 1.0).abs() < 1e-9);
        assert!((s - 1.0).abs() < 1e-9);
    }

    #[test]
    fn clamp_fraction_nan() {
        assert!((clamp_fraction(f64::NAN) - 0.1).abs() < 1e-9);
        assert!((clamp_fraction(0.5) - 0.5).abs() < 1e-9);
    }

    // --- Conversione px ↔ frazione (editor: input dimensioni in px/%) -------

    #[test]
    fn px_to_fraction_area_riferimento() {
        // Ambiente di riferimento: usable area 3440x1360.
        let area = ref_area();
        // 1920 px di larghezza → 1920/3440 = 0.55814.
        let f = px_to_fraction(1920.0, area.w);
        assert!((f - 0.55814).abs() < 1e-4, "atteso ~0.55814, ottenuto {}", f);
        // 1080 px di altezza → 1080/1360 = 0.79412.
        let fh = px_to_fraction(1080.0, area.h);
        assert!((fh - 0.79412).abs() < 1e-4, "atteso ~0.79412, ottenuto {}", fh);
        // Caso limite: area nulla → 0.0 (nessuna divisione per zero).
        assert_eq!(px_to_fraction(100.0, 0), 0.0);
        // px = area intera → frazione 1.0.
        assert!((px_to_fraction(3440.0, area.w) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn fraction_to_px_area_riferimento() {
        let area = ref_area();
        // 0.5 di larghezza → 1720 px.
        assert!((fraction_to_px(0.5, area.w) - 1720.0).abs() < 1e-9);
        // 0.79412 di altezza → ~1080 px.
        assert!((fraction_to_px(0.79412, area.h) - 1080.0).abs() < 0.1);
        // Area nulla → 0.0.
        assert_eq!(fraction_to_px(0.5, 0), 0.0);
    }

    #[test]
    fn px_fraction_roundtrip() {
        let area = ref_area();
        // Andata e ritorno: px → frazione → px (tolleranza 1e-9).
        for px in [100.0, 640.0, 1920.0, 3439.0] {
            let f = px_to_fraction(px, area.w);
            let back = fraction_to_px(f, area.w);
            assert!((back - px).abs() < 1e-9, "roundtrip fallito per {}", px);
        }
        for px in [50.0, 480.0, 1080.0, 1359.0] {
            let f = px_to_fraction(px, area.h);
            let back = fraction_to_px(f, area.h);
            assert!((back - px).abs() < 1e-9, "roundtrip altezza fallito per {}", px);
        }
    }

    // --- Risoluzione zona -------------------------------------------------------

    #[test]
    fn resolve_zone_per_id_e_indice() {
        let zones = vec![
            ResolvedZone { id: "left".into(), name: None, rect: rect(0, 0, 10, 10) },
            ResolvedZone { id: "right".into(), name: None, rect: rect(10, 0, 10, 10) },
            ResolvedZone { id: "3".into(), name: None, rect: rect(20, 0, 10, 10) },
        ];
        assert_eq!(resolve_zone(&zones, "left"), Some(0));
        assert_eq!(resolve_zone(&zones, "right"), Some(1));
        assert_eq!(resolve_zone(&zones, "1"), Some(0)); // indice 1-based
        assert_eq!(resolve_zone(&zones, "2"), Some(1));
        assert_eq!(resolve_zone(&zones, "3"), Some(2));
        assert_eq!(resolve_zone(&zones, "0"), None); // indice fuori range
        assert_eq!(resolve_zone(&zones, "9"), None);
        assert_eq!(resolve_zone(&zones, "nope"), None);
        assert_eq!(resolve_zone(&zones, ""), None);
    }

    // --- Validazioni -------------------------------------------------------------

    #[test]
    fn validate_weights_ok() {
        assert!(validate_weights(&[0.5, 0.5], 2).is_ok());
        assert!(validate_weights(&[0.6, 0.4], 2).is_ok());
        assert!(validate_weights(&[], 2).is_ok()); // assenti = uniforme
    }

    #[test]
    fn validate_weights_somma_errata() {
        assert!(validate_weights(&[0.5, 0.4], 2).is_err());
        assert!(validate_weights(&[0.7, 0.7], 2).is_err());
        assert!(validate_weights(&[0.5, 0.5, 0.5], 2).is_err()); // lunghezza errata
        assert!(validate_weights(&[0.0, 1.0], 2).is_err()); // peso nullo
    }

    #[test]
    fn validate_canvas_fraction_out_of_range() {
        let z = ZoneSpec { id: "a".into(), name: None, unit: "fraction".into(), x: 0.5, y: 0.0, w: 0.6, h: 1.0 };
        assert!(validate_canvas_zones(&[z]).is_err()); // w > 1
        let z2 = ZoneSpec { id: "a".into(), name: None, unit: "fraction".into(), x: 0.0, y: 0.0, w: 0.5, h: 0.5 };
        assert!(validate_canvas_zones(&[z2]).is_ok());
    }

    #[test]
    fn validate_canvas_id_duplicati() {
        let z = |id: &str| ZoneSpec { id: id.into(), name: None, unit: "fraction".into(), x: 0.0, y: 0.0, w: 0.5, h: 0.5 };
        assert!(validate_canvas_zones(&[z("a"), z("a")]).is_err());
        assert!(validate_canvas_zones(&[z("a"), z("b")]).is_ok());
        assert!(validate_canvas_zones(&[]).is_err());
    }

    #[test]
    fn validate_chord_pattern() {
        // Pattern aggiornato: ^[A-Za-z0-9_]+(\+[A-Za-z0-9_]+)+$
        assert!(validate_chord("Mod+Shift+1").is_ok());
        assert!(validate_chord("Mod+Page_Up").is_ok()); // underscore ammessi
        assert!(validate_chord("Mod+Page_Down").is_ok());
        assert!(validate_chord("Ctrl+Alt+Right").is_ok());
        assert!(validate_chord("Mod").is_err()); // senza '+'
        assert!(validate_chord("Mod+").is_err()); // token vuoto
        assert!(validate_chord("+Mod").is_err());
        assert!(validate_chord("Mod+Shift+PageUp").is_ok()); // pattern ok (Umbriel la rifiuta, ma il pattern la accetta)
        assert!(validate_chord("Mod+Space").is_ok()); // "Space" è alfanumerico: pattern ok
        assert!(validate_chord("Mod+ Shift").is_err()); // spazio letterale non ammesso
    }

    // --- Arrotondamenti su area di riferimento ------------------------------------

    #[test]
    fn arrotondamenti_3440x1360() {
        // grid-3x3: 3440/3 = 1146.666... → 1147, 1146, 1147 (somma = 3440).
        let rects = grid_rects(1, 3, &[], &[], &Spacing::default(), ref_area());
        let total_w: i64 = rects.iter().map(|r| r.w).sum();
        // Con arrotondamento indipendente la somma può differire di 1-2 px:
        // le zone restano contigue (x della successiva = x+w della precedente).
        assert_eq!(rects[0].x, 0);
        assert_eq!(rects[1].x, rects[0].x + rects[0].w);
        assert_eq!(rects[2].x, rects[1].x + rects[1].w);
        assert!(total_w >= 3438 && total_w <= 3442);
        // L'ultima zona raggiunge il bordo destro (entro 2 px).
        let last = rects[2];
        assert!((last.x + last.w - 3440).abs() <= 2);
    }

    #[test]
    fn zone_contigue_con_pesi() {
        // Con pesi, le zone devono restare contigue (x_{j+1} = x_j + w_j).
        let rects = grid_rects(2, 3, &[0.5, 0.25, 0.25], &[0.4, 0.35, 0.25], &Spacing::default(), ref_area());
        for i in 0..2 {
            let a = rects[i * 3];
            let b = rects[i * 3 + 1];
            assert_eq!(b.x, a.x + a.w, "colonne non contigue in riga {}", i);
        }
        for j in 0..3 {
            let a = rects[j];
            let b = rects[3 + j];
            assert_eq!(b.y, a.y + a.h, "righe non contigue in colonna {}", j);
        }
    }
}