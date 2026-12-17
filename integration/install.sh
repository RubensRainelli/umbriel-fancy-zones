#!/usr/bin/env bash
# =============================================================================
# install.sh — installazione idempotente di Noctalia-Umbriel FancyZones
# =============================================================================
# Copia binari, plugin Noctalia, config di default e completamenti fish nella
# home dell'utente. NON tocca ~/.config/umbriel/config.toml (gli snippet per
# i keybind sono in integration/umbriel/config-snippets.toml: incollali a mano
# oppure usa `fzctl hotkeys apply` dopo aver avviato il daemon).
#
# Uso:  ./integration/install.sh
#
# Lo script è idempotente: può essere rieseguito in qualsiasi momento.
# I file di config esistenti NON vengono mai sovrascritti (solo creati se
# assenti); i binari vengono invece aggiornati a ogni esecuzione.
# Le parti mancanti del progetto (binari non compilati, plugin non ancora
# scritto) vengono saltate con un warning, senza bloccare l'installazione.
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

BIN_DIR="$HOME/.local/bin"
CONFIG_DIR="$HOME/.config/umbriel-fancy-zones"
STATE_DIR="$HOME/.local/state/umbriel-fancy-zones"
PLUGIN_DIR="$HOME/.local/share/noctalia/plugins/umbriel-fz-zones"
FISH_COMPLETIONS_DIR="$HOME/.config/fish/completions"

ok()   { printf '\033[1;32m[ ok ]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*" >&2; }
step() { printf '\033[1;36m==>\033[0m %s\n' "$*"; }

# -----------------------------------------------------------------------------
# 1. Directory di base
# -----------------------------------------------------------------------------
step "Creo le directory necessarie"
mkdir -p "$BIN_DIR" "$CONFIG_DIR" "$STATE_DIR"
ok "BIN_DIR=$BIN_DIR  CONFIG_DIR=$CONFIG_DIR"

# -----------------------------------------------------------------------------
# 2. Binari (umbriel-fz, fzctl) da daemon/target/release/
# -----------------------------------------------------------------------------
step "Installo i binari"
for bin in umbriel-fz fzctl; do
    src="$PROJECT_DIR/daemon/target/release/$bin"
    if [ -f "$src" ]; then
        install -D -m 755 "$src" "$BIN_DIR/$bin"
        ok "$bin installato in $BIN_DIR/$bin"
    else
        warn "$bin non trovato in daemon/target/release/ — salto."
        warn "       Compila il daemon (es. 'cargo build --release' in daemon/) e riesegui."
    fi
done

# -----------------------------------------------------------------------------
# 3. Plugin Noctalia da plugin/
# -----------------------------------------------------------------------------
step "Installo il plugin Noctalia"
if [ -d "$PROJECT_DIR/plugin" ]; then
    mkdir -p "$PLUGIN_DIR"
    # Copia il contenuto della directory plugin (manifest + entry Luau).
    cp -a "$PROJECT_DIR/plugin/." "$PLUGIN_DIR/"
    ok "Plugin copiato in $PLUGIN_DIR"
else
    warn "Directory plugin/ non trovata — salto (l'overlay/editor non saranno disponibili)."
    warn "       Il daemon e la CLI funzionano comunque; il plugin può essere copiato in seguito."
fi

# -----------------------------------------------------------------------------
# 4. Config di default in ~/.config/umbriel-fancy-zones/
#    (solo se i file non esistono già: mai sovrascrivere dati utente)
# -----------------------------------------------------------------------------
step "Creo i file di config di default (se assenti)"

if [ ! -f "$CONFIG_DIR/custom-layouts.json" ]; then
    cat > "$CONFIG_DIR/custom-layouts.json" <<'EOF'
{
  "version": 1,
  "layouts": [
    { "id": "rows-1", "name": "1 riga", "type": "grid", "rows": 1, "columns": 1, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "rows-2", "name": "2 righe", "type": "grid", "rows": 2, "columns": 1, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "rows-3", "name": "3 righe", "type": "grid", "rows": 3, "columns": 1, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "columns-1", "name": "1 colonna", "type": "grid", "rows": 1, "columns": 1, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "columns-2", "name": "2 colonne", "type": "grid", "rows": 1, "columns": 2, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "columns-3", "name": "3 colonne", "type": "grid", "rows": 1, "columns": 3, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "grid-2x2", "name": "Griglia 2x2", "type": "grid", "rows": 2, "columns": 2, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "grid-3x3", "name": "Griglia 3x3", "type": "grid", "rows": 3, "columns": 3, "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "priority-grid", "name": "Griglia con priorità", "type": "grid", "rows": 2, "columns": 2, "rowWeights": [0.6, 0.4], "columnWeights": [0.5, 0.5], "spacing": { "around": 8, "between": 8 }, "source": "built-in" },
    { "id": "focus", "name": "Focus", "type": "canvas", "zones": [ { "id": "center", "name": "Centro", "unit": "fraction", "x": 0.15, "y": 0.15, "w": 0.7, "h": 0.7 } ], "spacing": { "around": 0, "between": 8 }, "source": "built-in" }
  ]
}
EOF
    ok "custom-layouts.json (built-in) creato"
else
    ok "custom-layouts.json già presente — non toccato"
fi

if [ ! -f "$CONFIG_DIR/applied-layouts.json" ]; then
    cat > "$CONFIG_DIR/applied-layouts.json" <<'EOF'
{
  "version": 1,
  "bindings": []
}
EOF
    ok "applied-layouts.json (vuoto) creato"
else
    ok "applied-layouts.json già presente — non toccato"
fi

if [ ! -f "$CONFIG_DIR/layout-hotkeys.json" ]; then
    cat > "$CONFIG_DIR/layout-hotkeys.json" <<'EOF'
{
  "version": 1,
  "bindings": [
    { "chord": "Mod+Shift+1", "action": { "type": "snap-zone", "zone": "1" }, "enabled": true },
    { "chord": "Mod+Shift+2", "action": { "type": "snap-zone", "zone": "2" }, "enabled": true },
    { "chord": "Mod+Shift+3", "action": { "type": "snap-zone", "zone": "3" }, "enabled": true },
    { "chord": "Mod+Shift+4", "action": { "type": "snap-zone", "zone": "4" }, "enabled": true },
    { "chord": "Mod+Shift+b", "action": { "type": "snap-bbox", "zones": ["1", "2"] }, "enabled": true },
    { "chord": "Mod+Page_Up", "action": { "type": "cycle-prev" }, "enabled": true },
    { "chord": "Mod+Page_Down", "action": { "type": "cycle-next" }, "enabled": true },
    { "chord": "Mod+Shift+bracketleft", "action": { "type": "layout-prev" }, "enabled": true },
    { "chord": "Mod+Shift+bracketright", "action": { "type": "layout-next" }, "enabled": true },
    { "chord": "Mod+Shift+space", "action": { "type": "overlay-toggle" }, "enabled": true },
    { "chord": "Mod+Shift+e", "action": { "type": "editor-open" }, "enabled": true }
  ]
}
EOF
    ok "layout-hotkeys.json (default) creato"
else
    ok "layout-hotkeys.json già presente — non toccato"
fi

if [ ! -f "$CONFIG_DIR/app-zone-history.json" ]; then
    cat > "$CONFIG_DIR/app-zone-history.json" <<'EOF'
{
  "version": 1,
  "entries": []
}
EOF
    ok "app-zone-history.json (vuoto) creato"
else
    ok "app-zone-history.json già presente — non toccato"
fi

# -----------------------------------------------------------------------------
# 5. Completamento fish
# -----------------------------------------------------------------------------
step "Installo il completamento fish"
if [ -f "$SCRIPT_DIR/completions/fzctl.fish" ]; then
    mkdir -p "$FISH_COMPLETIONS_DIR"
    install -m 644 "$SCRIPT_DIR/completions/fzctl.fish" "$FISH_COMPLETIONS_DIR/fzctl.fish"
    ok "Completamento installato in $FISH_COMPLETIONS_DIR/fzctl.fish"
else
    warn "completions/fzctl.fish non trovato — salto."
fi

# -----------------------------------------------------------------------------
# 6. Riepilogo e istruzioni successive
# -----------------------------------------------------------------------------
cat <<'EOF'

============================================================
 Installazione completata. Prossimi passi:

 1. AVVIO DEL DAEMON (una delle due):
    - manuale:        umbriel-fz daemon
    - systemd utente: vedi integration/systemd/README.md
                      (systemctl --user enable --now umbriel-fz.service)

 2. KEYBIND UMBRIEL: incolla gli snippet di
    integration/umbriel/config-snippets.toml in
    ~/.config/umbriel/config.toml (blocco [keybinds],
    [[workspace]], [[window_rule]], [hot_corners.*]), poi:
        umbriel config validate && umbriel config-reload
    In alternativa, con il daemon attivo:
        fzctl hotkeys apply
    Chord di default:
        Mod+Shift+1..4        snap zona 1..4
        Mod+Shift+b            snap bounding box zone 1+2
        Mod+Page_Up/Down       cycle zona precedente/successiva
        Mod+Shift+[ / ]        layout precedente/successivo
        Mod+Shift+space        overlay on/off
        Mod+Shift+e            editor zone

 3. VERIFICA:
        fzctl ping             # → pong
        fzctl status           # stato corrente
        fzctl snap --zone 1    # snap della finestra focus

 NB: NON esiste drag-to-snap: l'attivazione è solo via hotkey,
 hot corner o click sull'overlay (gap #5 di ipc-capabilities).
============================================================
EOF
