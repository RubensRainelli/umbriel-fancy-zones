# Noctalia-Umbriel FancyZones — Onboarding

Integrazione di zone snapping stile FancyZones per **Umbriel 1.1.0** +
**Noctalia 5.8.0** su Arch/CachyOS (ambiente di riferimento: output `DP-1`
3440x1440@144, usable area 3440x1360+0+34, workspace stacking `rec`).

Componenti:

| Componente | Nome | Ruolo |
|---|---|---|
| Daemon | `umbriel-fz` (subcomando `daemon`) | unico proprietario dello stato zone; parla con Umbriel via socket JSON-line |
| CLI | `fzctl` | client sottile del socket del daemon |
| Plugin Noctalia | `umbriel-fz/zones` | overlay zone + editor interattivo (layer-shell Luau) |
| Config | `~/.config/umbriel-fancy-zones/` | 4 file JSON (schemi in `schemas/`) |
| Stato runtime | `~/.local/state/umbriel-fancy-zones/state.json` | finestre→zona, cursori cycling, layout attivi |

---

## Prerequisiti

- Arch Linux o CachyOS con **Umbriel 1.1.0** in esecuzione (sessione Wayland).
- **Noctalia 5.8.0** (shell) — per l'overlay/editor.
- `~/.local/bin` nel `PATH` (nello standard di Arch lo è).
- Facoltativi: **fish** (per i completamenti), **systemd utente** (per l'avvio automatico), toolchain **Rust** (per compilare il daemon da sorgente).

## Installazione

```bash
./integration/install.sh
```

Lo script è idempotente e sicuro (`set -euo pipefail`):

1. copia `umbriel-fz` e `fzctl` da `daemon/target/release/` in `~/.local/bin/` (se esistono);
2. copia il plugin da `plugin/` in `~/.local/share/noctalia/plugins/umbriel-fz-zones/` (se esiste);
3. crea `~/.config/umbriel-fancy-zones/` con default minimi validi contro gli schemi (`custom-layouts.json` con i built-in, `applied-layouts.json` vuoto, `layout-hotkeys.json` con i default, `app-zone-history.json` vuoto) — **mai sovrascrivendo file esistenti**;
4. installa il completamento fish in `~/.config/fish/completions/fzctl.fish`;
5. stampa le istruzioni per i keybind Umbriel.

Le parti mancanti del progetto (binari non compilati, plugin non ancora scritto) vengono **saltate con un warning**: riesegui lo script dopo averle prodotte.

## Avvio del daemon

**Manuale (foreground):**

```bash
umbriel-fz daemon
```

**Con systemd (utente):** vedi [systemd/README.md](systemd/README.md):

```bash
mkdir -p ~/.config/systemd/user
cp integration/systemd/umbriel-fz.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now umbriel-fz.service
```

Verifica: `fzctl ping` deve rispondere `pong` in < 100 ms.

## Keybind Umbriel

Gli snippet pronti sono in [umbriel/config-snippets.toml](umbriel/config-snippets.toml): incollali in `~/.config/umbriel/config.toml` (blocco `[keybinds]`, `[[workspace]]`, `[[window_rule]]`, `[hot_corners.*]`), poi `umbriel config validate && umbriel config-reload`.

Chord di default (tutte con `repeat = false`):

| Chord | Azione |
|---|---|
| `Mod+Shift+1` … `Mod+Shift+4` | snap finestra focus nella zona 1..4 |
| `Mod+Shift+b` | snap bounding box zone 1+2 |
| `Mod+Page_Up` / `Mod+Page_Down` | cycle zona precedente / successiva (con wrap) |
| `Mod+Shift+bracketleft` / `Mod+Shift+bracketright` | layout precedente / successivo |
| `Mod+Shift+space` | overlay zone on/off |
| `Mod+Shift+e` | editor zone |

Hot corner di esempio: `hot_corners.top_left.action = "spawn fzctl snap --zone 1"`.

In alternativa, con il daemon attivo, `fzctl hotkeys apply` materializza i binding di `layout-hotkeys.json` direttamente in `~/.config/umbriel/config.toml` + `config-reload`.

## Esempi `fzctl`

```bash
fzctl snap --zone 1                          # snap zona 1
fzctl snap --zones 1,2,5                     # bounding box di 3 zone
fzctl cycle-next                             # zona successiva
fzctl layout list                            # layout built-in + custom
fzctl layout apply grid-2x2-custom --output DP-1 --workspace rec
fzctl overlay show --output DP-1             # mostra overlay
fzctl editor open                            # editor zone
fzctl rules set vivaldi-stable --layout grid-2x2-custom --zone 1 --workspace rec --auto-apply
fzctl history show                           # ultima zona/layout per app
fzctl status --json                          # stato completo
```

Completamenti fish inclusi per tutti i subcomandi e le opzioni.

## Cosa NON fa questo progetto

- **NON esiste drag-to-snap**: via IPC non è possibile iniettare eventi del puntatore (gap #5 di `docs/ipc-capabilities.md`). L'attivazione dello snap è **solo** via hotkey, hot corner o click sull'overlay del plugin. Il drag nativo di Umbriel sposta le floating ma non ha drop-zone custom.
- Il daemon non fa rendering di UI (è il plugin Noctalia) e non sostituisce le azioni Umbriel già esistenti (focus, workspace, output).

## Consumi attesi

- Daemon in idle: **< 30 MB RSS** (verifica: `ps -o rss -p $(pgrep -f 'umbriel-fz daemon')`), CPU ~0% in idle.
- Snapshot di stato throttlati a 16 ms; nessuna coda di richieste (se il socket Umbriel è assente, le richieste rispondono subito `socket-unavailable`).

## Struttura di questa directory

```
integration/
├── README.md                      ← questo file
├── install.sh                     ← installazione idempotente
├── umbriel/
│   └── config-snippets.toml       ← snippet commentati per ~/.config/umbriel/config.toml
├── completions/
│   └── fzctl.fish                 ← completamenti fish per fzctl
└── systemd/
    ├── umbriel-fz.service         ← unit systemd --user
    └── README.md                  ← comandi di installazione della unit
```
