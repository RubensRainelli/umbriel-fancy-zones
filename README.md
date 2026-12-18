# Noctalia-Umbriel FancyZones

[![License: PEFL v1.0](https://raw.githubusercontent.com/RubensRainelli/pefl-license-spec/main/badges/pefl-badge-red.svg)](LICENSE)

**[Italiano](README.it.md)**

<video src="https://raw.githubusercontent.com/RubensRainelli/umbriel-fancy-zones/main/docs/images/demo.mp4" autoplay loop muted playsinline width="640" controls></video>

FancyZones-style window snapping for your Wayland desktop — snap windows into
zones with a hotkey, a bar widget, or a click, and design your own layouts with
a **visual editor**: click, drag and split zones with the mouse, just like
FancyZones.

<img src="docs/images/noctalia-fancyzones-thumbnail.webp" alt="Noctalia-Umbriel FancyZones" width="640">

## What is this?

Noctalia-Umbriel FancyZones brings FancyZones-style window snapping to
**Umbriel** (Wayland compositor) with the **Noctalia** shell: arrange windows
in grid zones, move between them with hotkeys, and create custom layouts with
a visual editor — all integrated with Noctalia through a bar widget, a zone
overlay, and an interactive editor.

## Key features

- **Grid and canvas layouts** — built-in grids (2×2, 3×3), rows, columns,
  `priority-grid` and `focus`, plus unlimited custom layouts.
- **Single and multi-zone snapping** — snap a window to one zone or to the
  bounding box of several zones (e.g. zones 1+2 = top half).
- **Zone cycling** — move the focused window to the previous/next zone with
  `Mod+Page_Up` / `Mod+Page_Down`.
- **Zone overlay** — a semi-transparent picture of the active layout on
  screen; click a zone to snap into it.
- **Visual editor** — FancyZones-style mouse interactions: a line follows the
  pointer, normal left-click selects the zone under the pointer,
  Shift+left-click splits at the clicked position, Ctrl+left-click deletes
  the zone under the pointer, drag dividers to resize zones (the active
  divider under the pointer thickens and blinks when the pointer is near;
  drags use absolute positioning, so there is no drift); plus keyboard
  shortcuts (split `s`/`Shift+S`, merge `m`, delete `d` — it targets the zone
  under the mouse pointer — or the zone's **×** button; remaining zones
  re-tile into a gap-free grid); type sizes in `%` or `px` with the real
  pixel size shown live while you type, and give the layout a name in the
  toolbar's name field (included in the save payload). `Esc` closes the
  editor (after the first click gives the surface keyboard focus).
- **Bar widget** — a `layout` icon in the Noctalia bar opens the control
  panel (workspace layout, default preset, workspace mode, editor); a
  **Nuovo layout** button in the panel footer opens the editor in
  new-layout mode, and right-clicking a custom layout offers edit (delete
  is disabled — the daemon has no delete command).
- **Configurable hotkeys** — all chords are defined in
  `~/.config/umbriel/config.toml`.
- **Multilingual** — documentation and plugin strings in English and Italian.
- **PEFL license** — free for personal, educational and non-profit use.

## Keyboard shortcuts

The visual editor is designed for the mouse — click, drag and split zones just
like FancyZones — while these keyboard shortcuts speed up snapping and
editing. All chords are configurable in `~/.config/umbriel/config.toml`.

![Keyboard shortcuts](docs/images/shortcuts.webp)

**Window snapping**

- `Mod+Shift+1`…`4` — snap to zones 1–4
- `Mod+Shift+B` — snap to bounding box
- `Mod+Page_Up` / `Mod+Page_Down` — cycle zones
- `Mod+Shift+[` / `Mod+Shift+]` — switch layouts
- `Mod+Shift+Tab` — zone overlay
- `Mod+Shift+E` — visual editor

**Editor**

- `S` / `Shift+S` — split horizontal / vertical
- `M` — merge
- `D` — delete zone under pointer
- `Esc` — close editor

## Installation

1. **Binaries** — copy `umbriel-fz` and `fzctl` into `~/.local/bin/` (make
   sure that directory is in your `PATH`). The easiest way is the provided
   script: `./integration/install.sh`.
2. **Plugin** — copy the plugin folder into
   `~/.local/share/noctalia/plugins/umbriel-fz-zones/`, then enable it in
   Noctalia (Settings → Plugins, or
   `noctalia msg plugins enable umbriel-fz/zones`).
3. **Keybinds** — add the snap chords to `~/.config/umbriel/config.toml`
   (ready-made snippets are in `integration/umbriel/config-snippets.toml`),
   then run `umbriel config validate && umbriel config-reload`.
4. **Service (optional)** — start the daemon automatically at login with the
   user systemd unit: `systemctl --user enable --now umbriel-fz.service`.

Verify everything works: `fzctl ping` should answer `pong` in under 100 ms.

📖 Full step-by-step guide: [Tutorial (EN)](docs/TUTORIAL.md) ·
[Tutorial (IT)](docs/TUTORIAL.it.md)

## Usage

- **Bar widget** — click the **layout** icon in the Noctalia bar to open the
  control panel: pick the layout for the current workspace, apply a default
  preset, change the workspace mode, or open the visual editor.

  ![Widget and panel](docs/images/widget-panel.svg)

- **Zone overlay** — press `Mod+Shift+Tab` to show the zone overlay; click
  a zone to snap the focused window into it.

  ![Zone overlay](docs/images/overlay-zones.svg)

- **Zone editor** — press `Mod+Shift+E` to design a custom layout: split
  (`s` / `Shift+S`), merge (`m`), delete (`d` targets the zone under the
  mouse pointer, or the zone's **×** button, with automatic re-tile), drag
  dividers (absolute positioning, no drift), type sizes in `%` or `px`, type
  the layout name in the toolbar, then save or cancel. Mouse: normal click
  selects the zone under the pointer, Shift+click splits at the pointer
  position, Ctrl+click deletes it, drag dividers to resize. The toolbar is a
  single compact row (40 px), the **first child** of the editor column: the pixelStream sits below it, so the toolbar stays visible and clickable while editing.
- **Hotkeys** — `Mod+Shift+1`…`4` snap to zones 1–4, `Mod+Shift+B` snaps to a
  bounding box, `Mod+Page_Up`/`Down` cycle zones, `Mod+Shift+[`/`]` switch
  layouts. All chords are configurable.

📖 Full usage guide with screenshots: [Tutorial (EN)](docs/TUTORIAL.md) ·
[Tutorial (IT)](docs/TUTORIAL.it.md)

## Documentation

- [Tutorial (EN)](docs/TUTORIAL.md) — install and use, step by step.
- [Tutorial (IT)](docs/TUTORIAL.it.md) — the same guide in Italian.
- [Architecture](docs/architecture.md) — how the daemon, plugin and
  compositor talk.
- [IPC protocol](docs/ipc-protocol.md) — the JSON-line protocol used by
  `fzctl` and the plugin.
- [IPC capabilities](docs/ipc-capabilities.md) — what the daemon can and
  cannot do.

## License

Released under the
[Personal and Educational Free License (PEFL) v1.0](LICENSE) — free for
personal, domestic, educational, academic and non-profit use; corporate use
requires written authorization and a fee from the author.

**Author:** Rubens Rainelli — [github.com/RubensRainelli](https://github.com/RubensRainelli/)
