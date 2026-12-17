# =============================================================================
# Completamenti fish per `fzctl` — Noctalia-Umbriel FancyZones
# =============================================================================
# Installazione: copia questo file in ~/.config/fish/completions/fzctl.fish
# (integration/install.sh lo fa automaticamente).
# Fonte dei subcomandi: docs/ipc-protocol.md §2.
# =============================================================================

# fzctl è un client sottile: nessun file/argomento posizionale obbligatorio
# globale, tutti i comandi sono subcomandi del daemon.
complete -c fzctl -f -d "Client CLI del daemon umbriel-fz (zone snapping per Umbriel)"

# --- Subcomandi di primo livello ---------------------------------------------
complete -c fzctl -n __fish_use_subcommand -a daemon -d "Avvia il daemon in foreground (unico processo)"
complete -c fzctl -n __fish_use_subcommand -a ping -d "Verifica che il daemon risponda (risposta: pong)"
complete -c fzctl -n __fish_use_subcommand -a status -d "Stato: layout attivi per (output,workspace), finestra focus, zona corrente, output"
complete -c fzctl -n __fish_use_subcommand -a snap -d "Snap della finestra focus (o --window) in una zona o bounding box"
complete -c fzctl -n __fish_use_subcommand -a cycle-next -d "Zona successiva nel layout attivo (con wrap)"
complete -c fzctl -n __fish_use_subcommand -a cycle-prev -d "Zona precedente nel layout attivo (con wrap)"
complete -c fzctl -n __fish_use_subcommand -a layout -d "Gestione layout: list, show, next, prev, apply"
complete -c fzctl -n __fish_use_subcommand -a overlay -d "Overlay zone (plugin Noctalia): show, hide, toggle"
complete -c fzctl -n __fish_use_subcommand -a editor -d "Editor zone interattivo: open, save, cancel"
complete -c fzctl -n __fish_use_subcommand -a rules -d "Regole per app_id: list, set, remove"
complete -c fzctl -n __fish_use_subcommand -a history -d "Ultima zona/layout per app: show, clear"
complete -c fzctl -n __fish_use_subcommand -a hotkeys -d "Keybind da layout-hotkeys.json: apply, list"

# --- fzctl status -------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from status" -l json -d "Output in JSON"

# --- fzctl snap ---------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from snap" -l zone -d "Id o indice 1-based della zona in cui snappare" -x
complete -c fzctl -n "__fish_seen_subcommand_from snap" -l zones -d "Lista di zone da unire in bounding box (es. 1,2,5)" -x -a "1,2 1,2,5"
complete -c fzctl -n "__fish_seen_subcommand_from snap" -l window -d "Window-id Umbriel di destinazione (default: finestra focus)" -x
complete -c fzctl -n "__fish_seen_subcommand_from snap" -l output -d "Nome dell'output di destinazione (es. DP-1)" -x

# --- fzctl cycle-next / cycle-prev --------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from cycle-next cycle-prev" -l window -d "Window-id Umbriel di destinazione (default: finestra focus)" -x

# --- fzctl layout -------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from layout" -a list -d "Elenca layout (built-in + custom) con id e nome"
complete -c fzctl -n "__fish_seen_subcommand_from layout" -a show -d "Dettagli geometria di un layout"
complete -c fzctl -n "__fish_seen_subcommand_from layout" -a next -d "Layout successivo per l'output della finestra focus"
complete -c fzctl -n "__fish_seen_subcommand_from layout" -a prev -d "Layout precedente per l'output della finestra focus"
complete -c fzctl -n "__fish_seen_subcommand_from layout" -a apply -d "Imposta il binding attivo e persiste applied-layouts.json"
complete -c fzctl -n "__fish_seen_subcommand_from layout; and __fish_seen_subcommand_from list" -l json -d "Output in JSON"
complete -c fzctl -n "__fish_seen_subcommand_from layout; and __fish_seen_subcommand_from show" -l json -d "Output in JSON"
complete -c fzctl -n "__fish_seen_subcommand_from layout; and __fish_seen_subcommand_from next prev" -l output -d "Output di riferimento (default: output della finestra focus)" -x
complete -c fzctl -n "__fish_seen_subcommand_from layout; and __fish_seen_subcommand_from apply" -l output -d "Output del binding (es. DP-1)" -x
complete -c fzctl -n "__fish_seen_subcommand_from layout; and __fish_seen_subcommand_from apply" -l workspace -d "Workspace del binding (es. rec)" -x

# --- fzctl overlay ------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from overlay" -a show -d "Mostra overlay zone (default: output della finestra focus)"
complete -c fzctl -n "__fish_seen_subcommand_from overlay" -a hide -d "Nasconde overlay zone"
complete -c fzctl -n "__fish_seen_subcommand_from overlay" -a toggle -d "Mostra/nasconde overlay zone"
complete -c fzctl -n "__fish_seen_subcommand_from overlay" -l output -d "Output di destinazione (es. DP-1)" -x

# --- fzctl editor -------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from editor" -a open -d "Apre l'editor zone (plugin Noctalia)"
complete -c fzctl -n "__fish_seen_subcommand_from editor" -a save -d "Salva il layout modificato (JSON conforme a schemas/custom-layouts.json)"
complete -c fzctl -n "__fish_seen_subcommand_from editor" -a cancel -d "Scarta la sessione editor"
complete -c fzctl -n "__fish_seen_subcommand_from editor; and __fish_seen_subcommand_from open" -l layout -d "Id del layout da aprire (default: layout attivo)" -x
complete -c fzctl -n "__fish_seen_subcommand_from editor; and __fish_seen_subcommand_from save" -l file -d "Percorso del file JSON del layout" -r -F

# --- fzctl rules --------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from rules" -a list -d "Elenca le regole app (entry autoApply=true)"
complete -c fzctl -n "__fish_seen_subcommand_from rules" -a set -d "Aggiunge/aggiorna una regola per app_id"
complete -c fzctl -n "__fish_seen_subcommand_from rules" -a remove -d "Rimuove la regola per app_id"
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from list" -l json -d "Output in JSON"
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from set" -l layout -d "Id del layout da applicare all'app" -x
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from set" -l zone -d "Id della zona in cui snappare l'app" -x
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from set" -l workspace -d "Workspace su cui spostare l'app (es. rec)" -x
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from set" -l output -d "Output di destinazione (es. DP-1)" -x
complete -c fzctl -n "__fish_seen_subcommand_from rules; and __fish_seen_subcommand_from set" -l auto-apply -d "Applica la regola automaticamente alla finestra dell'app"

# --- fzctl history ------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from history" -a show -d "Ultima zona/layout per app (o di una sola app)"
complete -c fzctl -n "__fish_seen_subcommand_from history" -a clear -d "Azzera history (o di una sola app)"
complete -c fzctl -n "__fish_seen_subcommand_from history; and __fish_seen_subcommand_from show" -l json -d "Output in JSON"

# --- fzctl hotkeys ------------------------------------------------------------
complete -c fzctl -n "__fish_seen_subcommand_from hotkeys" -a apply -d "Materializza layout-hotkeys.json come keybind in ~/.config/umbriel/config.toml + config-reload"
complete -c fzctl -n "__fish_seen_subcommand_from hotkeys" -a list -d "Elenca i binding di scorciatoia"
complete -c fzctl -n "__fish_seen_subcommand_from hotkeys; and __fish_seen_subcommand_from list" -l json -d "Output in JSON"