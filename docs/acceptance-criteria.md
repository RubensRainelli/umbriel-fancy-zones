# Criteri di accettazione — Noctalia-Umbriel FancyZones

> Checklist DoD per QA. Ogni criterio è verificabile con i comandi indicati. Ambiente di riferimento: Arch/CachyOS, output `DP-1` 3440x1440@144, usable area 3440x1360+0+34, workspace stacking `rec`.

---

## Modulo Backend-Core (daemon `umbriel-fz`)

### Connessione e stato
- [ ] `umbriel-fz daemon` parte e crea `$XDG_RUNTIME_DIR/umbriel-fz.sock`; `fzctl ping` risponde `pong` in < 100 ms.
- [ ] Il daemon mantiene UNA connessione persistente a Umbriel: `lsof`/`ss -x` mostra una sola connessione al socket Umbriel, nessun subprocess `umbriel` per azione.
- [ ] Dopo il kill del compositor: il daemon entra in reconnect con backoff (log con attese 100 ms→5 s) e non va in crash; le richieste dei client rispondono `socket-unavailable`.
- [ ] Dopo il riavvio del compositor: il daemon si ricollega e lo stato è coerente (verifica: `fzctl status --json` riporta gli output corretti).
- [ ] Gli snapshot 16 ms sostituiscono lo stato locale: dopo un resize trascinato a mano, `fzctl status` riporta la geometria finale (nessun residuo di stati intermedi).

### Snap e geometria
- [ ] `fzctl snap --zone 1` su finestra floating in `rec`: la finestra occupa la zona 1 con tolleranza ≤ 8 px rispetto alla geometria dichiarata dal layout (verifica: `umbriel windows --json` vs `fzctl layout show <id>`).
- [ ] Snap su finestra tiled in layout scrolling/dwindle/master: il daemon esegue `window-toggle-floating` (o `workspace-set-layout stacking`) e ritenta; lo snap riesce senza intervento manuale.
- [ ] `fzctl snap --zones 1,2,5`: la finestra occupa la bounding box minima delle tre zone (verifica visiva + geometria).
- [ ] Spacing: con `spacing.between=8`, il bordo tra due zone adiacenti dista 8 px logici (verifica: geometrie delle due finestre).
- [ ] Clamp min/max hints: su un'app con hint stretti, lo snap non fallisce; il daemon pusha `error {code:"clamp-hint"}` e il plugin notifica.
- [ ] Ordine resize→move: nessuna finestra resta con posizione/size incoerenti dopo 20 snap consecutivi rapidi (loop di test).

### Cycling e layout
- [ ] `fzctl cycle-next` / `cycle-prev`: la finestra focus passa per tutte le zone del layout attivo in ordine, con wrap (dopo l'ultima torna alla prima).
- [ ] Il cursor di cycling sopravvive al riavvio del daemon (stato in `~/.local/state/umbriel-fancy-zones/state.json`).
- [ ] `fzctl layout next/prev/apply <id>`: il binding (output, workspace)→layout cambia, `applied-layouts.json` aggiornato, evento `layout.changed` pushato al plugin.
- [ ] Cambio layout rapido (5 cambi in < 1 s): l'indicatore mostra solo l'ultimo nome layout (debounce 300 ms).

### Regole e history
- [ ] `fzctl rules set vivaldi-stable --layout grid-2x2-custom --zone 1 --workspace rec --auto-apply`: aprendo Vivaldi, la finestra finisce su `rec` nella zona 1 entro 2 snapshot (≤ 100 ms dopo la stabilizzazione).
- [ ] `fzctl history show` riporta ultima zona/layout per app con timestamp ISO 8601.
- [ ] `fzctl rules remove vivaldi-stable`: la regola cessa di applicarsi al riavvio di Vivaldi.

### Persistenza
- [ ] I 4 file in `~/.config/umbriel-fancy-zones/` sono validi contro gli schemi in `schemas/` (validatore JSON Schema draft 2020-12, es. `check-jsonschema` o `ajv`).
- [ ] Scrittura atomica: kill -9 del daemon durante un salvataggio non lascia file corrotti (verifica: i file restano validi dopo 10 kill casuali).
- [ ] File mancanti/corrotti all'avvio: il daemon riparte con default documentati e logga l'errore (non crasha).

---

## Modulo UI-Overlay-Editor (plugin Noctalia `umbriel-fz/zones`)

### Overlay
- [ ] `fzctl overlay show --output DP-1`: la layer appare full-screen su DP-1 con le zone disegnate; `overlay hide` la rimuove.
- [ ] In modalità display `click_through=true`: le finestre sotto restano cliccabili/trascinabili.
- [ ] Multi-monitor: con `output="all"`, ogni output mostra il proprio overlay con la geometria della propria usable area (test a due output).
- [ ] Theming: i colori delle zone seguono `noctalia.getColor(role)` (cambiando tema shell, l'overlay cambia senza riavvio).
- [ ] Click su zona (modalità interattiva): il plugin invia `snap` al daemon e la finestra focus viene snapata; l'overlay si nasconde dopo lo snap.
- [ ] Hide/show ripetuto (10 cicli): nessuna surface orfana (verifica: `umbriel layers --json` non mostra namespace `noctalia-plugin:umbriel-fz/zones` dopo hide).

### Editor
- [ ] `fzctl editor open`: la surface editor appare con `click_through=false` e `keyboard="on_demand"`; i tasti arrivano all'editor.
- [ ] Split `S` / `Shift+S`: divide la zona focus in due con divisore trascinabile; la geometria risultante è conforme allo schema canvas/grid.
- [ ] Divisori con frecce: il drag sposta il divisore; la snap preview si aggiorna in tempo reale.
- [ ] Merge/eliminazione con `Delete`: le zone selezionate si uniscono/rimuovono; il numero di zone si aggiorna.
- [ ] Mouse e tastiera entrambi funzionanti per tutte le operazioni.
- [ ] `editor save`: il layout è validato, persistito in `custom-layouts.json`, applicato alla finestra focus; `editor cancel` non lascia tracce.
- [ ] Editor su layout built-in: il salvataggio crea un layout custom (non modifica il built-in).

### Feedback
- [ ] `layout.changed` → OSD/notifica con nome layout entro 300 ms dal cambio.
- [ ] `error` dal daemon → `noctalia.notifyError` con messaggio leggibile (nessun errore muto).

---

## Modulo Config-UX

### Hotkey e attivazione
- [ ] `fzctl hotkeys apply` scrive i keybind in `~/.config/umbriel/config.toml` e invia `config-reload`; `umbriel config validate` resta `ok`.
- [ ] Ogni chord in `layout-hotkeys.json` (enabled) funziona da tastiera: snap, bbox, cycle, layout next/prev, overlay toggle, editor open.
- [ ] Hot corner configurato (`hot_corners.<angolo>.action = "spawn fzctl snap --zone 1"`) attiva lo snap.
- [ ] Chord duplicata rifiutata con errore `duplicate-chord` (test: file con due binding sulla stessa chord).

### Documentazione e onboarding
- [ ] README con: installazione plugin, avvio daemon (systemd user service o manuale), esempi di keybind Umbriel, esempi `fzctl`.
- [ ] Tutti i comandi `fzctl` hanno `--help` funzionante.
- [ ] Gli schemi in `schemas/` sono referenziati dalla documentazione e validati in CI (o con script di verifica incluso).

### Robustezza UX
- [ ] Daemon non in esecuzione: `fzctl` esce 1 con messaggio chiaro (nessun output ambiguo, nessun hang).
- [ ] Nessun drag-to-snap promesso: la documentazione dichiara esplicitamente l'attivazione solo hotkey/hot corner/click overlay (gap #5 di ipc-capabilities).
- [ ] Consumi: daemon in idle < 30 MB RSS (verifica: `ps -o rss`), CPU ~0% in idle.

---

## Verifica trasversale (tutti i moduli)

- [ ] Nessun file oltre i deliverable concordati viene creato dal sistema in build/run (tranne config/state attesi).
- [ ] `docs/ipc-capabilities.md` non è stato modificato (verifica: diff con la versione congelata).
- [ ] Test end-to-end: hotkey `Mod+Shift+1` → snap zona 1 su `rec` → history aggiornata → overlay coerente, tutto in < 500 ms dal keypress.