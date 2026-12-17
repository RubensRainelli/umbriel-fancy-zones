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

//! Clausola 3 PEFL — approvazione EULA con persistenza locale di 7 giorni.
//!
//! La Clausola 3 richiede che la licenza sia visibile e approvata
//! esplicitamente dall'utente a ogni avvio, oppure al massimo ogni 7 giorni
//! se esiste un meccanismo di persistenza locale della data di approvazione.
//!
//! Questo modulo implementa la **logica pura** dell'approvazione (nessun UI):
//! - [`approval_path`]: percorso del file di persistenza
//!   (`$XDG_STATE_HOME/umbriel-fancy-zones/eula-approval.json`, fallback
//!   `$HOME/.local/state/...`).
//! - [`is_approved_at`]: un'approvazione è valida se `now >= accepted_at` e
//!   `now - accepted_at < 7 giorni` (604800 s).
//! - [`read_approval`] / [`write_approval`]: lettura/scrittura atomica del
//!   file JSON `{"accepted_at": <unix-secs>, "version": "PEFL-1.0"}`.
//!
//! Il prompt effettivo all'avvio è mostrato dal plugin Noctalia
//! (`plugin/bridge.luau`, notifica con pulsante "Accetto"); lo script
//! standalone `scripts/accept-eula.sh` usa lo stesso file di persistenza.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// TTL dell'approvazione: 7 giorni in secondi (Clausola 3 PEFL).
pub const APPROVAL_TTL_SECS: i64 = 7 * 24 * 60 * 60;

/// Versione della licenza persistita nel file di approvazione.
pub const LICENSE_VERSION: &str = "PEFL-1.0";

/// Nome del file di persistenza dell'approvazione EULA.
pub const APPROVAL_FILE: &str = "eula-approval.json";

/// Directory radice dello stato dell'applicazione.
///
/// Rispetta `$XDG_STATE_HOME` (fallback `$HOME/.local/state`); restituisce
/// `None` se nessuna delle due variabili è impostata.
pub fn state_dir() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("umbriel-fancy-zones"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return Some(PathBuf::from(home).join(".local/state/umbriel-fancy-zones"));
        }
    }
    None
}

/// Percorso completo del file di approvazione EULA, oppure `None` se non è
/// possibile resolverlo (né `XDG_STATE_HOME` né `HOME` impostati).
pub fn approval_path() -> Option<PathBuf> {
    state_dir().map(|dir| dir.join(APPROVAL_FILE))
}

/// Un'approvazione è valida se registrata al massimo [`APPROVAL_TTL_SECS`]
/// secondi fa rispetto a `now`.
///
/// Regole (testate in [`tests`]):
/// - `accepted_at` nel futuro (`accepted_at > now`) → non valida (clock
///   manomesso o file corrotto);
/// - `now - accepted_at < TTL` → valida;
/// - `now - accepted_at >= TTL` → scaduta.
pub fn is_approved_at(accepted_at: i64, now: i64) -> bool {
    let age = now - accepted_at;
    age >= 0 && age < APPROVAL_TTL_SECS
}

/// Estrae `accepted_at` (unix seconds) da un contenuto JSON di approvazione.
///
/// Accetta solo un oggetto con campo numerico `accepted_at`; tutto il resto
/// (JSON malformato, campo mancante/non numerico, non-oggetto) → `None`.
pub fn parse_accepted_at(content: &str) -> Option<i64> {
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    let accepted = value.get("accepted_at")?;
    match accepted {
        serde_json::Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

/// Legge il file di approvazione e restituisce `true` se l'approvazione è
/// valida rispetto a `now` (entro 7 giorni). File assente, illeggibile,
/// malformato o scaduto → `false`.
pub fn read_approval_at(path: &Path, now: i64) -> bool {
    match fs::read_to_string(path) {
        Ok(content) => parse_accepted_at(&content).is_some_and(|ts| is_approved_at(ts, now)),
        Err(_) => false,
    }
}

/// Come [`read_approval_at`], ma usa [`approval_path`]; restituisce `false`
/// se il percorso non è risolvibile o il file non esiste.
pub fn read_approval(now: i64) -> bool {
    match approval_path() {
        Some(path) => read_approval_at(&path, now),
        None => false,
    }
}

/// Scrive l'approvazione corrente (timestamp `now`) nel file di persistenza
/// in modo atomico (write temp + rename), creando la directory se serve.
pub fn write_approval_at(path: &Path, now: i64) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = format!(
        "{{\"accepted_at\":{},\"version\":\"{}\"}}\n",
        now, LICENSE_VERSION
    );
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&tmp);
            Err(err)
        }
    }
}

/// Come [`write_approval_at`], ma usa [`approval_path`].
pub fn write_approval(now: i64) -> io::Result<PathBuf> {
    let path = approval_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "impossibile risolvere il percorso di persistenza (XDG_STATE_HOME/HOME assenti)",
        )
    })?;
    write_approval_at(&path, now)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const DAY: i64 = 24 * 60 * 60;

    /// Percorso temporaneo unico per test (evita collisioni tra test paralleli).
    fn tmp_path(name: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        dir.push(format!("umbriel-fz-eula-test-{}-{}-{}", name, std::process::id(), nanos));
        dir
    }

    #[test]
    fn approval_fresh_is_valid() {
        let now = 1_700_000_000;
        assert!(is_approved_at(now, now)); // appena approvata
        assert!(is_approved_at(now - DAY, now)); // 1 giorno fa
        assert!(is_approved_at(now - (APPROVAL_TTL_SECS - 1), now)); // 1 s prima della scadenza
    }

    #[test]
    fn approval_expired_after_seven_days() {
        let now = 1_700_000_000;
        assert!(!is_approved_at(now - APPROVAL_TTL_SECS, now)); // esattamente 7 giorni
        assert!(!is_approved_at(now - APPROVAL_TTL_SECS - DAY, now)); // 8 giorni
        assert!(!is_approved_at(now - 30 * DAY, now)); // 30 giorni
    }

    #[test]
    fn approval_in_future_is_invalid() {
        let now = 1_700_000_000;
        assert!(!is_approved_at(now + 1, now)); // clock manomesso/file corrotto
        assert!(!is_approved_at(now + 7 * DAY, now));
    }

    #[test]
    fn parse_accepts_valid_json() {
        let content = r#"{"accepted_at":1700000000,"version":"PEFL-1.0"}"#;
        assert_eq!(parse_accepted_at(content), Some(1_700_000_000));
    }

    #[test]
    fn parse_rejects_malformed_or_missing() {
        assert_eq!(parse_accepted_at(""), None);
        assert_eq!(parse_accepted_at("not json"), None);
        assert_eq!(parse_accepted_at("[]"), None);
        assert_eq!(parse_accepted_at(r#"{"version":"PEFL-1.0"}"#), None); // manca accepted_at
        assert_eq!(parse_accepted_at(r#"{"accepted_at":"1700000000"}"#), None); // stringa, non numero
        assert_eq!(parse_accepted_at(r#"{"accepted_at":null}"#), None);
    }

    #[test]
    fn read_approval_missing_file_is_false() {
        let path = tmp_path("missing").join(APPROVAL_FILE);
        assert!(!read_approval_at(&path, 1_700_000_000));
    }

    #[test]
    fn read_approval_roundtrip_and_expiry() {
        let dir = tmp_path("roundtrip");
        let path = dir.join(APPROVAL_FILE);
        let now = 1_700_000_000;

        // File assente → non approvato.
        assert!(!read_approval_at(&path, now));

        // Scrittura → approvato.
        write_approval_at(&path, now).expect("write_approval_at");
        assert!(read_approval_at(&path, now));
        assert!(read_approval_at(&path, now + APPROVAL_TTL_SECS - 1));
        assert!(!read_approval_at(&path, now + APPROVAL_TTL_SECS));

        // File corrotto → non approvato (mai panic).
        fs::write(&path, "{corrotto").unwrap();
        assert!(!read_approval_at(&path, now));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_approval_creates_parent_dirs() {
        let dir = tmp_path("mkdirs");
        let path = dir.join("nested").join("deep").join(APPROVAL_FILE);
        write_approval_at(&path, 1_700_000_000).expect("write con mkdir");
        assert!(read_approval_at(&path, 1_700_000_000));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_dir_prefers_xdg_state_home() {
        // Test di risoluzione: con XDG_STATE_HOME impostato, il percorso deve
        // essere <XDG_STATE_HOME>/umbriel-fancy-zones/eula-approval.json.
        // (Le env var sono process-global: questo test è deterministico perché
        // imposta entrambi i valori e non li ripristina — nessun altro test
        // legge state_dir().)
        std::env::set_var("XDG_STATE_HOME", "/tmp/xdg-state-test");
        std::env::set_var("HOME", "/tmp/home-test");
        let path = approval_path().expect("approval_path");
        assert_eq!(path, PathBuf::from("/tmp/xdg-state-test/umbriel-fancy-zones/eula-approval.json"));
    }
}