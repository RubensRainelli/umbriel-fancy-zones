# Noctalia-Umbriel FancyZones — User Tutorial

A simple, visual guide to installing and using **Noctalia-Umbriel FancyZones**:
snap windows into zones on your Wayland desktop, like FancyZones on Windows.

![How the pieces fit together](images/architecture.svg)

## What is this?

Noctalia-Umbriel FancyZones lets you snap windows into predefined zones on your
screen — with a hotkey, a bar widget, or a click on the zone overlay. Arrange
windows in a grid (2×2, rows, columns), move between zones, and design your own
layouts with a visual editor. It runs on **Umbriel** (Wayland compositor) with
the **Noctalia** shell.

## Installation

![Installation flow](images/installation.svg)

1. **Binaries** — copy `umbriel-fz` and `fzctl` into `~/.local/bin/` (make sure
   that directory is in your `PATH`). The easiest way is the provided script:
   `./integration/install.sh`.
2. **Plugin** — copy the plugin folder into
   `~/.local/share/noctalia/plugins/umbriel-fz-zones/`, then enable it in
   Noctalia (Settings → Plugins, or `noctalia msg plugins enable umbriel-fz/zones`).
3. **Keybinds** — add the snap chords to `~/.config/umbriel/config.toml`
   (ready-made snippets are in `integration/umbriel/config-snippets.toml`), then
   run `umbriel config validate && umbriel config-reload`.
4. **Service (optional)** — start the daemon automatically at login with the
   user systemd unit:
   `systemctl --user enable --now umbriel-fz.service`.

Verify everything works: `fzctl ping` should answer `pong` in under 100 ms.

## Using it

### The bar widget

Click the **layout** icon in the Noctalia bar to open the control panel. From
there you can: pick the layout for the current workspace, apply a default
preset, change the workspace mode, and open the visual editor.
The panel footer has a **Nuovo layout** button (plus glyph) that opens the
editor in new-layout mode; it is hidden when the active layout is already a
custom one (`source == "custom"`). Right-clicking a custom layout opens a
context menu with its name, **Modifica** (edit it) and a disabled **Elimina**
entry (the daemon does not expose a delete command).
The layout list scrolls, but the footer is a sibling of the scroll (not inside
it), so its buttons stay fixed at the bottom and are always visible even with
many layouts.

![Widget and panel](images/widget-panel.svg)

### Zone overlay

Press `Mod+Shift+Tab` to show the zone overlay: a semi-transparent picture of
the active layout on your screen. You can snap a window by clicking a zone in
the overlay, or use the hotkeys below.

![Zone overlay](images/overlay-zones.svg)

### Zone editor

Press `Mod+Shift+E` (or click **Open visual editor** in the panel) to design a
custom layout:

- **Move the mouse** over the editor: a vertical line follows the pointer.
  When the pointer comes near a divider (within 16 px) the divider under the
  pointer is drawn thicker (4 px) and **blinks**, to show that holding the
  mouse button moves it — hover→drag moves that divider, whatever its origin.
  (Known limit: there is no pointer-leave handler, so if the pointer exits
  without moving, the highlight stays until you come back near.)
- **Mouse commands**: a normal **left-click** selects the zone under the
  pointer (and the dividers to move with long-press/drag);
  **Shift+left-click** splits at the pointer position;
  **Ctrl+left-click** deletes the zone under the pointer. Modifiers are
  tracked via the pixelStream's `onKeyEvent`, so they only arrive after the
  surface has keyboard focus (from the first click on): the very first
  Ctrl+click acts as a normal click.
- **Drag the dividers** with the mouse to resize zones: a movement over
  8 px counts as a drag, otherwise the gesture is a click. No modifier is
  needed, so CTRL+drag works too.
  Drags use **absolute positioning**: the divider position is a pure function
  of the pointer position (the grab offset is captured on press), so there is
  no drift from clamping or lost pointer events.
- Keyboard shortcuts still work: **split** a zone horizontally (`s`) or
  vertically (`Shift+S`), **merge** two zones (`m`), **delete** one: press
  `d` or click the **×** button on the zone. `d` targets the zone under the
  mouse pointer (fallback: the focused zone). After a delete the remaining
  zones automatically re-tile into a gap-free grid (no empty space is left
  behind).
- Zones are never smaller than **200×200 px**: splits and divider drags are
  clamped to respect the minimum.
- Type sizes in **%** or **px** — the editor shows the real pixel size live.
- **Save** to keep the layout, or **Cancel** to discard it. **Esc** also
  closes the editor: the pixelStream surface declares `onTextInput`/
  `onKeyEvent`, so it becomes focusable with a left-click and keeps focus —
  the `Escape` chord then reaches the editor and cancels it. Limit: the
  first click on the surface is needed to give it keyboard focus. The
  toolbar is a single compact row (**40 px**) spanning the full width, with
  a tooltip on every control. After **Cancel** there is a text field for the
  layout **name**: the typed name is included in the `editor.save` payload.
  The toolbar is the **first child** of the editor column (no `translateY`):
  the pixelStream sits inside the zones container below it (starting at
  `y = TOOLBAR_H`), so it never covers the toolbar and its buttons stay
  visible and clickable while you edit. The keyboard key sink is a hidden 1×1 node
  placed *outside* the row (inside it, it caused truncation on the right
  after "Cancel").

![Zone editor](images/editor.svg)

### Hotkeys

![Hotkeys](images/hotkeys.svg)

| Chord | Action |
|---|---|
| `Mod+Shift+1` … `Mod+Shift+4` | Snap the focused window to zone 1–4 |
| `Mod+Shift+B` | Snap to a bounding box (e.g. zones 1+2) |
| `Mod+Page_Up` / `Mod+Page_Down` | Cycle to the previous / next zone |
| `Mod+Shift+[` / `Mod+Shift+]` | Previous / next layout |
| `Mod+Shift+Tab` | Show / hide the zone overlay |
| `Mod+Shift+E` | Open the zone editor |

All chords are configurable in `~/.config/umbriel/config.toml`.

## Key concepts

- **Layout** — the arrangement of zones on a screen. Built-in layouts include
  grids (`grid-2x2`, `grid-3x3`), rows (`rows-1`…`rows-3`), columns
  (`columns-1`…`columns-3`), `priority-grid` and `focus`. You can also create
  custom layouts with the editor.
- **Zones** — numbered areas of the screen. A window snaps into one zone, or
  into the *bounding box* of several zones (for example zones 1+2 = the top
  half).
- **Fractions vs pixels** — zones can be defined as *fractions* of the usable
  screen area (they adapt to any resolution) or in absolute *pixels*. In the
  editor you can type sizes in `%` or `px`, and the live pixel size is shown
  while you type.
- **Workspace mode** — how windows are arranged on a workspace: `stacking`,
  `scrolling`, `dwindle` or `master`. The panel lets you switch mode per
  workspace.

## Learn more

- [Architecture](architecture.md) — how the daemon, plugin and compositor talk.
- [IPC protocol](ipc-protocol.md) — the JSON-line protocol used by `fzctl` and the plugin.
- [IPC capabilities](ipc-capabilities.md) — what the daemon can and cannot do.
- [Repository](https://github.com/RubensRainelli/umbriel-fancy-zones) — source code and releases.
