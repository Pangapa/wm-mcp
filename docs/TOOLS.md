# MCP TOOLS — name, parameters, response

Server: `wm_mcp --mcp` (stdio, JSON-RPC 2.0, MCP `2025-06-18`).
Every tool returns `ToolResult` (`docs/PROTOCOL.md` §1) as
`result.content[0].text` (JSON string). There are 13 tools.

## Stage 1 — windows and desktop

### `wm_screens`
- parameters: none
- `data`: `{ "screens": [Screen, …] }`
- does: `sway get_outputs`

### `wm_windows`
- parameters: `{}` or `{ "screen": "HDMI-A-1" }` (optional filter)
- `data`: `{ "windows": [Window, …] }` (plus `hint` when a click-map entry matches)
- does: `sway get_tree` → recursion over `nodes`/`floating_nodes`;
  a window is a `con` leaf (tiling) or a `floating_con` leaf (floating — sway
  1.12), `screen` is inherited from the workspace (the window itself has no
  `output` field)
- **this is the first thing the agent calls** — it takes `id` and geometry from it

### `wm_focus`
- parameters: `{ "id": 12 }` (u64, required)
- `data`: `{ "id": 12, "focused": true }`
- does: `sway [con_id=12] focus`
- error: `no_window` when the id is not in the tree

### `wm_launch`
- parameters: `{ "program": "firefox", "args": ["-private-window"], "screen": null }`
- `data`: `{ "pid": 4711, "program": "firefox", "window": Window|null }`
- does: `Command::new(program).args(args)` **without a shell** (`sh -c` NOT),
  in the session env (`WAYLAND_DISPLAY`, `DISPLAY`, `SWAYSOCK`, `XDG_RUNTIME_DIR`);
  waits up to 3 s for the first window of the process (looked up by `pid` in
  `get_tree`), then returns `window` or `null` (the application is taking longer)
- `screen`: output name from `wm_screens` — checked **before** starting the
  process (`bad_syntax`, nothing starts); the window, once found, goes through
  `move container to output <screen>`, and the returned `window.screen` is verified
- note: an X11 window (Xwayland) has `pid: 0` in the sway tree — `launch` will
  not find it (`window: null`), take its id from `wm_windows`
- error: `process_error` when the program does not exist (`ENOENT`)

## Stage 4 — a window on several screens and window layout

### `wm_place`
- parameters (at least one; no `id` = the focused window):
  `{ "id": 12, "screen": "HEADLESS-1", "floating": true, "x": 1400, "y": 100,
     "width": 700, "height": 800 }`
- `data`: `{ "window": Window }` (fresh window after the changes)
- does (in this order — measured): `floating enable|disable` →
  `move container to output <screen>` → `resize set width W px height H px` →
  `move absolute position x y px`
- `x,y` are **global** (output layout, like `x,y` in `wm_screens`); `x` and `y`
  together, `width` and `height` together; position and size only for a floating
  window (`bad_syntax` with a hint "set floating: true")
- order matters: `resize` of a floating window moves it, so the position comes
  last (before the size it ran away: 1500,100 → 1302,-23)

## Stage 2 — seeing the window

### `wm_screenshot`
- parameters: `{ "id": 12 | null, "path": "/tmp/wm_12.png" | null }`
- `data`: `{ "path": "…", "width": 1280, "height": 742 }`
- does: `grim -g "x,y WxH" <path>` (window geometry from `get_tree`); no `id` =
  the focused window; no `path` = `/tmp/wm_<id>.png`
- error: `missing_component` when `grim` is missing

### `wm_ocr`
- parameters: `{ "id": 12 | null, "path": null, "psm": null, "region": null, "scale": null }`
  (with `path` it does not take a screenshot; `psm` 0–13 — tesseract default 3;
  `region` = `"x,y,w,h"` relative to the window; `scale` 1–4 — enlarge the crop
  before OCR)
- `data`: `{ "path": "…", "lines": [ { "text", "x", "y", "width", "height", "conf" } ], "psm": 6 }`
  (`psm` in `data` only when given; `conf` 0–100 rounded to 0.1; with
  `region`/`scale` also `region`, `scale` and `crop`; `title` when a screenshot
  of the window was taken)
- does: `tesseract <png> stdout -l pol+eng [--psm N] tsv` → grouping by
  `block/par/line` → one line of text with a rectangle; `x,y` are **relative
  to the window** (also after a crop: scaled back to window coordinates)
- with `region` (and optionally `scale`): `ffmpeg` crops `crop=w:h:x:y` and
  scales `scale=iw*N:ih*N:flags=lanczos` (needs `ffmpeg` — `missing_component`
  when absent); `scale` > 1 without `region` on an existing PNG is `bad_syntax`
- `psm=6` (one text block) sees buttons of X11 dialogs (xmessage — default
  psm 3 and psm 11 did not see them, measured 26.12.2026)
- error: `missing_component` when `tesseract` is missing; `bad_syntax` when
  `psm` > 13, `region` is out of the window, or `scale` is out of 1–4

## Stage 3 — hand (mouse and keyboard)

The mouse goes through sway IPC (`seat <seat> cursor …`, default `seat0`;
overridable with `$WM_MCP_SEAT`), the keyboard through `wtype` (sway's Wayland
virtual keyboard), scroll through `wlrctl` (virtual pointer). No sway =
`missing_component` (SWAYSOCK), no wtype/wlrctl = `missing_component`
(`pkg install wtype wlrctl`).

### `wm_move`
- parameters: `{ "id": 12|null, "x": 340, "y": 210, "time_ms": 600|null }`
- `data`: `{ "x": 700, "y": 450 }` (global, where the pointer stopped)
- does: movement in steps along a Bezier curve with jitter (`motion.rs`): ~15 ms
  per step, 4–90 steps, each `seat seat0 cursor move dx dy` (relative delta);
  steps are **clamped to the output area** (`mouse::clamp_steps` — sway clamps
  `cursor move` to the layout bounds and without this the cursor did not reach
  the target)
- default: `time_ms` from `motion::default_time` (0.3–0.9 s, like a human hand)

### `wm_click`
- parameters: `{ "id": 12|null, "x": 340, "y": 210, "button": 1, "clicks": 1 }`
- `data`: `{ "x": 700, "y": 450, "button": 1, "clicks": 1 }`
- does: `wm_move` + `cursor press buttonN` + `cursor release buttonN` (40 ms);
  `clicks=2` = double click (80 ms gap); button/clicks 1–3 validated **before**
  moving the cursor

### `wm_scroll`
- parameters: `{ "id": 12|null, "x": 340, "y": 210, "direction": "down", "count": 5 }`
  (`direction`: `up`, `down`, `left`, `right`)
- `data`: `{ "x": 700, "y": 450, "direction": "down", "count": 5 }`
- does: `wm_move` + `wlrctl pointer scroll <dy> <dx>`; `count` = wheel clicks
  (1–50), each 15 units: up `-15·count`, down `+15·count`, left/right on dx
- **why not sway `button4–7`**: sway 1.12 with wlroots 0.20 on `cursor press
  button4` sends `axis_value120 = ±1` (not ±120) and the client barely
  scrolls (measured 26.12.2026: 50 presses in kitty = 0 lines)
- calibration (26.12.2026): 120 units = kitty 7 lines, firefox 14 lines,
  mousepad ~55 lines; `count=10` in kitty = 8 lines
- direction and `count` validated **before** moving the cursor

### `wm_type`
- parameters: `{ "text": "hello world" }`
- `data`: `{ "chars": 13 }`
- does: `wtype -d 12 -- <text>` — text with unicode characters (per the wtype
  keymap), 12 ms pause between characters; empty text = `bad_syntax`

### `wm_key`
- parameters: `{ "key": "ctrl+l" }` (modifiers `ctrl+`, `alt+`, `shift+`,
  `super+`, then the name: `Return`, `Escape`, `Tab`, `F5`, `a`…)
- `data`: `{ "key": "ctrl+l" }`
- does: `wtype -M ctrl -P l -p l -m ctrl` (`super` → `logo`, modifiers
  released in reverse order)
- error: `missing_component` when `wtype` is missing; `process_error` with the
  code and stderr of wtype

## Stage 4 — click map

### `wm_map`
- parameters: `{ "query": "cookies" | null }` — without `query` all entries;
  with `query` only matching ones (domain, OCR phrase)
- `data`: `{ "count": 2, "path": "…", "entries": [ … ] }` — each entry:
  `pattern`, `situation`, `words`, `often`, `click`, `where`, `after`,
  `measurement`; `matched` (`"word: …"` or `"pattern: …"`) when matched from a
  window hint
- does: reads the click-map JSONL — known page dialogs (cookie consents,
  Firefox popups) with their click points; the same entries are appended as
  `hint` to `wm_windows` and `wm_ocr` results when the window title or OCR lines
  match
- path: `WM_MAP` (env) → `~/.config/wm_mcp/click-map.jsonl`; a missing file
  is not an error (zero entries)

## Conventions we keep

- **parameters always have the window `id` first** (or `null` = the focused
  window).
- **tool coordinates are relative to the window**, not the screen (`wm_mcp`
  adds them) — exception: `wm_place` `x,y` are global (output layout).
- **every tool says what it did**, not "success" — that is why `data` has numbers.
- tool names: `wm_` + English noun/verb; documentation, descriptions and JSON
  fields in English.
