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

//! `umbriel-fz` — libreria condivisa dai due bin (daemon `umbriel-fz` + CLI `fzctl`).
//!
//! Moduli:
//! - [`eula`]: Clausola 3 PEFL — approvazione EULA con persistenza di 7 giorni.
//! - [`geom`]: matematica zone (funzioni pure, nessun IO).
//! - [`layout`]: definizioni layout (built-in riservati + custom) e registry.
//! - [`umbriel`]: connessione persistente al socket Umbriel (subscribe + azioni).
//! - [`store`]: persistenza atomica dei file JSON.
//! - [`server`]: socket server (UNIX + TCP fallback + mailbox plugin).
//! - [`log`]: log su stderr con timestamp.
//! - [`daemon`]: logica centrale (stato, dispatch comandi, snap, cycling,
//!   regole, editor, overlay, hotkeys).

pub mod daemon;
pub mod eula;
pub mod geom;
pub mod layout;
pub mod log;
pub mod server;
pub mod store;
pub mod umbriel;