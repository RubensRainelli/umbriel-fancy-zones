# Noctalia-Umbriel FancyZones

[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE)

**[English](README.md)**

<video src="https://raw.githubusercontent.com/RubensRainelli/umbriel-fancy-zones/main/docs/images/demo.mp4" autoplay loop muted playsinline width="640" controls></video>

Snapping di finestre stile FancyZones per il tuo desktop Wayland — aggancia
le finestre in zone con una scorciatoia da tastiera, un widget nella barra o
un click, e crea layout personalizzati con un **editor visuale**: progetta con
il mouse — click, drag e divisione delle zone — proprio come FancyZones.

<img src="docs/images/noctalia-fancyzones-thumbnail.webp" alt="Noctalia-Umbriel FancyZones" width="640">

## Cos'è?

Noctalia-Umbriel FancyZones porta lo snapping di finestre stile FancyZones su
**Umbriel** (compositor Wayland) con la shell **Noctalia**: disponi le finestre
in zone a griglia, passi da una zona all'altra con le scorciatoie e crei layout
personalizzati con un editor visuale — tutto integrato con Noctalia tramite un
widget nella barra, un overlay delle zone e un editor interattivo.

## Funzionalità chiave

- **Layout a griglia e canvas** — griglie integrate (2×2, 3×3), righe,
  colonne, `priority-grid` e `focus`, più layout personalizzati illimitati.
- **Snap a zona singola o multipla** — aggancia una finestra a una zona o al
  bounding box di più zone (es. zone 1+2 = metà superiore).
- **Cycling delle zone** — sposta la finestra focus nella zona precedente o
  successiva con `Mod+Page_Up` / `Mod+Page_Down`.
- **Overlay delle zone** — un'immagine semi-trasparente del layout attivo sullo
  schermo; clicca una zona per agganciarvici.
- **Editor visuale** — interazioni mouse stile FancyZones: una linea segue il
  puntatore, il click sinistro normale seleziona la zona sotto il puntatore,
  Shift+click sinistro taglia alla posizione cliccata, Ctrl+click sinistro
  elimina la zona sotto il puntatore, si trascinano i divisori per
  ridimensionare le zone (il divisore sotto il puntatore si ispessisce e
  lampeggia quando il puntatore gli è vicino; i drag usano un posizionamento
  assoluto, senza drift); più le scorciatoie da tastiera (split
  `s`/`Shift+S`, merge `m`, delete `d` — elimina la zona sotto il puntatore
  del mouse — o il pulsante **×** sulla zona; le zone rimanenti si
  ri-tesellano a griglia senza buchi); digita le dimensioni in `%` o `px`
  con la dimensione reale in pixel mostrata in tempo reale mentre digiti, e
  dai un nome al layout nel campo della toolbar (finisce nel payload di
  salvataggio). `Esc` chiude l'editor (dopo il primo click che dà alla
  superficie il focus tastiera).
- **Widget nella barra** — un'icona `layout` nella barra di Noctalia apre il
  pannello di controllo (layout del workspace, preset di default, modalità
  workspace, editor); nel footer del pannello il bottone **Nuovo layout**
  apre l'editor in modalità nuovo layout, e il right-click su un layout
  personalizzato offre Modifica (Elimina è disabilitato: il daemon non
  espone un comando di eliminazione).
- **Hotkey configurabili** — tutte le chord sono definite in
  `~/.config/umbriel/config.toml`.
- **Multilingue** — documentazione e stringhe del plugin in inglese e italiano.
- **Licenza PEFL** — gratuita per uso personale, educativo e no-profit.

## Scorciatoie da tastiera

L'editor visuale è pensato per il mouse — click, drag e divisione delle zone
proprio come FancyZones — mentre queste scorciatoie da tastiera velocizzano lo
snapping e la modifica. Tutte le chord sono configurabili in
`~/.config/umbriel/config.toml`.

![Scorciatoie da tastiera](docs/images/shortcuts.webp)

**Window snapping**

- `Mod+Shift+1`…`4` — aggancia alle zone 1–4
- `Mod+Shift+B` — aggancia al bounding box
- `Mod+Page_Up` / `Mod+Page_Down` — passa tra le zone
- `Mod+Shift+[` / `Mod+Shift+]` — cambia layout
- `Mod+Shift+Tab` — overlay delle zone
- `Mod+Shift+E` — editor visuale

**Editor**

- `S` / `Shift+S` — dividi orizzontale / verticale
- `M` — unisci
- `D` — elimina la zona sotto il puntatore
- `Esc` — chiudi l'editor

## Installazione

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

📖 Guida completa passo per passo: [Tutorial (IT)](docs/TUTORIAL.it.md) ·
[Tutorial (EN)](docs/TUTORIAL.md)

## Uso

- **Widget nella barra** — clicca l'icona **layout** nella barra di Noctalia
  per aprire il pannello di controllo: scegli il layout del workspace attuale,
  applica un preset di default, cambia la modalità workspace o apri l'editor
  visuale.

  ![Widget e pannello](docs/images/widget-panel.svg)

- **Overlay delle zone** — premi `Mod+Shift+Tab` per mostrare l'overlay
  delle zone; clicca una zona per agganciarvi la finestra focus.

  ![Overlay delle zone](docs/images/overlay-zones.svg)

- **Editor delle zone** — premi `Mod+Shift+E` per creare un layout
  personalizzato: dividi (`s` / `Shift+S`), unisci (`m`), elimina (`d`
  prende la zona sotto il puntatore del mouse, o il pulsante **×** sulla
  zona, con ri-tesellazione automatica), trascina i divisori
  (posizionamento assoluto, senza drift), digita le dimensioni in `%` o `px`,
  digita il nome del layout nella toolbar, poi salva o annulla. Mouse: click
  normale seleziona la zona sotto il puntatore, Shift+click taglia alla
  posizione del puntatore, Ctrl+click la elimina, drag dei divisori per
  ridimensionare. La toolbar è una singola riga compatta (40 px),
  ed è il **primo figlio** della column dell'editor: il pixelStream sta sotto di lei, così la toolbar resta visibile e cliccabile mentre si edita.
- **Hotkey** — `Mod+Shift+1`…`4` aggancia alle zone 1–4, `Mod+Shift+B`
  aggancia al bounding box, `Mod+Page_Up`/`Down` passano tra le zone,
  `Mod+Shift+[`/`]` cambiano layout. Tutte le chord sono configurabili.

📖 Guida completa all'uso con screenshot: [Tutorial (IT)](docs/TUTORIAL.it.md) ·
[Tutorial (EN)](docs/TUTORIAL.md)

## Documentazione

- [Tutorial (IT)](docs/TUTORIAL.it.md) — installare e usare, passo per
  passo.
- [Tutorial (EN)](docs/TUTORIAL.md) — the same guide in English.
- [Architettura](docs/architecture.md) — come dialogano daemon, plugin e
  compositor.
- [Protocollo IPC](docs/ipc-protocol.md) — il protocollo JSON-line usato da
  `fzctl` e dal plugin.
- [Capacità IPC](docs/ipc-capabilities.md) — cosa il daemon può e non può
  fare.

## Licenza

Distribuito sotto la
[Personal and Educational Free License (PEFL) v1.0](LICENSE) — gratuita per
uso personale, domestico, educativo, accademico e no-profit; l'uso corporate
richiede autorizzazione scritta e un fee dall'autore.

**Autore:** Rubens Rainelli — [github.com/RubensRainelli](https://github.com/RubensRainelli/)
