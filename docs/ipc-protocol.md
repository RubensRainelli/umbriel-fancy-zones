# Protocollo IPC — Noctalia-Umbriel FancyZones

> Specifica del protocollo tra daemon `umbriel-fz`, CLI `fzctl`, plugin Noctalia `umbriel-fz/zones` (overlay+editor) e Umbriel.
> Le capacità sottostanti sono quelle verificate di [`docs/ipc-capabilities.md`](./ipc-capabilities.md).

---

## 1. Socket del daemon

| Aspetto | Valore |
|---|---|
| Percorso | `$XDG_RUNTIME_DIR/umbriel-fz.sock` (override: env `UMBRIEL_FZ_SOCKET`) |
| Tipo | UNIX stream socket, JSON-line: un messaggio JSON completo per riga, UTF-8, terminato da `\n` |
| Client ammessi | `fzctl`, plugin Noctalia (entry `overlay`/`editor`), qualsiasi tool di debug |
| Fallback transport | Se un client non può aprire socket UNIX (vedi §7): TCP `127.0.0.1` su porta effimera, scritta in `$XDG_RUNTIME_DIR/umbriel-fz/port` (permessi 0600) |
| Lifecycle | Il daemon crea il socket in `umbriel-fz daemon`; i client si connettono on-demand, una connessione per richiesta/rsposta oppure una connessione persistente per gli eventi push |

### 1.1 Richiesta/risposta con id correlato

Ogni richiesta porta un `id` intero positivo scelto dal client; la risposta riporta lo stesso `id`.

```jsonc
// richiesta
{"id": 1, "cmd": "snap", "zone": "1"}
// risposta ok
{"id": 1, "ok": {"windowId": "dfb6d5b5...", "layoutId": "grid-2x2-custom", "zoneId": "1", "geometry": {"x": 8, "y": 42, "w": 1704, "h": 664}}}
// risposta errore
{"id": 1, "err": "no focused window", "code": "no-focused-window"}
```

- Timeout client: 2000 ms (allineato al timeout di `noctalia.umbriel.action()`); il daemon risponde sempre, anche in errore.
- Codici errore standard: `no-focused-window`, `not-floating`, `unknown-zone`, `unknown-layout`, `duplicate-binding`, `duplicate-chord`, `duplicate-app`, `clamp-hint`, `socket-unavailable`, `internal`.
- Un client può tenere una connessione aperta per ricevere eventi push (§4); in tal caso le richieste viaggiano sulla stessa connessione.

### 1.2 Connessione del daemon a Umbriel

Il daemon apre **una** connessione persistente a `$UMBRIEL_SOCKET` (fallback `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock`):

- `{"cmd":"subscribe","events":["windows","workspaces","outputs"]}` → stato iniziale + snapshot throttlati a 16 ms (sostituire lo stato locale, mai mergiare).
- Azioni: `{"cmd":"action","action":"<nome>", ...campi}` → `{"ok":null}` o `{"err":"..."}`.
- Reconnect con backoff (100 ms → 5 s); durante la disconnessione le richieste dei client falliscono con `socket-unavailable`.

### 1.3 Socket companion dell'editor (`ui.pixelStream`)

| Aspetto | Valore |
|---|---|
| Percorso | `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock` (override: env `UMBRIEL_FZ_EDITOR_SOCK`) |
| Tipo | UNIX **SEQPACKET**, protocollo "Pixel streams" di Noctalia (doc v5.8.0): messaggi = sequenze di u32 little-endian; `HELLO [1, version]`, `REQUEST [2, 0]`, risposta `BUFFER [1, id, w, h]` + 1 fd memfd sigillato via SCM_RIGHTS, poi `FRAME [2, id]` |
| Scopo | È il "companion process" richiesto dal controllo `ui.pixelStream` dell'editor (plugin_api 40): il daemon risponde a ogni REQUEST con un frame RGBA **trasparente** 640×360 (double buffer memfd, `daemon/src/daemon/companion.rs`, dipendenza `libc 0.2.191`), così il controllo è invisibile ma attivo sopra le zone |
| Effetto | Le callback del pixelStream (`onPointerMove`/`onPointerDown`/`onPointerUp`/`onRightClick`) ricevono x,y normalizzati 0..1 sul frame (con `fit = "stretch"`: mappatura lineare su tutta la larghezza/altezza del layer, senza drift su ultrawide): linea che segue il puntatore, click sinistro = seleziona la zona, Shift+click = taglia alla posizione, Ctrl+click = elimina la zona, drag dei divisori. Il payload `editor.open` include `companionSocket` con il path di questo socket |

---

## 2. Set completo comandi CLI (`fzctl`)

Sintassi esatta (ogni subcomando è una richiesta al socket del daemon, salvo `daemon`):

```bash
fzctl daemon                                # avvia il daemon in foreground (unico processo)
fzctl ping                                  # → "pong" se il daemon risponde
fzctl status [--json]                       # stato: layout attivi per (output,workspace), finestra focus, zona corrente, output
fzctl snap [--zone <id|indice>] [--zones <id,id,...>] [--window <id>] [--output <nome>]
                                            # snap finestra focus (o --window) in una zona o bounding box
fzctl cycle-next [--window <id>]            # zona successiva nel layout attivo (wrap)
fzctl cycle-prev [--window <id>]            # zona precedente
fzctl layout list [--json]                  # elenca layout (built-in + custom) con id e nome
fzctl layout show <layout-id> [--json]      # dettagli geometria di un layout
fzctl layout next [--output <nome>]         # layout successivo per l'output della finestra focus
fzctl layout prev [--output <nome>]         # layout precedente
fzctl layout apply <layout-id> [--output <nome>] [--workspace <nome>]
                                            # imposta il binding attivo e persiste applied-layouts.json
fzctl overlay show [--output <nome>]        # mostra overlay zone (default: output della finestra focus)
fzctl overlay hide [--output <nome>]
fzctl overlay toggle [--output <nome>]
fzctl editor open [--layout <layout-id>]    # apre l'editor zone (plugin)
fzctl editor save --file <path>             # salva il layout modificato (JSON conforme a schemas/custom-layouts.json)
fzctl editor cancel                         # scarta la sessione editor
fzctl rules list [--json]                   # elenca le regole app (entry autoApply=true)
fzctl rules set <app-id> --layout <id> [--zone <id>] [--workspace <nome>] [--output <nome>] [--auto-apply]
fzctl rules remove <app-id>
fzctl history show [<app-id>] [--json]      # ultima zona/layout per app
fzctl history clear [<app-id>]              # azzera history (o di una sola app)
fzctl hotkeys apply                         # materializza layout-hotkeys.json come keybind in ~/.config/umbriel/config.toml + config-reload
fzctl hotkeys list [--json]
```

Esempi copiabili:

```bash
fzctl snap --zone 1
fzctl snap --zones 1,2,5
fzctl cycle-next
fzctl layout apply grid-2x2-custom --output DP-1 --workspace rec
fzctl rules set vivaldi-stable --layout grid-2x2-custom --zone 1 --workspace rec --auto-apply
fzctl overlay show --output DP-1
```

---

## 3. Mappatura esplicita: comando CLI → azioni Umbriel

| Comando `fzctl` | Azioni/e Umbriel corrispondenti (via socket del daemon) |
|---|---|
| `snap` | Se finestra non floating e layout tiling: `window-toggle-floating`. Se workspace tiled: `workspace-set-layout stacking` (garanzia). Poi: `window-set-primary-extent <zw/uw>`, `window-set-secondary-extent <zh/uh>`, `window-move-to top_left <zx-ux> <zy-uy>`. Verifica postuma via snapshot `windows`. |
| `snap --zones a,b,c` | Come sopra, con bbox = unione dei rettangoli (un solo move+extent). |
| `cycle-next` / `cycle-prev` | Come `snap` sulla zona successiva/precedente del layout attivo (stato nel daemon). |
| `layout next/prev/apply` | Nessuna azione diretta su finestre: aggiorna il binding nel daemon e persiste. Opzionale di garanzia: `workspace-set-layout stacking`. |
| `overlay show/hide/toggle` | Nessuna azione Umbriel: push evento al plugin, che mostra/nasconde la propria `[[layer]]` (`noctalia.layer.show/hide`). |
| `editor open/save/cancel` | Nessuna azione Umbriel diretta; al save il daemon applica il nuovo layout alla finestra focus (come `snap`). |
| `rules set/remove/list` | Nessuna azione immediata; all'evento finestra focus con app corrispondente: `window-move-to-workspace <nome>` (se previsto) + snap come da `snap`. |
| `history show/clear` | Nessuna azione Umbriel (persistenza daemon). |
| `hotkeys apply` | `config-reload` (dopo aver riscritto i keybind in config.toml). |
| `status` | Query `windows`, `workspaces`, `outputs`, `focused-window` (già nello stato subscribe). |
| `ping` | Nessuna azione. |

Nota: il plugin può anche usare `noctalia.umbriel.action()` per le stesse azioni quando l'iniziativa è del plugin (es. click su zona dell'overlay), ma **tutte le operazioni con stato** (snap, cycle, layout, regole) passano dal daemon, che è l'unico proprietario dello stato.

---

## 4. Eventi push del daemon → plugin

Formato: `{"event":"<nome>","payload":{...}}` (senza `id`). Canale: la connessione persistente del plugin al socket del daemon; fallback: `noctalia msg plugin umbriel-fz/zones:<entry> <target> <event> [payload]`.

| Evento | Payload | Effetto atteso nel plugin |
|---|---|---|
| `overlay.show` | `{output, layoutId, layoutName, mode: "display"\|"editor", zones: [{id, name, x, y, w, h}], spacing: {around, between}}` — geometrie in px logici già calcolate dal daemon | Mostra la layer `overlay` con le zone disegnate (theming `noctalia.getColor`) |
| `overlay.hide` | `{output}` | Nasconde la layer |
| `layout.changed` | `{output, workspace, layoutId, layoutName}` | Indicatore nome layout via `noctalia.osd.show` o `noctalia.notify`, **debounce 300 ms** (cambi rapidi → solo l'ultimo) |
| `editor.open` | `{layoutId?, zones?, windowId?, companionSocket?}` | Apre la surface editor interattiva; `companionSocket` è il path del socket companion del pixelStream (vedi §1.3). Payload vuoto = modalità nuovo layout (bottone **Nuovo layout** del pannello) |
| `editor.closed` | `{saved: bool}` | Chiude la surface editor |
| `cycle.state` | `{windowId, layoutId, zoneId, zoneIndex, zoneCount}` | OSD opzionale con zona corrente |
| `error` | `{code, message}` | `noctalia.notifyError` |

---

## 5. Richieste plugin → daemon

Il plugin si connette allo stesso socket del daemon e invia richieste con `id`:

| `cmd` | Payload | Effetto nel daemon |
|---|---|---|
| `snap` | `{zone, window?}` | Snap come da CLI (il plugin NON calcola geometrie: le chiede) |
| `cycle.next` / `cycle.prev` | `{window?}` | Cycling |
| `overlay.hide` | `{output?}` | Nasconde overlay (es. dopo snap da click) |
| `layout.apply` | `{layoutId, output?, workspace?}` | Cambia binding attivo |
| `editor.save` | `{layout: {...}, name?}` | Valida contro `schemas/custom-layouts.json`, persiste, applica alla finestra focus, chiude editor. `name` è il nome del layout digitato nel campo della toolbar |
| `editor.cancel` | `{}` | Scarta sessione editor |
| `rules.set` / `rules.remove` | vedi CLI | Persistenza regole |
| `status` | `{}` | Stato corrente |

Flusso "click su zona dell'overlay": il plugin (con `click_through=false` in modalità interattiva) intercetta il click, invia `{"id":n,"cmd":"snap","zone":"<id>"}` al daemon; il daemon esegue le azioni Umbriel con la propria connessione persistente e risponde; il plugin aggiorna la UI. Il plugin può in parallelo usare `noctalia.umbriel.action()` solo per azioni stateless di garanzia (es. `workspace-set-layout stacking`).

---

## 6. Flusso di attivazione (hotkey / hot corner)

```
keybind Umbriel: "Mod+Shift+1" = { action = "spawn fzctl snap --zone 1" }
hot corner:      hot_corners.top_left.action = "spawn fzctl snap --zone 1"
```

Non esiste drag-to-snap via IPC (gap #5): l'attivazione è solo hotkey/hot corner/click sull'overlay. Il drag nativo di Umbriel sposta le floating ma non ha drop-zone custom.

---

## 7. Trasporto del plugin: rischio e fallback

`[DA VERIFICARE]` se il runtime Luau di Noctalia 5.8.0 espone API per socket UNIX. Piano:

1. **Primario**: socket UNIX `$XDG_RUNTIME_DIR/umbriel-fz.sock` (se il runtime Luau lo consente).
2. **Fallback A**: TCP localhost — il daemon ascolta anche su `127.0.0.1:<porta effimera>`, scritta in `$XDG_RUNTIME_DIR/umbriel-fz/port`; stesso protocollo JSON-line.
3. **Fallback B**: mailbox su file in `$XDG_RUNTIME_DIR/umbriel-fz/mailbox/` (file richiesta/risposta per id) — ultimo recurso, con polling.

In tutti i casi il plugin mantiene `noctalia.umbriel.action()` per le azioni Umbriel dirette (non passa dal daemon), quindi l'overlay resta funzionante anche con daemon assente (degrado: niente stato/persistenza).

---

## 8. Regole di robustezza

- Ogni azione Umbriel può rispondere `{"err":...}`: il daemon la tratta come segnale di stato (vedi tabella errori in `docs/architecture.md` §7), non come crash.
- Snapshot 16 ms: sostituire lo stato locale, mai mergiare; debounce per azioni innescate da eventi (finestra stabile per ≥2 snapshot).
- Scrittura file: sempre temp + `rename` atomico; mai sovrascrivere in-place.
- Nessun subprocess per azione: tutte le azioni Umbriel passano dalla connessione persistente del daemon (il `spawn` esiste solo per il bridge keybind→CLI).
