# REQUIREMENTS — what we need

Written down from Kacper's request (26.12.2026, translated from Polish): "let's
make a plan of what we need — mouse, keyboard, window… and that's it… launching
a few screens and an mcp server… human-like mouse and keyboard movement, some
logic so it feels right… and if possible OCR of the open window… light, working
and done… we need to set how data goes to the agent DSL."

## What we must have (MVP, nothing beyond that)

1. **A human–machine desktop** — the Wayland compositor runs, application
   windows on top of it.
2. **Windows** — the agent gets a list of windows: `id`, `app_id`, `title`,
   position `x,y`, size `width×height`, which screen, whether it has focus.
   Without geometry there is no "where to click".
3. **A window = a work tool** — focus, move, resize (through sway).
4. **Mouse** — pointer movement with human-like logic (Bezier curve, jitter,
   time; not a teleport to one point), click (button, clicks), scroll.
5. **Keyboard** — typing text and single keys (`Return`, `ctrl+l`, `Tab`…)
   into the focused window — through a virtual keyboard, not through X11.
6. **Several screens** — a list of screens (x, y, width, height, active) and
   choosing the screen when launching a window; windows have an assigned screen.
7. **Launching applications through MCP** — "one way, not bash": the MCP server
   gets `program` + `args`, starts the process in the Wayland session itself and
   returns its window (or `pid`). The agent does not glue a shell together.
8. **Window screenshot + window OCR** — only the window, not the whole screen
   (less data, no foreign content from the background). OCR: lines with `x, y`
   and confidence, so it is possible to click a word.
9. **MCP server** — one process in Rust, a network protocol with the agent
   (stdio, JSON-RPC 2.0), tools named `wm_*`.
10. **Data format for the agent (DSL)** — responses are always the same JSON
    (model in `PROTOCOL.md`), and actions have one text line (DSL) or JSON —
    translated 1:1 into the internal list of actions. The agent reads one thing,
    calls one thing, does not guess.
11. **Lightness** — one binary + sway from ports; no Qt/GTK, no own renderer,
    no hundreds of options. Each function = a separate Rust file.

## What we do NOT build

- **Our own compositor** — we do not rewrite UI or graphics (agentwm: 103 165
  lines of Rust, of which compositor 45 314, UI 20 046, gfx 17 860 — overbuilt).
- Decorations, panels, wallpapers, animations, a file manager "on the side".
- X11 / xdotool — the new way is Wayland (Xwayland only for selected programs,
  if sway enables it).
- A configurator, a GUI for settings, plugins, hundreds of options.

## Technical decisions (measured, not guessed)

| question | answer | how we know |
| --- | --- | --- |
| what provides a virtual keyboard? | sway 1.12 | `sway/input/input-manager.c:9-10,336,368,432,438` (wlr_virtual_keyboard_v1, wlr_virtual_pointer_v1) |
| labwc? | no — no virtual keyboard | `labwc/src/input/` has no `virtual-keyboard.c`; scope 1.3.x has wlr-virtual-pointer, no wlr-virtual-keyboard |
| is sway on FreeBSD? | yes, `sway-1.12` in ports | `pkg search '^sway'` on the test host (26.12.2026) |
| window geometry | sway IPC `get_tree` | foreign-toplevel-management gives no position or size |
| window screenshot | `wlr-screencopy` via `grim -g x,y WxH` | sway supports wlr-screencopy; grim is in ports (it is on the test laptop) |
| OCR | `tesseract` 5.5 (`pol+eng`) | `pkg search '^tesseract'`: tesseract-5.5.3_1 |
| Rust | 1.98.1, edition 2021 | `rustc --version` on the test host |

## Open (for Kacper to decide)

- **GitHub repository name**: `wm-mcp` or `wm_mcp`?
- **Should sway be the only compositor on the test laptop** (instead of labwc), or
  does labwc stay for the human and sway starts only for agent work?
- GitHub account to push to (and whether the repository is public right away).
