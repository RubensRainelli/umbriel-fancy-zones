# Umbriel / Noctalia — Capacità IPC per "Noctalia-Umbriel FancyZones"

> Documento di ricerca — stato: **verificato live** sul sistema di riferimento salvo dove esplicitamente marked `[DA VERIFICARE]`.
> Data verifica: 2026-12-17. Ambiente: Arch/CachyOS, utente `rubens`.

---

## 1. Executive summary

- Umbriel 1.1.0 espone un socket UNIX locale (`$UMBRIEL_SOCKET`) con protocollo JSON line-based: query di stato (`windows`, `workspaces`, `outputs`, `layers`), azioni tipizzate (`window-move-to`, `window-set-region`, `workspace-set-layout`, …) e un event stream in push (`subscribe`) con snapshot throttlati a 16 ms.
- Lo snap in una zona è **fattibile via IPC** per finestre floating/stacking: `window-move-to <anchor> <x> <y>` (posizione, offset in px logici, clampata nella usable area) + `window-set-primary-extent` / `window-set-secondary-extent` (frazioni della usable area per larghezza/altezza). **Non esiste** un `window-set-size`/`window-set-position` assoluto in px: il daemon deve calcolare anchor+offset e frazioni dalla geometria della zona.
- Non esiste un concetto di "zone" in Umbriel: niente FancyZones nativo, niente grid engine, niente drag-to-snap via IPC (non c'è injection di puntatore). Tutto (layout, zoning, cycling, history) va costruito nel daemon.
- Il workspace stacking (`"rec"`) esiste ed è di prima classe: `layout.mode = "stacking"`, `window-set-region` per metà/quarti, finestre già floating. È il terreno ideale per lo snap.
- Noctalia 5.8.0 ha un sistema plugin in Luau con entry `[[layer]]`: **surface layer-shell possedute dal plugin** (overlay full-screen, `click_through`, per-output, tastiera), UI dichiarativa `ui.*` con controlli interattivi, palette di sistema via `noctalia.getColor(role)`, e `noctalia.umbriel.action()` che invia azioni Umbriel **in-process senza subprocess**. È la strada realistica per overlay e editor delle zone.
- Gap principali: sizing assoluto in px (solo frazioni), nessuna API per resize "assoluto" di finestre tiled (solo floating/stacking), nessun drag-to-zone, overlay/editor da costruire ex novo come plugin.

---

## 2. Ambiente verificato

| Elemento | Stato | Dettaglio |
|---|---|---|
| `umbriel` | ✅ verificato live | `umbriel 1.1.0 (v1.1.0)`, pacchetto `umbriel 1.1.0-1.1`, binario `/usr/bin/umbriel` |
| `noctalia` | ✅ verificato live | `noctalia v5.8.0`, pacchetto `noctalia 5.8.0-1.1`, binario `/usr/bin/noctalia` |
| Pacchetti correlati | ✅ verificato | `cachyos-niri-noctalia 1.4.0-1`, `noctalia-greeter 1.7.3-1.1`, `xdg-desktop-portal-umbriel 1.1.0-1.1` |
| Socket Umbriel | ✅ verificato live | `UMBRIEL_SOCKET=/run/user/1000/umbriel-wayland-0.sock`; testato con Python `AF_UNIX`: `{"cmd":"focused-window"}` → risposta JSON valida |
| Socket Noctalia | ✅ verificato | `/run/user/1000/noctalia-wayland-0.sock` presente; `noctalia msg status` risponde JSON |
| Desktop | ✅ verificato | `XDG_CURRENT_DESKTOP=umbriel`, `WAYLAND_DISPLAY=wayland-0` |
| Output attivo | ✅ verificato live | `DP-1` — Xiaomi Mi Monitor, 3440x1440 @ 144 Hz, scale 1.0, transform normal, **usable area 3440x1360+0+34** (barra Noctalia con exclusive zone 34 px in alto) |
| Workspace attivi | ✅ verificato live | `ws-2` nome `"rec"` layout `stacking` (named, persistent, focused); `ws-1` nome `"2"` layout `scrolling` |
| Config Umbriel | ✅ verificato | `~/.config/umbriel/config.toml` (25 KB); `umbriel config validate` → `config: ok`; `umbriel config schema` → 570 opzioni in 23 sezioni |
| Config Noctalia | ✅ verificato | `~/.config/noctalia/config.toml` (minimo: shell/location/weather/wallpaper/lockscreen) |
| Documentazione ufficiale | ✅ verificato online | https://docs.noctalia.dev/umbriel/ (IPC: /umbriel/ipc/, Actions: /umbriel/actions/, Window states: /umbriel/window-states/) e https://docs.noctalia.dev/noctalia/v5.8.0/ |
| Sorgenti | ✅ verificato online | https://github.com/noctalia-dev/umbriel (C++23, wlroots, fork di SceneFX `umbrielfx`); docs: https://github.com/noctalia-dev/noctalia-docs |
| FancyZones nativo | ✅ verificato (assenza) | `strings /usr/bin/umbriel` non contiene riferimenti a zone FancyZones-like; esistono solo `drop_zones`/`drop_zone_actions` per il layout stacking (drop pointer a 8 direzioni) |

Note: tutte le affermazioni di questa sezione sono verificate localmente salvo dove indicato. Le informazioni da documentazione online sono citate con URL nelle sezioni seguenti.

---

## 3. API Umbriel — Lettura stato

Tutte le query funzionano sia via CLI sia via socket JSON. Il socket accetta una riga JSON per richiesta e risponde `{"ok": ...}` o `{"err": "..."}`.

### 3.1 Protocollo socket (✅ verificato live con Python)

```python
import socket, os
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(os.environ["UMBRIEL_SOCKET"])   # fallback: $XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock
s.sendall(b'{"cmd":"windows"}\n')
print(s.recv(65536).decode())
```

Equivalente CLI: `umbriel windows --json` (✅ verificato: stampa un array JSON).

### 3.2 Query disponibili (✅ tutte verificate live)

| Query | CLI equivalente | Cosa restituisce |
|---|---|---|
| `{"cmd":"windows"}` | `umbriel windows --json` | Array di finestre (vedi 3.3) |
| `{"cmd":"focused-window"}` | `umbriel focused-window --json` | Entry della finestra focus (stesso shape di `windows`), oppure `{"err":"no focused window"}` |
| `{"cmd":"workspaces"}` | `umbriel workspaces --json` | Array di workspace (vedi 3.4) |
| `{"cmd":"outputs"}` | `umbriel outputs --json` | Array di output (vedi 3.5) |
| `{"cmd":"layers"}` | `umbriel layers --json` | Surface layer-shell: `layer`, `namespace`, `output`, `mapped`, `pid`, `keyboard_interactivity`, `focused`, `exclusive_zone`, `anchor`, `margin`, `x/y/w/h` |
| `{"cmd":"submap"}` | `umbriel submap --json` | Submap attivo |
| `{"cmd":"effects"}` | `umbriel effects --json` | Preset/pool effetti |
| `{"cmd":"global-shortcuts"}` | `umbriel global-shortcuts --json` | Shortcut approvati delle app |
| `{"cmd":"input-capture-permissions"}` | `umbriel input-capture-permissions --json` | Grant di cattura input |

### 3.3 Entry finestra (✅ verificato live — campi osservati)

```json
{"id":"dfb6d5b5...","app_id":"vivaldi-stable","title":"...","pid":8174,
 "x":868,"y":44,"w":1704,"h":1340,
 "output":"DP-1","workspace":"ws-2","scratchpad":"",
 "floating":true,"focused":true,"visible":true,"minimized":false,"minimizable":true,
 "fullscreen":false,"maximized":false,"maximized_to_edges":false,"pinned":false,
 "region":null,"column":0,"row":0,
 "tabbed":false,"tab_index":-1,"tab_hidden":false,
 "parent":"","urgent":false,"xwayland":false,"active":true,
 "border_effect":{...},"window_effect":{...}}
```

Note documentate (da https://docs.noctalia.dev/umbriel/ipc/):
- `id` è lo **window-id** da passare alle azioni (`--window <window-id>`).
- `region`: placement edge (`left|right|top|bottom|top_left|top_right|bottom_left|bottom_right`) o `null`.
- `column`/`row`: posizione nella striscia scrolling, `-1` per floating.
- Geometria: fuori da drag, `x/y` riportano i **target di layout**, non l'animazione in corso; le size seguono la geometria committed del client.
- Le finestre XWayland riportano il `_NET_WM_PID` o `-1`.

### 3.4 Entry workspace (✅ verificato live)

```json
{"id":"ws-2","name":"rec","index":1,"output":"DP-1","layout":"stacking",
 "active":true,"focused":true,"occupied":true,"window_count":4,
 "named":true,"persistent":true,"previous":false,"urgent":false,
 "focused_window":"dfb6d5b5...","layout_override":false,"home_output":null}
```

- `layout` ∈ `scrolling|dwindle|master|stacking`.
- Usare il boolean `named` (non il nome) per distinguere workspace esplicitamente nominati.
- `layout_override` è vero mentre un `workspace-set-layout` runtime sostituisce quello configurato.

### 3.5 Entry output (✅ verificato live)

```json
{"name":"DP-1","description":"Xiaomi Corporation Mi Monitor (DP-1)",
 "make":"Xiaomi Corporation","model":"Mi Monitor","serial":"","config_name":"...",
 "enabled":true,"powered":true,"focused":true,"active_workspace":"ws-2",
 "position":{"x":0,"y":0},"logical_size":{"width":3440,"height":1440},
 "usable_area":{"x":0,"y":34,"width":3440,"height":1360},
 "transform":"normal","scale":1.0,"adaptive_sync":false,"hdr_active":false,
 "direct_scanout":{...},"modes":[{"width":3440,"height":1440,"refresh_mhz":144000,"current":true,"preferred":false},...]}
```

- **`usable_area`** è la workarea utile: ciò che resta dopo gli exclusive zone dei layer-shell (la barra Noctalia) e gli struts di layout. È la riferimento per calcolare le zone.
- Un output disabilitato riporta `logical_size` e `usable_area` a zero.
- Non c'è un campo "orientamento" esplicito oltre a `transform` (`normal|90|180|270|flipped|...`); lo scale è `scale` (frazionario possibile).

### 3.6 Event stream `subscribe` (✅ verificato live)

```json
{"cmd":"subscribe","events":["windows","workspaces","outputs","layers"]}
```

- La connessione riceve prima lo **stato corrente** di ogni famiglia, poi uno **snapshot completo** a ogni cambiamento (non delta: sostituire lo stato locale, non mergiare).
- Famiglie: `theme`, `overview`, `keyboard_layout`, `windows`, `workspaces`, `submap`, `screencast`, `layers`, `outputs`.
- `windows`, `workspaces`, `layers`, `outputs`: al massimo **uno snapshot ogni 16 ms** (burst → salta stati intermedi, sempre l'ultimo).
- I move floating e i drag `xdg-toplevel-drag-v1` sono riportati **durante** il drag (`x/y` seguono il puntatore).
- Una famiglia sconosciuta → errore e chiusura della subscription.

Esempio verificato: `umbriel subscribe windows,workspaces,outputs` ha prodotto subito gli snapshot correnti e successivamente aggiornamenti live.

---

## 4. API Umbriel — Azioni di controllo

Sintassi CLI: `umbriel msg <action> [args...]`. Via socket: `{"cmd":"action","action":"<nome>","<campo>":<valore>,...}`. Risposta `{"ok":null}` o `{"err":"..."}`; `umbriel msg` su errore stampa su stderr ed esce con status 1.

### 4.1 Tabella azioni rilevanti per il progetto

| Azione | Sintassi esatta | Effetto | Limiti |
|---|---|---|---|
| `window-move-to` | `window-move-to <anchor> <x> <y> [--window <id>]` | Sposta una finestra **floating** a posizione ancorata; `x/y` offset in px logici con segno; anchor `right`/`bottom` misurano verso l'interno dagli bordi; risultato clampato nella usable area | Solo floating (in stacking tutte le finestre sono floating). Anchor validi (✅ verificati via completion): `top_left`, `top_right`, `top`, `bottom_left`, `bottom_right`, `bottom`, `left`, `right`, `center`. Anchor sconosciuto → `{"err":"unknown anchor \"...\""}` |
| `window-move-by` | `window-move-by <dx> <dy> [--window <id>]` | Sposta la floating di dx/dy px logici dalla posizione corrente, clampato nella usable area | Solo floating |
| `window-set-primary-extent` | `window-set-primary-extent <fraction>` | Imposta l'extent primario: floating → **larghezza** come frazione della usable area | Floating: frazione 0.1–1.0 della usable area; rispetta min/max size hints del client; niente effetto fullscreen |
| `window-set-secondary-extent` | `window-set-secondary-extent <fraction>` | Imposta l'extent secondario: floating → **altezza** come frazione della usable area | Idem |
| `window-modify-width-right` | `window-modify-width-right <delta>` | Ridimensiona la finestra/columna dal bordo destro di `delta` | Delta frazionario `-0.9..0.9`, clampato a `0.1..1.0` (o 4.0 per colonne scrolling) |
| `window-modify-width-left` | `window-modify-width-left <delta>` | Idem dal bordo sinistro | Idem |
| `window-modify-height-up` | `window-modify-height-up <delta>` | Ridimensiona dal bordo superiore | Idem |
| `window-modify-height-down` | `window-modify-height-down <delta>` | Ridimensiona dal bordo inferiore | Idem |
| `window-modify-primary-extent` | `window-modify-primary-extent <delta>` | Variazione frazionaria dell'extent primario | Delta `-0.9..0.9` |
| `window-modify-secondary-extent` | `window-modify-secondary-extent <delta>` | Variazione frazionaria dell'extent secondario | Idem |
| `window-set-region` | `window-set-region <left\|right\|top\|bottom\|top_left\|top_right\|bottom_left\|bottom_right>` | Piazza la finestra **stacking** in una metà o un quarto | Solo stacking (anche floating espliciti e scratchpad floating); rifiuta tiled, attached, fullscreen, pinned, regioni < min size del client; idempotente sulla regione corrente; `window-clear-region` ripristina |
| `window-clear-region` | `window-clear-region` | Ripristina posizione/size normali della finestra | No-op senza placement |
| `window-toggle-floating` | `window-toggle-floating [<id>]` | Float o tile | Richiede layout tiling; in stacking le finestre sono già floating e non possono essere tiled individualmente |
| `window-toggle-maximize` | `window-toggle-maximize` | Maximize (colonna full-width tiled; floating → usable area) | — |
| `window-toggle-maximize-to-edges` | `window-toggle-maximize-to-edges` | Maximize senza gap/struts/border | — |
| `window-toggle-fullscreen` | `window-toggle-fullscreen` | Fullscreen reale | — |
| `window-toggle-pinned` | `window-toggle-pinned` | Pin sopra le altre finestre dell'output | — |
| `window-focus` | `window-focus <window-id>` | Focus (rivela da scratchpad nascosto) | — |
| `window-focus-warp` | `window-focus-warp <window-id>` | Focus + warp del cursore | — |
| `window-focus-last` | `window-focus-last` | Focus della finestra precedentemente focusata | Utile per il ritorno dalla zona |
| `window-close` / `window-kill` | `window-close [<id>]` / `window-kill [<id>]` | Chiusi cortese / force | `kill` su Wayland nativo → SIGKILL al processo owner |
| `window-minimize` / `window-restore-minimized` | `window-minimize [<id>]` / `window-restore-minimized` | Minimizza/ripristina | Solo floating |
| `workspace-set-layout` | `workspace-set-layout <scrolling\|dwindle\|master\|stacking\|toggle [mode1 mode2 ...]>` | Imposta il layout del workspace attivo | `toggle` cicla le 4 modalità; `toggle m1 m2 ...` cicla solo le indicate (≥2) |
| `workspace-arrange` | `workspace-arrange <scrolling\|dwindle\|master>` | Layout temporaneo su finestre stacking | `stacking` non è template valido |
| `workspace-switch` | `workspace-switch <name> [--create] [--pull] \| --index <1-64> [--output <o>]` | Switch al workspace | Nome numerico puro è sempre nome, mai posizione |
| `window-move-to-workspace` | `window-move-to-workspace <name> [--create] \| --index <1-64> [--output <o>]` | Sposta la finestra focus | Varianti `-silent-*` senza switch; `column-move-to-workspace` per la colonna |
| `workspace-move-to-output` | `workspace-move-to-output <destination> [<name>\|--index N [--output <o>]]` | Sposta l'intero workspace su un output | `destination`: connettore, identità monitor, o `current` |
| `window-move-to-output-next` / `-previous` / direzionali | `window-move-to-output-<dir>` | Sposta la finestra su altro output | Le varianti direzionali non wrappeano; `next/previous` sì |
| `overview-open` / `overview-toggle` / `overview-close` | `overview-open [spread]` | Overview workspace o spread finestre | — |
| `output-create` / `output-destroy` | `output-create <name> [mode]` / `output-destroy <name>` | Output virtuale (es. `1920x1080@60`) | — |
| `config-reload` | `config-reload` | Ricarica il file config | — |
| `config set/get/unset` | `config set <key> <value>` / `config get <key>` / `config unset <key\|--all>` | Override runtime di una chiave config | Validi solo con compositor in esecuzione |
| `submap` | `submap <name>` / `submap reset` | Entra/esci da submap keybind | — |
| `zoom-in` / `zoom-out` / `zoom-reset` | — | Zoom dell'output sotto il puntatore | — |
| `spawn` / `spawn-floating` | `spawn <cmd...>` | Esegue comando con activation token | — |

### 4.2 Semantica degli anchor `window-move-to` (da documentazione, ✅ confermata via completion)

Da https://docs.noctalia.dev/umbriel/actions/: *"`window-move-to` only: an anchor from Float, size, and position and signed offsets in logical pixels. Right and bottom anchors measure inward from those edges; the result is kept inside the usable area."*

- Anchor: `top_left`, `top_right`, `top`, `bottom_left`, `bottom_right`, `bottom`, `left`, `right`, `center` (✅ verificati con `umbriel complete -- msg window-move-to <prefisso>`).
- `x`, `y`: offset in px logici con segno rispetto all'anchor. Per `right`/`bottom` la misura è verso l'interno dal bordo.
- Il risultato è sempre clampato dentro la usable area dell'output della finestra.
- `[DA VERIFICARE]`: la convenzione esatta dell'offset per anchor `right`/`bottom`/`center` (se `x` è la distanza del bordo sinistro della finestra dal bordo ancorato, o del bordo destro). Test consigliato: `umbriel msg window-move-to right 100 0 --window <id>` su una finestra nota e rileggere `x` via `subscribe windows`. La documentazione di riferimento è https://docs.noctalia.dev/umbriel/window-rules-placement/ (sezione "Float, size, and position").

### 4.3 Sizing assoluto: come ottenerlo (gap → workaround)

Umbriel **non ha** `window-set-size <w> <h>` in px né `window-set-position <x> <y>` assoluti. Per una zona di destinazione `(zx, zy, zw, zh)` in px logici sulla usable area `(ux, uy, uw, uh)`:

1. **Posizione**: `window-move-to top_left <zx-ux> <zy-uy>` (offset rispetto all'angolo in alto a sinistra della usable area). Per zone ancorate a destra/basso si possono usare `top_right`/`bottom_right` con offset negativi (convenzione da verificare, vedi 4.2).
2. **Dimensioni**: `window-set-primary-extent <zw/uw>` e `window-set-secondary-extent <zh/uh>` (frazioni della usable area). Attenzione: le frazioni sono relative alla usable area, non all'output completo, e sono soggette ai min/max size hints del client (una zona più stretta del minimo dell'app verrà clampata).
3. **Ordine consigliato**: prima il resize, poi il move (il move clampa nella usable area; il resize può cambiare il bordo e quindi la posizione effettiva). Verificare sperimentalmente l'ordine ottimale.
4. **Gap/spacing**: non esiste un gap nativo per floating; il daemon deve sottrarre il padding dalle coordinate della zona (es. zona al 50% con gap 8 px → larghezza frazione `(uw/2 - 8)/uw`).

---

## 5. Configurazione Umbriel

### 5.1 File e socket

- Config utente: `~/.config/umbriel/config.toml` (✅ verificato, 25 KB, commentato). Default di sistema: `/usr/share/umbriel/config.toml`.
- Live reload: le modifiche al file si applicano al salvataggio (documentazione: https://docs.noctalia.dev/umbriel/configuration/); in alternativa `umbriel msg config-reload`.
- Socket: `$UMBRIEL_SOCKET` se impostato, altrimenti `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock` (✅ verificato: `/run/user/1000/umbriel-wayland-0.sock`).

### 5.2 Validazione e schema (✅ verificato live)

```bash
umbriel config validate            # → "config: ok (/home/rubens/.config/umbriel/config.toml)"
umbriel config validate --json     # diagnostica in JSON
umbriel config schema              # → "570 options in 23 sections"
umbriel config schema --json       # descrizione completa di ogni chiave
```

Sezioni dello schema (✅): `animation`(72), `appearance`(47), `colors`(37), `drm`(2), `effects`(22), `environment`(1), `events`(2), `general`(11), `global_shortcuts`(1), `hot_corners`(12), `include`(2), `input`(93), `keybinds`(8), `layer_rule`(9), `layout`(34), `output`(23), `overview`(13), `scratchpad`(40), `screencast`(1), `security_context_rule`(3), `window_rule`(95), `workspace`(39), `workspaces`(3).

### 5.3 Chiavi rilevanti per il progetto

**Keybinds** (✅ verificato nella config utente):

```toml
[keybinds]
"Mod+Return" = { action = "spawn fish", repeat = false }
"Mod+Q" = { action = "window-close", repeat = false }
"Mod+2" = "workspace-switch rec"
"Mod+R" = "window-cycle-primary-extent"
"Mod+Minus" = "window-modify-primary-extent -0.02"
```

Forma: `" chord " = "azione"` oppure tabella `{ action, repeat, cooldown_ms, allow_when_locked, allow_when_inhibited, submap, release }`. Definire la tabella **sostituisce** l'intero set built-in. Sintassi chord: https://docs.noctalia.dev/umbriel/keybinds/.

**Workspace nominati** (✅ presente nella config utente):

```toml
[[workspace]]
name = "rec"
layout.mode = "stacking"
```

**Window rule** (✅ presenti nella config utente; 95 chiavi nello schema):

```toml
[[window_rule]]
match.app_id = "^vivaldi-stable$"
match.layout = "stacking"
```

Chiavi di placement rilevanti (✅ dallo schema): `default_position.anchor` / `.x` / `.y`, `default_floating_size.width` / `.height` (frazione) e `default_floating_size_px.width` / `.height` (px!), `default_floating`, `default_maximize`, `default_maximize_to_edges`, `default_fullscreen`, `default_pinned`, `default_scratchpad`, `default_output`, `default_workspace`, `default_focused`.

**Struts e gap** (✅ dallo schema):

```toml
[layout]
gap = 8                      # default 8 px tra tile
struts.top = 0               # int px; default 0 per tutti e 4 i lati
struts.bottom = 0
struts.left = 0
struts.right = 0
extent_presets = [0.3333, 0.5, 0.6667]   # preset per window-cycle-*-extent
```

Nota: la usable area osservata (3440x1360+0+34) deriva dall'**exclusive zone della barra Noctalia** (layer-shell), non dagli struts di layout. `umbriel outputs` riporta `usable_area` già al netto di entrambi.

**Output** (✅ dallo schema): `output.<name>.scale`, `.transform`, `.mode` (es. `3440x1440@144`), `.position` (int_array), `.workspaces` (`dynamic` o array), `.cyclic_workspaces`, `.min_workspaces`, `.workspace_axis`.

**Hot corners** (✅ dallo schema): `hot_corners.<angolo>.action` + `.enabled` + `.delay_ms` — utilizzabili per attivare lo snap dal bordo schermo.

---

## 6. Noctalia Shell — capacità di estensione

Versione verificata: **v5.8.0** (✅ `noctalia --version`). Documentazione: https://docs.noctalia.dev/noctalia/v5.8.0/

### 6.1 Plugin system (Luau)

- Un plugin è una directory con `plugin.toml` (manifest) + entry script Luau, ognuna in una VM isolata off-UI-thread con budget per chiamata. (✅ da https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/)
- Tipi di entry: **widget** (barra), **service**, **shortcut**, **launcher provider**, **desktop widget**, **panel**, **layer**.
- IPC verso i plugin: `noctalia msg plugin <author/plugin:entry> <target[:bar-name]> <event> [payload]` (✅ verificato in `noctalia msg --help`) — è il canale per cui il daemon Rust può pilotare l'overlay/editor.
- Versionamento API via `plugin_api` (es. le entry `[[layer]]` richiedono `plugin_api >= 36`).

### 6.2 `[[layer]]` — surface layer-shell del plugin (✅ documentato, la chiave per l'overlay)

Da https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/manifest/ (Layer entries) e entries (Layer surfaces):

```toml
[[layer]]
id = "zones"
entry = "zones.luau"
layer = "overlay"            # background|bottom|top|overlay
anchors = ["top","bottom","left","right"]
keyboard = "on_demand"       # none|on_demand|exclusive
click_through = true         # true → input region vuota, il puntatore passa sotto
output = "all"               # all|focused|<connettore>
visible = false              # shown on demand
```

- Una layer è **lazy**: non esiste finché non mostrata, con `visible = true` nel manifest o `noctalia.layer.show(id)` da qualsiasi entry dello stesso plugin.
- **Un runtime per output**: ogni output mostrato ha la propria surface e runtime; nascondendo si distruggono (lo stato non sopravvive a un hide). Output aggiunti dopo sono coperti automaticamente se `output = "all"`.
- Input: puntatore e tastiera guidano i controlli `ui.*` come in un panel; i tasti arrivano solo con focus (comportamento `on_demand` deciso dal compositor: Umbriel focusa la layer quando appare).
- **`ui.pixelStream` (plugin_api 40)**: è l'unico controllo delle layer con coordinate del puntatore — `onPointerMove`/`onPointerDown`/`onPointerUp`/`onRightClick` ricevono x,y normalizzati 0..1 sul frame. Richiede un "companion process" che gli forniscano i frame via socket UNIX SEQPACKET (protocollo "Pixel streams"): nel progetto il companion è il daemon stesso (`daemon/src/daemon/companion.rs`, socket `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock`, override `UMBRIEL_FZ_EDITOR_SOCK`), che risponde a ogni REQUEST con un frame RGBA trasparente 640×360 (double buffer memfd via SCM_RIGHTS) — il controllo resta invisibile ma attivo. Usato dall'editor per le interazioni mouse stile FancyZones (linea che segue il puntatore, click sinistro = seleziona la zona, Shift+click = taglia alla posizione, Ctrl+click = elimina la zona, drag divisori; `fit = "stretch"` per una mappatura lineare delle coordinate senza drift su ultrawide). Limite: i modificatori sono rilevabili solo via `onKeyEvent` del pixelStream (chord `"Ctrl+Control_L"`, `"Shift+Shift_L"` ecc.), e solo dopo che il pixelStream ha il focus (dal primo click in poi).
- Namespace surface fisso: `noctalia-plugin:<author>/<plugin>:<entry>` → matchabile con `layer_rule` di Umbriel.
- Runtime API (✅ documentata): `noctalia.layer.show(entryId)`, `noctalia.layer.hide(entryId)`, `noctalia.layer.configure(entryId, props)` (camelCase: `layer`, `anchors`, `width`, `height`, `margins`, `exclusiveZone`, `keyboard`, `clickThrough`, `output`; vale fino al reload del plugin).
- `exclusive_zone`: `-1` ignora le zone altrui, `0` non riserva, `n` riserva n px, `"auto"` riserva l'extent perpendicolare all'edge ancorato.

**Per il progetto**: l'overlay delle zone = plugin con `[[layer]]` `layer = "overlay"`, `click_through = true` in modalità display, `false` in modalità editor (per catturare drag/click). L'editor delle zone = pannello plugin (`panel.*` con `ui.input`, `ui.slider`, `ui.segmented`, `ui.colorPicker`, `ui.select`) oppure un'altra entry `[[layer]]` interattiva.

### 6.3 `noctalia.umbriel.action()` — IPC diretta verso Umbriel (✅ documentata)

Da https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/runtime-api/ (sezione Umbriel):

```lua
noctalia.umbriel.action({ action = "workspace-set-layout", layout = "dwindle" }, function(ok, err)
  if not ok then noctalia.notifyError("Layout change failed", err) end
end)
```

- Invia **una azione tipizzata** sul socket IPC di Umbriel **in-process**: nessun subprocess, non serve `umbriel` su PATH, argomenti come valori tipizzati.
- Ritorna `false` subito se non trova socket (`UMBRIEL_SOCKET` unset e `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock` assente); callback `ok/err` entro 2 s; al massimo 16 callback pending per runtime.
- Preferibile a `runAsync({ "umbriel", "msg", ... })`.

**Implicazione architetturale**: un plugin Noctalia può essere sia l'overlay sia l'esecutore delle azioni Umbriel; il daemon Rust resta comunque necessario per stato, zoning e persistenza, ma il plugin può snapmare finestre senza subprocess.

### 6.4 Altre capacità rilevanti

- `noctalia.outputs()` (✅ documentata): array `{ name, description, width, height, x, y, scale, focused }` in coordinate logiche; con `plugin_api >= 59` anche `pixelWidth`, `pixelHeight`, `scaleFactor`. `[[service]]` può definire `onOutputsChanged()`.
- `noctalia.getColor(role)` (✅ documentata, `plugin_api >= 31`): colore `#RRGGBB` della palette attiva per ruolo (`primary`, `surface`, `on_surface`, …) → l'overlay eredita il theming di sistema; i token ruolo con alpha (`primary/0.6`) seguono la palette live.
- `noctalia.getSetting(path)` / `getConfig(key)`: lettura config shell e settings del plugin.
- `noctalia.notify` / `notifyError` con bottoni (fino a 6 azioni), `noctalia.osd.show(icon, value)`: feedback utente.
- `noctalia msg status` (✅ verificato live): JSON minimo `{barVisible, panelOpen, activePanelId, locked}` — **non** contiene stato finestre; lo stato finestre viene solo da Umbriel.
- Hooks (✅ documentati): https://docs.noctalia.dev/noctalia/v5.8.0/automation/hooks/ — automazione event-driven (es. `started = "noctalia msg panel-toggle launcher"`).
- `noctalia msg panel-toggle <id> [context]`, `panel-open`, `panel-close`, `settings-open`, `window-switcher`, `workspace-switch <direction>`, `workspace-alert-*` (✅ verificato in `noctalia msg --help`).

---

## 7. Gap tecnici e workaround

| # | Gap | Workaround |
|---|---|---|
| 1 | **Nessun sizing assoluto in px**: solo `window-set-primary/secondary-extent <fraction>` (frazione della usable area) e `window-modify-* <delta>` | Il daemon calcola `fraction = px_zona / px_usable_area` da `outputs.usable_area`. Min/max size hints del client possono clampare: prevedere un fallback (es. snap alla dimensione minima dell'app) e rileggere la geometria via `subscribe windows` per confermare. |
| 2 | **Nessuna posizione assoluta in px**: `window-move-to <anchor> <x> <y>` è ancorato con offset | Usare `top_left` con offset `zx-ux, zy-uy` (la usable area ha origine in `usable_area.x/y`). Per zone a destra/basso valutare `top_right`/`bottom_right` con offset negativi — convenzione `[DA VERIFICARE]` sperimentalmente (vedi 4.2). |
| 3 | **Le azioni di move/size funzionano solo su floating**: in layout tiled (scrolling/dwindle/master) la finestra è gestita dal layout | Per lo snap: o il workspace è `stacking` (finestre già floating), o si esegue `window-toggle-floating` prima (richiede layout tiling) — in stacking `window-toggle-floating` non è necessario né possibile. In scrolling/dwindle/master lo snap arbitrale **non è possibile** senza cambiare layout: usare `window-set-region` (solo metà/quarti, stacking) o `workspace-set-layout stacking`. |
| 4 | **Nessun concetto di zona/grid**: niente FancyZones nativo, `drop_zones` sono solo drop pointer a 8 direzioni in stacking | Tutto il layout engine (grid + canvas, coordinate %, spacing) vive nel daemon Rust. Umbriel resta un "esecutore di geometrie". |
| 5 | **Nessun drag-to-snap via IPC**: non esiste injection di eventi puntatore (solo `swipe-test` harness-only) | Attivazione solo via hotkey (keybind Umbriel → `spawn <daemon> snap <zona>`) o hot corner (`hot_corners.*.action`). Il drag FancyZones-style di finestre altrui non è realizzabile via IPC; alternativa: l'overlay plugin con `click_through = false` può catturare il puntatore ma non trascinare finestre altrui. Nota: la superficie mouse *dell'editor* invece è possibile — `ui.pixelStream` (plugin_api 40) espone le coordinate del puntatore alle layer, con un companion process che fornisce frame trasparenti via SEQPACKET (vedi §6.2). |
| 6 | **Cycling PgUp/PgDn delle zone**: nessuna primitiva | State machine nel daemon: keybind → `spawn umbriel-fz cycle-next` → il daemon applica la zona successiva alla finestra focus. Il daemon conosce la finestra focus via `subscribe windows` / `focused-window`. |
| 7 | **App-zone history**: nessun supporto dal compositor | Persistenza nel daemon (es. `~/.local/state/umbriel-fancy-zones/state.json`), keyed da `app_id` (dalle entry `windows`). |
| 8 | **Overlay/editor**: Umbriel non ha API di overlay; Noctalia non ha un editor di zone pronto | Overlay: plugin Noctalia con `[[layer]]` (vedi 6.2). Alternativa se l'API plugin risultasse insufficiente: client layer-shell standalone in Rust (wlr-layer-shell) — `[DA VERIFICARE]` la fattibilità pratica, non testata. Editor: panel plugin con controlli `ui.*` (input, slider, segmented, colorPicker) oppure desktop widget. |
| 9 | **Event stream throttled a 16 ms e snapshot-only** | Non mergiare incrementi: sostituire lo stato locale a ogni snapshot; debounce per azioni innescate da eventi. |
| 10 | **`window-move-to` rifiuta finestre non floating con errore testuale** | Gestire `{"err": ...}` (exit 1 da `umbriel msg`): in caso di errore, tentare `window-toggle-floating` e ritentare, oppure segnalare all'utente. |
| 11 | **Workspace stacking "rec"**: funziona, ma `window-set-region` copre solo metà/quarti e `workspace-set-layout` è per-workspace attivo | Per zone arbitrarie su "rec": usare `window-move-to` + extent fractions (le finestre di stacking sono floating). `workspace-set-layout stacking` come garanzia prima dello snap; `layout_override` segnala l'override runtime. |
| 12 | **Multi-monitor**: `window-move-to` clampa nella usable area dell'output della finestra; non c'è un `window-move-to-output <output> <x> <y>` | Sequenza: `window-move-to-output-<dir>` (o `window-move-to-output-next/previous`) per spostare la finestra sull'output giusto, poi `window-move-to` con le coordinate relative alla usable area di quell'output (rileggere `outputs` per la usable area di destinazione). `[DA VERIFICARE]` se l'offset è relativo alla usable area dell'output di destinazione o alla posizione globale — test con due output. |

---

## 8. Matrice capacità → requisito FancyZones

| Requisito | Azione/Meccanismo | Fattibilità |
|---|---|---|
| Snap singola zona | `window-move-to top_left <dx> <dy>` + `window-set-primary-extent <f>` + `window-set-secondary-extent <f>` su finestra floating/stacking | ✅ diretto (con calcolo daemon di anchor/offset e frazioni) |
| Multi-zona bounding box | Unione delle zone → un solo `window-move-to` + extent sulla bbox | ✅ diretto (logica daemon; nessuna primitiva multi-zona) |
| Cycling zone PgUp/PgDn | Keybind Umbriel → `spawn <daemon> cycle` → stato nel daemon | ⚠️ workaround (state machine daemon; nessuna primitiva di cycling zone) |
| Overlay visuale zone | Plugin Noctalia `[[layer]]` (`layer="overlay"`, `click_through=true`, per-output) | ✅ diretto (via plugin API; in alternativa client layer-shell standalone `[DA VERIFICARE]`) |
| Editor zone | Panel plugin Noctalia (`ui.input`, `ui.slider`, `ui.segmented`, `ui.colorPicker`) o layer interattivo | ⚠️ workaround (da costruire come plugin; nessun editor nativo) |
| Hotkey layout switch | `[keybinds]` Umbriel con azioni `workspace-set-layout` / `spawn <daemon>`; oppure shortcut entry di plugin Noctalia | ✅ diretto (bind statici in config; per bind dinamici: riscrivere config + `config-reload`, o plugin shortcut) |
| App-zone history | Persistenza daemon su file, keyed da `app_id` | ⚠️ workaround (nessun supporto compositor; semplice stato del daemon) |
| Multi-monitor | `usable_area` per output da `outputs`; `window-move-to-output-*`; `workspace-move-to-output` | ✅ diretto (con verifica della semantica offset su output secondari `[DA VERIFICARE]`) |
| Workspace stacking "rec" | `[[workspace]] name="rec" layout.mode="stacking"` (✅ già configurato); `window-set-region` per metà/quarti; move+extent per zone arbitrarie | ✅ diretto |
| Drag-to-snap (Shift+drag FancyZones) | Nessuna injection puntatore via IPC | ❌ non possibile via IPC per finestre altrui (solo hotkey/hot corner; il drag nativo di Umbriel sposta floating ma non ha drop-zone custom). Per l'editor: ✅ mouse reale via `ui.pixelStream` + companion (vedi §6.2) |
| Resize assoluto px | `window-set-*-extent <fraction>` della usable area | ⚠️ workaround (frazioni + clamp dei min/max hints del client) |
| Spacing/gap tra zone | Calcolo daemon (sottrazione padding dalle coordinate) | ⚠️ workaround (`layout.gap` vale per tile, non per floating) |
| Feedback utente (OSD/notifiche) | `noctalia msg osd-show`, `noctalia msg notification-show`, o `noctalia.notify` da plugin | ✅ diretto |

---

## 9. Raccomandazioni architetturali

1. **Daemon Rust = unico proprietario dello stato zone**: layout (grid/canvas, coordinate % o px, spacing), history app→zona, finestra-zona corrente. Umbriel non ha memoria di zone: tutto qui.
2. **Connessione socket persistente, non subprocess per azione**: il daemon apre una connessione UNIX a `$UMBRIEL_SOCKET` (fallback `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock`), invia azioni tipizzate `{"cmd":"action",...}` e mantiene una `subscribe` su `windows,workspaces,outputs` per lo stato. Evita il costo di spawn e ottiene gli eventi push (ricorda: snapshot throttled 16 ms, mai delta).
3. **Calcolo geometria in px logici dalla `usable_area`** dell'output di destinazione (da `outputs`), mai dalla risoluzione grezza: la barra Noctalia occupa 34 px in alto nell'ambiente di riferimento. Convertire in anchor+offset per `window-move-to` e in frazioni per `window-set-*-extent`; prevedere clamp dei min/max hints e verifica postuma via `subscribe windows`.
4. **Ordine delle operazioni di snap**: prima `window-set-primary/secondary-extent`, poi `window-move-to` (il move clampa nella usable area; il resize può spostare il bordo). Validare sperimentalmente e, se serve, ritentare con geometria rilettta.
5. **Overlay come plugin Noctalia `[[layer]]`**: `layer="overlay"`, `click_through=true` in display, `false` in editor; `output="all"` per multi-monitor; theming gratis con `noctalia.getColor(role)` e token con alpha. Il namespace `noctalia-plugin:<author>/<plugin>:<entry>` è matchabile da `layer_rule` di Umbriel per comportamento speciale (es. escluderlo dagli exclusive zone).
6. **Il plugin può snapmare da solo**: `noctalia.umbriel.action()` invia azioni Umbriel in-process senza subprocess — usarlo per le azioni dal plugin (es. drag su una zona dell'overlay), mantenendo il daemon per stato/persistenza e per le azioni da keybind.
7. **Hotkey**: bind statici in `~/.config/umbriel/config.toml` che invocano `spawn umbriel-fz <comando>` (il daemon espone una CLI corta); per il layout switching usare direttamente le azioni Umbriel (`workspace-set-layout`, `window-set-region`). Bind dinamici: riscrivere la config + `umbriel msg config-reload`, oppure entry `shortcut` di un plugin Noctalia.
8. **Workspace stacking come terreno di snap**: garantire `layout.mode = "stacking"` sul workspace target (`workspace-set-layout stacking`, osservando `layout_override`) prima dello snap; su "rec" (✅ già configurato) le finestre sono già floating. In layout tiled lo snap arbitrale non è possibile: o si cambia layout o si usa `window-set-region` (metà/quarti).
9. **Gestione errori**: ogni azione può rispondere `{"err": ...}` (exit 1 da `umbriel msg`); i focus direzionali rispondono `"no focusable window in that direction"` ai bordi. Il daemon deve trattare gli errori come segnali di stato (es. finestra non floating → `window-toggle-floating` e ritentare) e non come crash.
10. **Delegare a Umbriel solo ciò che sa fare**: focus, workspace, output, extent frazionari, region stacking, overview, scratchpad. Non delegare: zoning, grid, history, cycling, overlay, editor — sono del daemon/plugin.

---

## Fonti

- Documentazione Umbriel (verificata online): https://docs.noctalia.dev/umbriel/ — in particolare [IPC](https://docs.noctalia.dev/umbriel/ipc/), [Actions](https://docs.noctalia.dev/umbriel/actions/), [Window sizing and states](https://docs.noctalia.dev/umbriel/window-states/), [Configuration](https://docs.noctalia.dev/umbriel/configuration/), [Keybinds](https://docs.noctalia.dev/umbriel/keybinds/).
- Documentazione Noctalia v5.8.0 (verificata online): https://docs.noctalia.dev/noctalia/v5.8.0/ — in particolare [Plugin Development](https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/), [Declarative UI](https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/declarative-ui/), [Runtime API](https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/runtime-api/), [Manifest](https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/manifest/), [IPC](https://docs.noctalia.dev/noctalia/v5.8.0/ipc/).
- Sorgenti: https://github.com/noctalia-dev/umbriel (C++23/wlroots), https://github.com/noctalia-dev/noctalia, https://github.com/noctalia-dev/noctalia-docs.
- Verifica live: binari, socket, query, completion, config schema/validate eseguiti su questa macchina il 2026-12-17.
