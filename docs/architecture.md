# Architettura — Noctalia-Umbriel FancyZones

> Stato: **congelato** (design). Fonte di verità sulle capacità: [`docs/ipc-capabilities.md`](./ipc-capabilities.md).
> Ogni decisione qui citata come "gap" rimanda alla tabella gap/workaround di quel documento.

---

## 1. Decisioni di naming

| Elemento | Nome | Percorso / forma |
|---|---|---|
| Daemon | `umbriel-fz` | binario Rust; `umbriel-fz daemon` avvia il loop principale |
| CLI sottile | `fzctl` | secondo binario dello stesso crate; solo client del socket del daemon |
| Plugin Noctalia | `umbriel-fz/zones` (author `umbriel-fz`, plugin `zones`) | directory `~/.local/share/noctalia/plugins/umbriel-fz-zones/` con `plugin.toml` + entry Luau `overlay.luau` e `editor.luau` |
| Entry layer overlay | `overlay` | `[[layer]]` `layer="overlay"`, `click_through=true` in display, `false` in editor, `output="all"` |
| Entry layer editor | `editor` | `[[layer]]` interattiva (`click_through=false`, `keyboard="on_demand"`) |
| Config (persistenza) | `~/.config/umbriel-fancy-zones/` | `custom-layouts.json`, `applied-layouts.json`, `layout-hotkeys.json`, `app-zone-history.json` (schemi in `schemas/`) |
| Stato runtime | `~/.local/state/umbriel-fancy-zones/state.json` | finestra→zona, cursori di cycling, ultimo layout per (output, workspace) |
| Socket daemon | `$XDG_RUNTIME_DIR/umbriel-fz.sock` | override: env `UMBRIEL_FZ_SOCKET`; fallback TCP `127.0.0.1` su porta effimera scritta in `$XDG_RUNTIME_DIR/umbriel-fz/port` (vedi §7) |
| Socket companion editor | `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock` | override: env `UMBRIEL_FZ_EDITOR_SOCK`; UNIX SEQPACKET, protocollo "Pixel streams" di Noctalia: risponde a ogni REQUEST con un frame RGBA trasparente 640×360 (double buffer memfd via SCM_RIGHTS) — vedi §3.6 |
| Socket Umbriel | `$UMBRIEL_SOCKET` o `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock` | invariato, gestito dal daemon |

Layout built-in con id riservato (non riutilizzabili da layout custom): `rows-1`, `rows-2`, `rows-3`, `columns-1`, `columns-2`, `columns-3`, `grid-2x2`, `grid-3x3`, `priority-grid`, `focus`.

---

## 2. Diagramma dei componenti

```mermaid
flowchart LR
  subgraph Wayland["Sessione utente"]
    U["umbriel 1.1.0 (compositor)"]
    N["noctalia 5.8.0 (shell)"]
    P["plugin Luau umbriel-fz/zones<br/>entry: overlay + editor"]
  end
  D["umbriel-fz (daemon Rust)<br/>unico proprietario dello stato zone"]
  C["fzctl (CLI sottile)"]
  K["keybind Umbriel / hot corner"]
  COMP["companion editor (nel daemon)<br/>daemon/src/daemon/companion.rs"]

  K -->|"spawn fzctl snap --zone N"| C
  C <-->|"UNIX socket JSON-line<br/>req/resp con id"| D
  P <-->|"req/resp + eventi push<br/>(stesso socket del daemon)"| D
  D <-->|"UNIX socket JSON-line<br/>subscribe + action"| U
  P -->|"noctalia.umbriel.action()<br/>(in-process, senza subprocess)"| U
  N -->|"noctalia msg plugin umbriel-fz/zones:<entry> <target> <event> [payload]"| P
  D -->|"noctalia msg plugin ... (fallback per eventi)"| P
  COMP <-->|"SEQPACKET: frame RGBA trasparente<br/>(ui.pixelStream dell'editor)"| P
```

Versione ASCII:

```
 keybind/hot corner Umbriel
        │ spawn
        ▼
 ┌────────────┐   JSON-line    ┌──────────────────┐  JSON-line   ┌─────────────┐
 │   fzctl    │◄──────────────►│  umbriel-fz      │◄────────────►│   umbriel   │
 │  (CLI)     │  req/resp id   │  daemon (Rust)   │ subscribe +  │  compositor │
 └────────────┘                │  stato zone      │  action      └──────▲──────┘
                               └──────▲───────┬───┘                     │
                        eventi push   │       │ noctalia msg plugin     │ noctalia.umbriel.action()
                                      │       ▼                         │
                               ┌──────┴─────────────────────────────────┴──────┐
                               │ plugin Noctalia umbriel-fz/zones (Luau)       │
                               │  entry overlay (layer) + entry editor (layer) │
                               └───────────────────────────────────────────────┘
```

---

## 3. Responsabilità (e cosa NON fa ogni componente)

### 3.1 Daemon `umbriel-fz` (Rust)
**Fa:**
- Unica connessione persistente al socket Umbriel: una `subscribe` su `windows,workspaces,outputs` (snapshot throttlati 16 ms, **sostituire** lo stato locale, mai mergiare) + invio di azioni tipizzate `{"cmd":"action",...}`.
- Grid engine: calcola i rettangoli di zona in px logici dalla `usable_area` dell'output di destinazione (grid con rows/columns e pesi, canvas con zone libere), applica lo spacing (`around`/`between`).
- Converte le geometrie in `window-move-to top_left <dx> <dy>` + `window-set-primary/secondary-extent <frazione>` (gap #1/#2 di ipc-capabilities).
- Stato: finestra→zona, cursori di cycling, layout attivo per (output, workspace), regole app_id, history.
- Persistenza atomica dei 4 file JSON (write temp + `rename`).
- Verifica postuma: rilegge la geometria via `subscribe windows` e segnala i clamp da min/max hints.
- Serve CLI e plugin sullo stesso socket JSON-line (req/resp con `id` correlato + eventi push).

**NON fa:** rendering di UI (è il plugin), non interpreta i drag del puntatore (non esiste injection via IPC, gap #5), non sostituisce le azioni Umbriel che già esistono (focus, workspace, output), non fa da proxy per `noctalia.umbriel.action()` del plugin.

### 3.2 CLI `fzctl`
**Fa:** client sottile: apre il socket del daemon, invia una richiesta, stampa la risposta (testo o `--json`), esce con 0/1. Nessun calcolo di geometria, nessuno stato.
**NON fa:** non parla mai direttamente con Umbriel; non persiste nulla.

### 3.3 Plugin Noctalia `umbriel-fz/zones` (Luau)
**Fa:**
- `overlay`: layer-shell full-screen per-output che disegna le zone (theming via `noctalia.getColor(role)`), in modalità display (`click_through=true`) o editor (`click_through=false`).
- `editor`: surface interattiva con interazioni mouse stile FancyZones via `ui.pixelStream` (linea che segue il puntatore, click sinistro che seleziona la zona sotto il puntatore, Shift+click che taglia alla posizione, Ctrl+click che elimina la zona, drag dei divisori con soglia >8 px e posizionamento assoluto senza drift), più split da tastiera (`S`/`Shift+S`), merge/eliminazione (tasto `d` che prende la zona sotto il puntatore del mouse, o pulsante "×" su ogni zona, con reflow a griglia senza buchi). La toolbar è il primo figlio della column dell'editor (il pixelStream sta sotto, non la copre) e include un campo per il nome del layout. La superficie mouse è resa possibile dal companion del daemon (§3.6).
- Invia al daemon le richieste con stato (snap da click su zona, salvataggio editor, cambio layout) e riceve gli eventi push (vedi `docs/ipc-protocol.md`).
- Usa `noctalia.umbriel.action()` **solo** per azioni stateless di garanzia (es. `workspace-set-layout stacking` prima di uno snap su workspace tiled) o come fallback se il daemon non è raggiungibile.

**NON fa:** non possiede stato di zone (nessuna persistenza propria oltre alle settings del plugin), non calcola geometrie di snap (le riceve dal daemon), non gestisce history/regole.

### 3.4 Umbriel
Esecutore di geometrie: focus, move/extent frazionari, region stacking, workspace, output, keybind/hot corner. Nessun concetto di zona: tutto il resto è del daemon.

### 3.5 Noctalia shell
Host del plugin: fornisce le layer-shell, la palette, `noctalia.msg plugin` come canale daemon→plugin, `noctalia.umbriel.action()` come canale plugin→Umbriel.

### 3.6 Companion editor (dentro il daemon)
**Fa:** il modulo `daemon/src/daemon/companion.rs` è il "companion process"
che il protocollo `ui.pixelStream` di Noctalia richiede: il daemon resta in
ascolto su `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock` (override
`UMBRIEL_FZ_EDITOR_SOCK`) con un listener UNIX **SEQPACKET** e risponde a ogni
REQUEST con un frame RGBA **trasparente** 640×360 (double buffer memfd
sigillato, fd passato via SCM_RIGHTS). Così il controllo `ui.pixelStream`
dell'editor è invisibile ma attivo sopra le zone, ed è l'unico controllo delle
layer con coordinate del puntatore (`onPointerMove`/`onPointerDown`/
`onPointerUp`/`onRightClick`, x,y normalizzati 0..1): la linea che segue il
puntatore, il click che seleziona/taglia/elimina a seconda del modificatore
(Ctrl/Shift) e il drag dei divisori sono
disegnati/gestiti da `editor.luau` con i nodi `ui.*`. Il payload `editor.open`
include il campo `companionSocket` con il path del socket. Dipendenza:
`libc 0.2.191` in `Cargo.toml` (memfd_create, SCM_RIGHTS).
**NON fa:** non tocca lo stato zone né le azioni Umbriel; è solo il fornitore
di frame per la superficie mouse dell'editor.

---

## 4. Flussi principali

### (a) Snap zona via hotkey
1. Keybind Umbriel `"Mod+Shift+1" = { action = "spawn fzctl snap --zone 1" }` (o hot corner con `hot_corners.<angolo>.action = "spawn fzctl snap --zone 1"`).
2. `fzctl` si connette al socket del daemon e invia `{"id":1,"cmd":"snap","zone":"1"}`.
3. Il daemon risolve la finestra focus dal proprio stato `subscribe` (fallback query `focused-window`), verifica che sia floating: se no e il layout è tiling → `window-toggle-floating` e ritenta (gap #3/#10); se il workspace è tiled non-floating → `workspace-set-layout stacking` di garanzia (gap #11).
4. Calcolo geometria (§6) → sequenza `window-set-primary-extent f_w`, `window-set-secondary-extent f_h`, poi `window-move-to top_left dx dy` (resize prima di move, come da raccomandazione #4 di ipc-capabilities).
5. Verifica postuma via snapshot `windows` (tolleranza 8 px); aggiorna finestra→zona, persiste history (`app-zone-history.json`), risponde al client.

### (b) Multi-zona = bounding box minimo
`fzctl snap --zones 1,2,5` → il daemon unisce i rettangoli delle zone (min x, min y, max x+w, max y+h, **senza** spacing interno) e applica un solo `move-to` + extent sulla bbox. Nessuna primitiva multi-zona esiste in Umbriel: è logica pura del daemon.

### (c) Cycling PgUp/PgDn
Keybind → `spawn fzctl cycle-next` / `cycle-prev`. Il daemon mantiene per ogni finestra il cursor `{layoutId, zoneIndex}`: al ciclo applica la zona successiva dell'layout attivo (wrap). Se la finestra non ha cursor, parte da indice 0. Stato in memoria + `state.json`. Push evento `cycle.state` al plugin per OSD opzionale.

### (d) Cambio layout rapido con indicatore
`fzctl layout next|prev|apply <id>` → il daemon aggiorna il binding (output, workspace)→layout, persiste `applied-layouts.json`, e pusha `layout.changed {layoutId, layoutName, output}` al plugin. Il plugin mostra l'indicatore con `noctalia.osd.show` o `noctalia.notify`, con **debounce 300 ms** (cambi rapidi → mostra solo l'ultimo).

### (e) Editor zone
`fzctl editor open [--layout <id>]` → push `editor.open` al plugin (payload con `companionSocket`; payload vuoto = modalità nuovo layout, usata dal bottone **Nuovo layout** del pannello) → la entry `editor` mostra la surface interattiva (`click_through=false`, `keyboard="on_demand"`). Il `ui.pixelStream` dell'editor si appoggia al companion del daemon (§3.6): i frame trasparenti via SEQPACKET rendono il controllo invisibile ma attivo, e le callback con coordinate normalizzate 0..1 permettono le interazioni mouse reali — una linea verticale segue il puntatore (`onPointerMove`), il click sinistro normale seleziona la zona sotto il puntatore, Shift+click taglia alla posizione (`splitAtPoint`), Ctrl+click elimina la zona, `onPointerDown/Move/Up` tracciano il drag dei divisori (soglia >8 px, posizionamento assoluto senza drift; minimo zona 200×200 px rispettato con `clampRatioForMinSize`). L'utente può anche splittare da tastiera (`S`/`Shift+S`), merge/eliminare (tasto `d` che prende la zona sotto il puntatore del mouse, o pulsante "×" sulla zona; le zone rimanenti si ri-tesellano a griglia senza buchi). Al salvataggio il plugin invia `{"cmd":"editor.save","layout":{...},"name":"..."}` (il nome è quello digitato nel campo della toolbar); il daemon valida contro `schemas/custom-layouts.json`, persiste, applica il nuovo layout alla finestra focus e chiude l'editor. `editor.cancel` scarta.

### (f) Regole per app_id
Su ogni snapshot `windows`/`focused-window`, il daemon confronta `app_id` con le entry di `app-zone-history.json` marcate `autoApply=true`: applica il layout/zona salvato (snap automatico) e, se previsto, sposta la finestra sul workspace indicato (`window-move-to-workspace <name>`). Esempio: Vivaldi (`vivaldi-stable`) → layout `grid-2x2`, zona `1`, workspace `rec`. Le regole si gestiscono con `fzctl rules set/remove`.

### (g) Multi-monitor
Il daemon segue gli `outputs` via subscribe. Ogni binding di layout è per-output; la geometria si calcola sempre dalla `usable_area` dell'output di destinazione (mai dalla risoluzione grezza). Se la finestra focus è su un altro output: `window-move-to-output-next/previous` (o direzionali) verso l'output del binding, poi snap con le coordinate di quell'output. `[DA VERIFICARE]` la semantica dell'offset su output secondari (gap #12): test con due output prima del rilascio.

---

## 5. Strategia di stato

**In memoria (daemon):**
- Snapshot correnti di `windows`, `workspaces`, `outputs` (sostituzione integrale a ogni snapshot 16 ms, mai merge; debounce per azioni innescate da eventi).
- `windowZones: {windowId → {layoutId, zoneIndex}}` e cursori di cycling.
- Binding attivi (output, workspace) → layoutId (derivati da `applied-layouts.json` + default).
- Sessione editor in corso (layout bozza, finestra target).

**Su file (persistenza, scrittura atomica):** i 4 JSON di `~/.config/umbriel-fancy-zones/` + `state.json` in `~/.local/state/umbriel-fancy-zones/`.

**Sincronizzazione con gli snapshot 16 ms:** ogni snapshot sostituisce la famiglia corrispondente; le azioni scatenate da eventi (regole autoApply) sono debounced (finestra stabile per ≥2 snapshot consecutivi prima di applicare).

---

## 6. Calcolo geometria

Sia `U = (ux, uy, uw, uh)` la `usable_area` dell'output di destinazione (da `outputs`; nell'ambiente di riferimento `3440x1360+0+34`).

**Rettangoli di zona.** Per un grid R×C con pesi di riga/colonna e spacing `s_around`, `s_between` (px logici):
- `cellW = (uw − 2·s_around − (C−1)·s_between) / C`, `cellH = (uh − 2·s_around − (R−1)·s_between) / R` (con pesi: proporzione dei pesi sulla somma).
- Zona (i, j): `zx = ux + s_around + Σ( Largure previous ) + j·s_between`, analogamente `zy`. Per il canvas: le coordinate della zona sono frazioni di `U` (o px relativi all'output di riferimento se `unit="px"`).

**Conversione in azioni Umbriel** per zona `(zx, zy, zw, zh)`:
1. `window-set-primary-extent  clamp(zw / uw, 0.1, 1.0)`
2. `window-set-secondary-extent clamp(zh / uh, 0.1, 1.0)`
3. `window-move-to top_left (zx − ux) (zy − uy)`

Motivazioni: le frazioni sono relative alla usable area (gap #1); `top_left` con offset positivi è l'unica convenzione di anchor verificata (quelle di `right`/`bottom`/`center` sono `[DA VERIFICARE]`, gap #2) — si usa sempre `top_left`. Ordine resize→move perché il move clampa nella usable area e il resize può cambiare il bordo.

**Clamp min/max hints:** Umbriel applica i hints del client; il daemon rileva la divergenza nella verifica postuma (|Δ| > 8 px) e pusha `error {code:"clamp-hint"}` al plugin per notifica. Fallback: ritentare una volta con la geometria rilettta.

**Spacing:** non esiste gap nativo per floating (gap: tabella §8): il daemon lo incorpora nei rettangoli di zona prima della conversione (es. zona 50% con gap 8 px → frazione `(uw/2 − 8)/uw`).

---

## 7. Gestione errori Umbriel e fallback

| Errore / condizione | Trattamento |
|---|---|
| `{"err":"..."}` su `window-move-to` (finestra non floating) | `window-toggle-floating` e ritentare una volta; se ripete, `error` al client |
| Workspace in layout tiled | `workspace-set-layout stacking` di garanzia prima dello snap (osservare `layout_override`) |
| `{"err":"no focused window"}` | `error {code:"no-focused-window"}` → plugin mostra notifica |
| Anchor sconosciuto | impossibile per costruzione (solo `top_left`); bug interno → log |
| Clamp da min/max hints | verifica postuma → `error {code:"clamp-hint"}` con geometria effettiva |
| Socket Umbriel assente/chiuso | reconnect con backoff (100 ms, 500 ms, 1 s, max 5 s); le richieste dei client falliscono con `socket-unavailable` (nessuna coda) |
| Daemon non in esecuzione | `fzctl` esce 1 con messaggio; opzionale: `fzctl` tenta un auto-spawn del daemon una sola volta |
| Transport del plugin senza API socket Luau | `[DA VERIFICARE]`: fallback TCP localhost (porta in `$XDG_RUNTIME_DIR/umbriel-fz/port`) oppure mailbox su file; il plugin usa comunque `noctalia.umbriel.action()` per le azioni Umbriel |

---

## 8. Rischi aperti (ereditati da ipc-capabilities)

1. `[DA VERIFICARE]` convenzione offset anchor `right`/`bottom`/`center` → si usa solo `top_left`, rischio neutralizzato.
2. `[DA VERIFICARE]` semantica offset su output secondari (gap #12) → test a due output prima del rilascio.
3. `[DA VERIFICARE]` capacità del runtime Luau di aprire socket UNIX → fallback TCP/mailbox definito in §7.
4. Le frazioni extent sono soggette ai min/max hints: su app con hint stretti la zona effettiva divergerà da quella disegnata (notifica `clamp-hint`).
5. Il drag-to-snap FancyZones di finestre altrui non è realizzabile via IPC (gap #5): attivazione solo hotkey/hot corner/click sull'overlay. (Diverso: la superficie mouse *dell'editor* è ora possibile via `ui.pixelStream` + companion del daemon, §3.6.)
