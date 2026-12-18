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

//! Logica centrale del daemon `umbriel-fz` — modulo a directory.
//!
//! Ogni sotto-modulo è piccolo e ha una responsabilità unica:
//! - [`state`]: stato in memoria + persistenza atomica (4 JSON + state.json).
//! - [`conn`]: helper sulla connessione Umbriel (focus, output, azioni).
//! - [`snap`]: snap zona/bbox + verifica postuma (tolleranza 8 px).
//! - [`cycle`]: cycling zone per finestra con wrap.
//! - [`layoutcmd`]: layout list/show/next/prev/apply + binding.
//! - [`editor`]: sessione editor in memoria (open/save/cancel).
//! - [`hotkeys`]: materializzazione chord in `~/.config/umbriel/config.toml`.
//! - [`rules`]: regole app_id, history, auto-apply debounced.
//! - [`overlay`]: eventi overlay.show/hide/toggle.
//! - [`dispatch`]: instradamento comandi JSON → handler.
//! - [`status`]: ping + status.

pub mod conn;
pub mod companion;
pub mod cycle;
pub mod dispatch;
pub mod editor;
pub mod hotkeys;
pub mod layoutcmd;
pub mod overlay;
pub mod rules;
pub mod snap;
pub mod state;
pub mod status;

use crate::layout::LayoutRegistry;
use crate::server::{self, Hub};
use crate::store::Store;
use crate::umbriel::UmbrielHandle;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Risultato di un comando del daemon: `Ok(valore ok)` oppure
/// `Err((code, message))` con i codici di docs/ipc-protocol.md §1.1.
pub type R<T> = Result<T, (String, String)>;

/// Costruisce un errore standard `(code, message)`.
pub fn err(code: &str, msg: impl Into<String>) -> (String, String) {
    (code.to_string(), msg.into())
}

/// Campo di richiesta come stringa (accetta anche numeri, es. zona `3`).
pub fn str_field(req: &Value, key: &str) -> Option<String> {
    req.get(key).map(|v| {
        if let Some(s) = v.as_str() {
            s.to_string()
        } else if let Some(n) = v.as_i64() {
            n.to_string()
        } else {
            v.to_string()
        }
    })
}

/// Il daemon: unico proprietario dello stato zone.
pub struct Daemon {
    pub umbriel: UmbrielHandle,
    pub hub: Hub,
    pub store: Store,
    pub registry: Mutex<LayoutRegistry>,
    pub st: Mutex<state::DaemonState>,
    pub started: Instant,
}

impl Daemon {
    /// Costruisce il daemon caricando i file di persistenza. File
    /// mancanti/corrotti → default documentati + log, mai crash.
    pub fn new() -> Arc<Self> {
        let store = Store::new();
        let umbriel = UmbrielHandle::spawn();
        let hub = Hub::new(server::mailbox_dir());

        let mut registry = LayoutRegistry::new();
        let doc = Store::load_or_default(
            &store.config_path("custom-layouts.json"),
            crate::store::default_custom_layouts(),
            "custom-layouts.json",
        );
        match crate::layout::parse_custom_layouts_doc(&doc) {
            Ok(customs) => registry.set_customs(customs),
            Err(e) => crate::log::warn(&format!(
                "custom-layouts.json non valido, uso default: {}",
                e
            )),
        }

        let st = state::load_state(&store);
        crate::log::info(&format!(
            "stato caricato: {} binding, {} entry app/history, {} hotkeys",
            st.bindings.len(),
            st.entries.len(),
            st.hotkeys.len()
        ));

        Arc::new(Self {
            umbriel,
            hub,
            store,
            registry: Mutex::new(registry),
            st: Mutex::new(st),
            started: Instant::now(),
        })
    }

    /// Punto d'ingresso unico per tutte le richieste (socket/mailbox).
    pub fn handle(&self, req: &Value) -> Value {
        dispatch::handle_command(self, req)
    }
}

/// Entry point del subcomando `umbriel-fz daemon`: avvia i server e il
/// consumer degli snapshot Umbriel; non ritorna mai.
pub fn run_daemon() -> ! {
    let d = Daemon::new();

    // Companion pixel-stream per l'editor (ui.pixelStream): il plugin lo
    // usa come superficie input con coordinate del puntatore; i frame sono
    // trasparenti, quindi invisibile. Vedi daemon/companion.rs.
    companion::start(companion::socket_path());

    // Consumer snapshot: regole auto-apply debounced (≥2 snapshot stabili).
    if let Some(rx) = d.umbriel.take_events() {
        let d2 = d.clone();
        std::thread::Builder::new()
            .name("fz-snapshots".into())
            .spawn(move || {
                for snap in rx.iter() {
                    rules::on_snapshot(&d2, &snap);
                }
            })
            .expect("spawn snapshot consumer");
    }

    let hub = d.hub.clone();
    let handler: server::Handler = {
        let d = d.clone();
        Arc::new(move |req: &Value| d.handle(req))
    };
    server::run_servers(hub, handler);

    crate::log::info("daemon in esecuzione");
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
