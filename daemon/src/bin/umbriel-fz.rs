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

//! Binario `umbriel-fz`: avvia il daemon in foreground.
//!
//! Uso: `umbriel-fz daemon` (o nessun argomento) → `run_daemon()`.
//! Qualsiasi altro argomento → usage su stderr ed exit 1.

use umbriel_fz::daemon;

const USAGE: &str = "\
umbriel-fz — daemon FancyZones-style per Umbriel (Noctalia-Umbriel FancyZones)

Uso:
  umbriel-fz daemon        avvia il daemon in foreground (unico processo)
  umbriel-fz               idem (argomento opzionale)

Il daemon crea il socket $XDG_RUNTIME_DIR/umbriel-fz.sock (override:
UMBRIEL_FZ_SOCKET) e il fallback TCP 127.0.0.1 (porta in
$XDG_RUNTIME_DIR/umbriel-fz/port). Client: fzctl, plugin Noctalia.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        // Nessun argomento oppure `daemon`: avvia il daemon (non ritorna).
        None | Some("daemon") => daemon::run_daemon(),
        Some("--help") | Some("-h") | Some("help") => {
            print!("{}", USAGE);
            std::process::exit(0);
        }
        Some(other) => {
            eprintln!("umbriel-fz: argomento sconosciuto: {}", other);
            eprint!("{}", USAGE);
            std::process::exit(1);
        }
    }
}