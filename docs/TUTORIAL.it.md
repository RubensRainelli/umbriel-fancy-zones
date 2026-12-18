# Noctalia-Umbriel FancyZones — Tutorial utente

Guida semplice e visuale per installare e usare **Noctalia-Umbriel FancyZones**:
aggancia le finestre in zone sul tuo desktop Wayland, come FancyZones su Windows.

![Come si collegano i pezzi](images/architecture.svg)

> **Nota sulle immagini:** le illustrazioni SVG usano etichette in inglese
> (termini tecnici); la legenda in italiano è in fondo alla pagina.

## Cos'è?

Noctalia-Umbriel FancyZones ti permette di agganciare le finestre in zone
predefinite dello schermo — con una scorciatoia da tastiera, un widget nella
barra o un click sull'overlay delle zone. Disponi le finestre a griglia (2×2,
righe, colonne), passi da una zona all'altra e crei layout personalizzati con
un editor visuale. Funziona su **Umbriel** (compositor Wayland) con la shell
**Noctalia**.

## Installazione

![Flusso di installazione](images/installation.svg)

1. **Binari** — copia `umbriel-fz` e `fzctl` in `~/.local/bin/` (verifica che
   la directory sia nel `PATH`). Il modo più semplice è lo script fornito:
   `./integration/install.sh`.
2. **Plugin** — copia la cartella del plugin in
   `~/.local/share/noctalia/plugins/umbriel-fz-zones/`, poi abilitalo in
   Noctalia (Impostazioni → Plugin, oppure
   `noctalia msg plugins enable umbriel-fz/zones`).
3. **Tasti di scelta rapida** — aggiungi le chord di snap a
   `~/.config/umbriel/config.toml` (snippet pronti in
   `integration/umbriel/config-snippets.toml`), poi esegui
   `umbriel config validate && umbriel config-reload`.
4. **Servizio (facoltativo)** — avvia il daemon automaticamente al login con
   l'unità systemd utente:
   `systemctl --user enable --now umbriel-fz.service`.

Verifica che tutto funzioni: `fzctl ping` deve rispondere `pong` in meno di
100 ms.

## Come usarlo

### Il widget nella barra

Clicca l'icona **layout** nella barra di Noctalia per aprire il pannello di
controllo. Da lì puoi: scegliere il layout del workspace attuale, applicare un
preset di default, cambiare la modalità workspace e aprire l'editor visuale.
Il pannello scorre (scroll), quindi tutti i controlli — incluso il bottone
**Editor visuale** — sono sempre raggiungibili anche su schermi bassi.

![Widget e pannello](images/widget-panel.svg)

### Overlay delle zone

Premi `Mod+Shift+Tab` per mostrare l'overlay delle zone: un'immagine
semi-trasparente del layout attivo sullo schermo. Puoi agganciare una finestra
cliccando una zona nell'overlay, oppure usare le scorciatoie qui sotto.

![Overlay delle zone](images/overlay-zones.svg)

### Editor delle zone

Premi `Mod+Shift+E` (o clicca **Open visual editor** nel pannello) per creare
un layout personalizzato:

- **Muovi il mouse** sull'editor: una linea verticale segue il puntatore.
  **Click sinistro** taglia la zona alla posizione cliccata, stile FancyZones.
- **Click destro** commuta la linea su orizzontale; un click sinistro taglia
  allora in alto/basso.
- **Trascina i divisori** col mouse per ridimensionare le zone: un movimento
  oltre 8 px conta come drag, altrimenti il gesto è un click. Non serve
  nessun modificatore, quindi funziona anche CTRL+drag.
- Le scorciatoie da tastiera funzionano ancora: **dividi** una zona in
  orizzontale (`s`) o verticale (`Shift+S`), **unisci** due zone (`m`),
  **elimina** una: premi `d` oppure clicca il pulsante **×** sulla zona. Dopo
  una cancellazione le zone rimanenti si ri-tesellano automaticamente a
  griglia, senza lasciare spazi vuoti.
- Le zone non sono mai più piccole di **200×200 px**: split e drag dei
  divisori vengono limitati per rispettare il minimo.
- Digita le dimensioni in **%** o **px** — l'editor mostra le dimensioni reali
  in pixel in tempo reale.
- **Salva** per conservare il layout, oppure **Annulla** per scartarlo. La
  toolbar è una singola riga compatta (48 px) su tutta la larghezza, con un
  tooltip per ogni controllo. Nota: su Noctalia 5.8.0 le layer ricevono i
  tasti solo tramite controlli focusati, e `Esc` viene scartato dal runtime
  dei controlli prima di arrivare all'editor — l'uscita garantita è il
  pulsante **Annulla**.

![Editor delle zone](images/editor.svg)

### Tasti di scelta rapida

![Tasti di scelta rapida](images/hotkeys.svg)

| Chord | Azione |
|---|---|
| `Mod+Shift+1` … `Mod+Shift+4` | Aggancia la finestra focus nella zona 1–4 |
| `Mod+Shift+B` | Aggancia al bounding box (es. zone 1+2) |
| `Mod+Page_Up` / `Mod+Page_Down` | Passa alla zona precedente / successiva |
| `Mod+Shift+[` / `Mod+Shift+]` | Layout precedente / successivo |
| `Mod+Shift+Tab` | Mostra / nascondi l'overlay delle zone |
| `Mod+Shift+E` | Apri l'editor delle zone |

Tutte le chord sono configurabili in `~/.config/umbriel/config.toml`.

## Concetti chiave

- **Layout** — la disposizione delle zone sullo schermo. I layout integrati
  includono griglie (`grid-2x2`, `grid-3x3`), righe (`rows-1`…`rows-3`),
  colonne (`columns-1`…`columns-3`), `priority-grid` e `focus`. Puoi creare
  anche layout personalizzati con l'editor.
- **Zone** — aree numerate dello schermo. Una finestra si aggancia a una zona
  singola, o al *bounding box* di più zone (per esempio zone 1+2 = metà
  superiore).
- **Frazioni vs pixel** — le zone possono essere definite come *frazioni*
  dell'area utile dello schermo (si adattano a qualsiasi risoluzione) oppure in
  *pixel* assoluti. Nell'editor puoi digitare le dimensioni in `%` o `px`, e la
  dimensione in pixel viene mostrata in tempo reale mentre digiti.
- **Modalità workspace** — come vengono disposte le finestre in un workspace:
  `stacking`, `scrolling`, `dwindle` o `master`. Il pannello permette di
  cambiare modalità per workspace.

## Approfondimenti

- [Architettura](architecture.md) — come dialogano daemon, plugin e compositor.
- [Protocollo IPC](ipc-protocol.md) — il protocollo JSON-line usato da `fzctl` e dal plugin.
- [Capacità IPC](ipc-capabilities.md) — cosa il daemon può e non può fare.
- [Repository](https://github.com/RubensRainelli/umbriel-fancy-zones) — codice sorgente e release.

---

## Legenda delle immagini (etichette in inglese → italiano)

| Etichetta nell'immagine | Italiano |
|---|---|
| Binaries | Binari |
| Plugin | Plugin |
| Keybinds | Tasti di scelta rapida |
| Service | Servizio |
| Verify: `fzctl ping` → pong | Verifica: `fzctl ping` → pong |
| Zone overlay | Overlay delle zone |
| Window | Finestra |
| Zone 1…4 | Zona 1…4 |
| Interactive zone editor | Editor zone interattivo |
| Split H / Split V | Dividi orizzontale / verticale |
| Merge | Unisci |
| Delete | Elimina |
| Save / Cancel | Salva / Annulla |
| Drag the dividers to resize zones | Trascina i divisori per ridimensionare le zone |
| Workspace layouts | Layout del workspace |
| Default preset | Preset di default |
| Apply as default | Applica come default |
| Workspace mode | Modalità workspace |
| Open visual editor | Apri editor visuale |
| Default hotkeys | Tasti di scelta rapida predefiniti |
| Snap window to zone 1–4 | Aggancia la finestra nella zona 1–4 |
| Snap to bounding box (zones 1+2) | Aggancia al bounding box (zone 1+2) |
| Cycle to previous / next zone | Passa alla zona precedente / successiva |
| Previous / next layout | Layout precedente / successivo |
| Show / hide zone overlay | Mostra / nascondi l'overlay delle zone |
| Open the zone editor | Apri l'editor delle zone |
