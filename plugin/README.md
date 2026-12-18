# Plugin Noctalia `umbriel-fz/zones` — overlay e editor delle zone

[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](../LICENSE)

**Pagina / repository:** <https://github.com/RubensRainelli/umbriel-fancy-zones>

> **Licenza:** questo plugin è distribuito sotto la
> [Personal and Educational Free License (PEFL) v1.0](https://github.com/RubensRainelli/pefl-license-spec)
> — uso gratuito per uso personale, educativo e no-profit; l'uso corporate/aziendale
> richiede autorizzazione scritta e pagamento di un fee all'autore (Rubens Rainelli).
> Il testo completo è nel file `LICENSE` alla radice del repository; il manifest
> dichiara `license = "LicenseRef-PEFL-1.0"` (identificatore SPDX custom, PEFL non
> è una licenza OSI).

> Nota: il manifest di Noctalia v5.8.0 **non supporta campi dedicati per
> link/repository/homepage** (verificato sulla doc ufficiale e nelle stringhe
> del binario `/usr/bin/noctalia`): il link alla pagina del plugin è quindi
> dichiarato qui, nel README, che è ciò che la pagina del plugin nello store
> Noctalia renderizza. La voce **impostazioni** del plugin esiste invece
> perché il manifest dichiara uno schema `[[setting]]` (vedi sotto).

Plugin Noctalia (Luau) per **Noctalia-Umbriel FancyZones**: mostra le zone del
daemon `umbriel-fz` come overlay layer-shell e fornisce un editor interattivo
per creare layout custom. Funziona con **Noctalia 5.8.0** (`plugin_api = 61`,
supporto fino a 63) su **Umbriel 1.1.0** (Arch/CachyOS).

## File

| File | Ruolo |
|---|---|
| `plugin.toml` | Manifest: 2 entry `[[layer]]` (`overlay`, `editor`, entrambe lazy) + 1 entry `[[service]]` (`bridge`, sempre viva) + 1 entry `[[widget]]` (`zones`) + 1 entry `[[panel]]` (`zones-panel`) + schema `[[setting]]` |
| `bridge.luau` | Service persistente: riceve gli eventi push del daemon, mostra/nasconde le layer, inoltra i payload via `noctalia.state`, debounce OSD `layout.changed`, polling fallback della mailbox |
| `overlay.luau` | Layer overlay: disegna le zone (px logici) con `layer.render(ui.*)`, theming live via `noctalia.getColor`, click→snap in modalità editor |
| `editor.luau` | Layer editor interattivo: interazioni mouse stile FancyZones via `ui.pixelStream` (linea che segue il puntatore, click sinistro = seleziona zona, Shift+click = taglia, Ctrl+click = elimina, drag divisori con posizionamento assoluto), split/merge, key sink tastiera (nodo nascosto 1×1 fuori dalla toolbar), toolbar come primo figlio della column (il pixelStream sta sotto, non la copre) con campo `ui.input` per il nome del layout (incluso in `editor.save`), salva/cancella il layout |
| `widget.luau` | Widget bar: glyph statica `layout` (Tabler), al click apre il pannello `zones-panel` con `noctalia.togglePanel` |
| `panel.luau` | Pannello di controllo: layout del workspace attuale, preset di default, modalità workspace (`noctalia.umbriel.action`), editor visuale; bottone **Nuovo layout** nel footer (nascosto se il layout attivo è già `custom`) e right-click su layout personalizzato → menu contestuale (Modifica; Elimina disabilitato) |
| `transport.luau` | Modulo condiviso: trasporto plugin→daemon tramite **mailbox su file** (vedi sotto) |
| `translations/en.json`, `translations/it.json` | Etichelle/descrizioni delle impostazioni (chiavi di traduzione obbligatorie per lo schema `[[setting]]`) |

## Installazione

Copia l'intera directory in `~/.local/share/noctalia/plugins/`:

```bash
mkdir -p ~/.local/share/noctalia/plugins/umbriel-fz-zones
cp plugin.toml bridge.luau overlay.luau editor.luau transport.luau \
   widget.luau panel.luau translations/en.json translations/it.json \
   ~/.local/share/noctalia/plugins/umbriel-fz-zones/
```

Poi abilita il plugin da Noctalia (`noctalia msg plugins enable umbriel-fz/zones`
oppure dall'interfaccia di Noctalia). L'installazione completa del progetto
(daemon + plugin + config) è in `integration/install.sh` e
`integration/README.md`.

> **Nota sul reload:** le modifiche ai file `.luau` hot-reloadano da sole
> (file-watcher di Noctalia); le modifiche al **manifest** (`plugin.toml`)
> richiedono un reload della config: `noctalia msg config-reload` (meccanismo
> documentato: "manifest changes are picked up on the next config reload").
> In alternativa `noctalia msg plugins disable umbriel-fz/zones` +
> `noctalia msg plugins enable umbriel-fz/zones`.

### Aggiungere la widget alla barra

La entry `[[widget]]` dichiara la widget, ma il posizionamento nella barra
spetta alla configurazione utente (il manifest non può farlo). Aggiungi in
`~/.config/noctalia/settings.toml` (o via Settings → Bar → Add Widget):

```toml
[widget.zones]
type = "umbriel-fz/zones:zones"

[bar.default]
end = [ "network_rx", "volume", "zones" ]   # aggiungi "zones" alla lista
```

Senza questa voce la widget non compare nella barra (il pannello resta
comunque apribile con `noctalia msg panel-toggle umbriel-fz/zones:zones-panel`).

### Requisiti

- **Noctalia 5.8.0** in esecuzione (il plugin usa API fino al livello 61,
  disponibile da 5.8.0; su versioni precedenti il plugin viene rifiutato).
- **Daemon `umbriel-fz` in esecuzione** (`fzctl ping` → `pong`): il plugin è
  il "braccio UI" del daemon, non funziona in isolamento. Senza daemon:
  l'overlay non riceve eventi (nessuna layer appare), l'editor non si apre,
  le richieste snap/save restano in attesa in mailbox fino al timeout (2 s).
- **Umbriel 1.1.0** (sessione Wayland) per le azioni di snap eseguite dal
  daemon.

## Architettura

### Flusso eventi (daemon → plugin)

Il daemon pilota il plugin con la CLI Noctalia:

```bash
noctalia msg plugin umbriel-fz/zones:bridge all <event> '<payload-json>'
```

Eventi gestiti (contratto in `docs/ipc-protocol.md` §4): `overlay.show`,
`overlay.hide`, `layout.changed`, `editor.open`, `editor.closed`,
`cycle.state`, `error`. Il target `all` è obbligatorio per le entry
singleton come `[[service]]`.

### Perché esiste il service `bridge` (workaround #1)

Una `[[layer]]` con `visible = false` è **lazy**: non ha runtime finché non
viene mostrata, quindi **non può ricevere eventi IPC** (`noctalia msg plugin`
raggiunge solo le istanze vive) né pollare la mailbox. Un `[[service]]` è
invece sempre vivo. Il `bridge`:

1. riceve gli eventi via `onIpc` (e, come fallback, pollando
   `mailbox/evt-*.json`);
2. chiama `noctalia.layer.show/hide` per le layer `overlay`/`editor`;
3. inoltra i payload alle layer tramite `noctalia.state.set(key, payload)`
   (canale in-memory condiviso tra le entry dello stesso plugin); le layer,
   alla nascita del loro runtime, leggono lo stato con `noctalia.state.get`
   e si aggiornano con `noctalia.state.watch`.

### Flusso richieste (plugin → daemon): mailbox su file (workaround #2)

Il runtime Luau di Noctalia 5.8.0 **non espone alcuna API socket** (né UNIX né
TCP): le uniche capacità di I/O sono filesystem, subprocess, HTTP e
`noctalia.umbriel.action()`. Il transport primario previsto da
`docs/ipc-protocol.md` §7 (socket UNIX) e il Fallback A (TCP localhost) sono
quindi impossibili dal lato plugin: resta il **Fallback B, mailbox su file**.

Formato esatto (il daemon deve allinearsi):

```
Directory: $XDG_RUNTIME_DIR/umbriel-fz/mailbox/
  (override: env UMBRIEL_FZ_MAILBOX; se XDG_RUNTIME_DIR manca: /tmp/umbriel-fz/mailbox)

Plugin → daemon (richiesta):
  req-<id>.json   {"id":<id>,"cmd":"<cmd>", ...campi del payload fusi in alto}
  Scrittura atomica: req-<id>.json.tmp + renameFile (mai overwrite in-place).
  Esempio: {"id":1,"cmd":"snap","zone":"1"}
         {"id":2,"cmd":"editor.save","layout":{...},"name":"<nome digitato>"}

Daemon → plugin (risposta):
  resp-<id>.json  {"id":<id>,"ok":{...}}  oppure  {"id":<id>,"err":"...","code":"..."}
  Il plugin polla la directory (listDir) ogni ~100 ms e smista alle callback
  pending; timeout a 2000 ms (allineato a noctalia.umbriel.action()).

Daemon → plugin (eventi push, fallback):
  evt-<n>.json    {"event":"<nome>","payload":{...}}
  Canale PRIMARIO però è `noctalia msg plugin` (vedi sopra); il bridge polla
  evt-*.json solo se il daemon non può invocare la CLI.
```

Comandi `cmd` usati dal plugin: `snap`, `overlay.hide`, `editor.save`,
`editor.cancel`, `editor.open`, `layout.list`, `layout.apply`, `status`
(il pannello li usa per layout/default/stato; gli altri comandi §5 di
`docs/ipc-protocol.md` — `cycle.*`, `rules.*`, `history.*`, `hotkeys.*` —
restano per `fzctl`).

Limiti noti del transport: latenza ~100 ms (polling); nessun exactly-once (se
il plugin muore tra write e rename la richiesta non arriva); il click su una
zona dell'overlay in modalità editor è fire-and-forget (scrive `snap` +
`overlay.hide` e nasconde subito la layer: la risposta non è necessaria).

### Perché `plugin_api = 61`

Capacità usate e livelli minimi richiesti (da
https://docs.noctalia.dev/noctalia/v5.8.0/plugins/development/plugin-api/):

| Capacità | Livello |
|---|---|
| `require("./transport.luau")` (moduli `.luau` relativi) | 22 |
| `noctalia.getColor(role)` (theming live) | 31 |
| `[[layer]]` + `noctalia.layer.show/hide/configure` + `layer.render` | 36 |
| `noctalia.osd.show(icon, value)` | 39 |
| `translateX`/`translateY` sui nodi `ui.*` (posizionamento assoluto) | 52 |
| `noctalia.openSettings()` (pulsante "Impostazioni" del pannello) | 15 |
| `height = "content"` + `max_height` sull'entry `[[panel]]` | 42 |
| `noctalia.umbriel.action(request, cb)` (modalità workspace) | 45 |
| `ui.segmented` (selettore modalità workspace) | 60 |
| `ui.pixelStream` (superficie mouse dell'editor: coordinate puntatore 0..1) | 40 |

Il minimo tecnico sarebbe 52; **61** è il livello più recente introdotto in
Noctalia 5.8.0 (`selectAll` su `ui.input`) ed è compatibile con 5.8.0 (supporta
3..63). Nota: `focus`/`frameVisible` su `ui.input` (il key sink tastiera
dell'editor) sono API base/27, non richiedono il livello 61.
La widget bar e il pannello non alzano il livello: usano solo API ≤ 61
(`ui.segmented` richiede 60, coperto).

### Widget bar e pannello di controllo

**Widget** (`widget.luau`, entry `[[widget]] id = "zones"`): glyph statica
`layout` (nome Tabler valido, verificato in
`/usr/share/noctalia/assets/fonts/tabler.json`) con tooltip; al click chiama
`noctalia.togglePanel("umbriel-fz/zones:zones-panel")`. Il widget non possiede
stato: nessuna richiesta al daemon, nessuna variabile persistente.

**Pannello** (`panel.luau`, entry `[[panel]] id = "zones-panel"`,
`width = 420`, `height = "content"`, `max_height = 680`, attached + open near
click). Azioni:

| Azione | Meccanismo | Note |
|---|---|---|
| Layout del workspace attuale | daemon `layout.apply {layoutId, output, workspace}` (output/workspace della finestra focus letti da `status`) | binding per-workspace |
| Preset di default | daemon `layout.apply {layoutId}` (senza output/workspace) | **GAP:** il daemon non ha un comando per `defaultLayoutId`; il binding globale (null, null) è l'equivalente funzionale (ha priorità su `defaultLayoutId` nella risoluzione) |
| Modalità workspace | `noctalia.umbriel.action({action = "workspace-set-layout", layout = "<mode>"}, cb)` | stacking / scrolling / dwindle / master via `ui.segmented` |
| Editor visuale | daemon `editor.open` | apre la layer editor gestita dal bridge |

Il pannello rilegge `layout.list` + `status` dal daemon a ogni apertura
(cache effimera, mai fonte di verità); i pulsanti layout mostrano `selected`
solo in feedback visivo dello stato attivo riportato dal daemon.

Il footer (bottoni **Nuovo layout**, **Editor visuale**, refresh e settings) è
un nodo fratello dello scroll in una column root
(`{ ui.scroll({flexGrow=1}, children), footer }`), quindi resta sempre visibile
in fondo al pannello anche con molti layout; i bottoni refresh/settings sono
solo glyph (senza testo) per stare in 420 px di larghezza.

**Impostazioni** (`[[setting]] osd_on_layout_change`, bool, default `true`):
fa esistere la voce impostazioni del plugin (Settings → Plugins, ingranaggio
sulla riga del plugin; il pulsante "Impostazioni" del pannello usa
`noctalia.openSettings()`). Se `false`, il bridge non mostra l'OSD al cambio
layout. Le etichette sono chiavi di traduzione in `translations/*.json`
(requisito del manifest per gli schema `[[setting]]`).

### Workaround UI documentati

- **Key sink tastiera dell'editor**: le `[[layer]]` ricevono i tasti solo
  tramite i controlli focusati (non esiste `onKey` globale per le layer: è
  solo dei `[[panel]]` con `capture_keys` — tabella lifecycle della doc
  entries). L'editor usa un `ui.input` con `focus = true` e
  `frameVisible = false`, ma come **nodo nascosto 1×1 posto fuori dalla
  toolbar** (dentro la riga, causava il troncamento a destra dopo
  "Cancel"): cattura i tasti stampabili (`s` split H, `S` split V,
  `d` delete con reflow, `m` merge). A ogni tasto l'input viene ricreato con
  una `key` nuova così non accumula testo e ri-cattura il focus (pattern
  documentato: il focus si prende una sola volta, alla creazione, e serve
  una key nuova per rifocalizzare). Le frecce non sono stampabili: il
  divisore si muove con lo `ui.slider` e i pulsanti −/+ della toolbar.
  **Esc**: ora funziona — il pixelStream dichiara `onTextInput`/`onKeyEvent`,
  quindi diventa focusabile col click sinistro e mantiene il focus; la chord
  `"Escape"` con `pressed="true"` arriva all'editor che chiama `cancel()`.
  Limite: serve un primo click sulla superficie del pixelStream per darle il
  focus tastiera (prima di quel click Esc non ha destinazione).
- **Delete senza buchi**: dopo una cancellazione le zone rimanenti vengono
  ri-tesellate a griglia (`reflowZones` in `editor.luau`: 1-2 zone → una
  riga; altrimenti `rows = ceil(sqrt(n))`, ogni riga tesa su tutta la
  larghezza), così non esiste mai un'area senza zone.
- **Interazioni mouse reali dell'editor** (`ui.pixelStream`, plugin_api 40):
  è l'unico controllo delle layer con coordinate del puntatore
  (`onPointerMove`/`onPointerDown`/`onPointerUp`/`onRightClick` con x,y
  normalizzati 0..1). Il "companion process" richiesto dal protocollo è il
  daemon Rust stesso (`daemon/src/daemon/companion.rs`): listener SEQPACKET su
  `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock` (override `UMBRIEL_FZ_EDITOR_SOCK`)
  che risponde a ogni REQUEST con un frame RGBA trasparente 640×360 (double
  buffer memfd via SCM_RIGHTS), così il controllo è invisibile ma attivo sopra
  le zone. Il pixelStream usa `fit = "stretch"`: il frame riempie tutto il
  nodo, quindi x/y 0..1 corrispondono linearmente a 0..larghezza/altezza del
  layer (con `fit = "contain"` il frame veniva letterboxato e su ultrawide la
  linea driftava verso i lati). Con questo: una linea verticale segue il
  puntatore; **click sinistro normale** seleziona la zona sotto il puntatore
  (e i divisori da spostare con long-press/drag), **Shift+click** taglia alla
  posizione (`splitAtPoint`), **Ctrl+click** elimina la zona sotto il
  puntatore; i modificatori sono tracciati via `onKeyEvent` del pixelStream
  (chord `"Ctrl+Control_L"`, `"Shift+Shift_L"` ecc.) e arrivano solo dopo che
  il pixelStream ha il focus (dal primo click in poi: il primissimo
  Ctrl+click agisce da click normale). `onPointerDown/Move/Up` tracciano il
  drag dei divisori con **posizionamento assoluto** (`_fzPointerDown`
  cattura `grabOffset`; `_fzPointerMove` calcola
  `target = (fx - grabOffset - boxX)/boxW` e chiama `applyDividerRatio`: la
  posizione è funzione pura della posizione del puntatore, quindi niente
  drift da clamp o eventi persi; soglia >8 px distingue drag da click,
  nessun modificatore necessario, quindi CTRL+drag è un superset).
  `findDividerAt(fx,fy)` scansiona le coppie di zone adiacenti (tolleranza
  2 px) e ritorna il divisore più vicino entro 16 px: sia
  `updateDividerHover` sia `_fzPointerDown` lo usano per rendere ATTIVO il
  divisore sotto il puntatore, così hover→drag modificano QUEL divisore,
  qualunque sia la sua origine. Il divisore sotto il puntatore viene
  disegnato spesso 4 px e **lampeggia** (opacity 1.0/0.35 alternata ogni
  ~400 ms via `update()`) per indicare che tenendo premuto si sposta;
  limite noto: non esiste handler pointer-leave, se il puntatore esce senza
  muoversi l'evidenziazione resta finché non si riavvicina. Limite minimo
  zona 200×200 px rispettato (`clampRatioForMinSize`).
- **Limiti residui del mouse**: il pixelStream sopra le zone intercetta il
  puntatore, quindi l'`onHover` delle zone non scatta più (la linea del mouse
  sostituisce l'feedback hover) e il pulsante "×" dentro ogni zona resta
  esposto ma coperto dal pixelStream: il delete avviene via pulsante della
  toolbar, tasto `d` o Ctrl+click. `deleteFocused()` (tasto `d` + pulsante
  toolbar) usa `findZoneAt(mousePos.x, mousePos.y)` → elimina la zona SOTTO
  il puntatore (fallback a `focusedIndex` se il puntatore non è su nessuna
  zona); il path Ctrl+click usava già `findZoneAt`. I modificatori sono
  rilevabili solo via `onKeyEvent` del pixelStream (dal primo click in
  poi), non dalle layer.
- **Delete col mouse**: `onRightClick` esiste solo su `ui.button` (doc
  declarative-ui), non su `ui.column`/`row`/`box` dove stanno le zone; ogni
  zona ha quindi un piccolo pulsante "×" (`ui.button`) che la elimina con
  reflow (oggi coperto dal pixelStream, vedi sopra). Il click sinistro sul
  corpo della zona focus quella zona (`onClick` del `ui.column`).
- **Nuovo layout e right-click nel pannello**: il bottone **Nuovo layout**
  del footer (glyph "plus", variant primary) chiama `editor.open` con
  payload vuoto = modalità nuovo layout, ed è nascosto quando il layout
  attivo è già personale (`source == "custom"`). Il right-click su un layout
  personalizzato apre `panel.openContextMenu` con header (nome), "Modifica"
  (→ `openEditor(layoutId)`), separatore ed "Elimina" con `enabled=false`
  (label "Elimina (non supportato dal daemon)"): il delete è DISABILITATO
  perché il daemon non espone un comando di eliminazione (fuori scope).
- **Posizionamento assoluto delle zone**: il sistema `ui.*` è flexbox; ogni
  zona è un `ui.column` con size esplicita e `translateX`/`translateY` che
  compensa la posizione di flow (somma delle altezze precedenti).
- **Theming live**: `noctalia.getColor(role)` è riletto a ogni render (ogni
  show e tick di 2 s), quindi il cambio tema shell si riflette senza riavvio.
- **Preview dell'editor**: le zone sono disegnate in frazioni della usable
  area mappate sui pixel logici dell'output (`noctalia.outputs()`); la toolbar
  (UNA riga compatta da 40 px: gap 4, padding 2, slider 90 px, campi W/H
  72 px, tutti i controlli `controlSize="sm"`, etichette verbose sostituite
  da tooltip; il key sink tastiera è un nodo nascosto 1×1 fuori dalla riga)
  è il **primo figlio** della column dell'editor (`layer.render(ui.column(...),
  { toolbar, zonesContainer, keySink })`, senza `translateY`): il pixelStream
  sta dentro `zonesContainer` (secondo figlio) e parte da `y = TOOLBAR_H`,
  quindi non copre la toolbar, che resta visibile e cliccabile; occupa comunque
  i primi 40 px in flow su tutta la larghezza, quindi la preview ha un
  offset di 40 px rispetto alla posizione reale a schermo (le geometrie
  definitive sono calcolate dal daemon).

## Debug

- Log del plugin: `noctalia.log` finisce nel log di Noctalia (il bridge logga
  l'avvio e ogni richiesta transport; l'overlay e l'editor loggano il caricamento).
- Stato mailbox: `ls $XDG_RUNTIME_DIR/umbriel-fz/mailbox/` (file `req-*`/
  `resp-*`/`evt-*`). File `req-*` che si accumulano indicano un daemon assente
  o che non le consuma.
- Superfici layer: `umbriel layers --json` mostra il namespace
  `noctalia-plugin:umbriel-fz/zones:<entry>` quando una layer è visibile.
