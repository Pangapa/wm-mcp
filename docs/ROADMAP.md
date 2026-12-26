# ROADMAP — stages with an "it works" criterion

Each stage is complete only when its criterion has passed **live** (on the
laptop with sway), not only in `cargo test`. State: 0 = skeleton (this turn).

## Stage 0 — skeleton (26.12.2026) ✔
- file tree (function = file), README, docs (REQUIREMENTS, ARCHITECTURE,
  PROTOCOL, TOOLS, RULES, ROADMAP), `LICENSE` MIT, `.gitignore`
- types, DSL, i3-ipc frame, sway tree parsing, movement curve — with tests
- `--selftest`, `--version`, `--windows`
- **criterion**: `cargo test` green (logic without a compositor), commit

## Stage 1 — sway IPC: windows, screens, focus, launching ✔ (26.12.2026)
- `sway.rs` connected to the live socket (`$SWAYSOCK`), missing = `missing_component`
- `--windows` and `--screens` live on the test laptop
- `wm_focus`, `wm_launch` (Command without bash; finding the window by pid)
- **criterion (on the test laptop) — PASSED**: `wm_mcp --windows` shows windows with
  geometry; `wm_launch kitty` opens a window and `--windows` shows it with an `id`

## Stage 2 — MCP + seeing: server, window screenshot, window OCR ✔ (26.12.2026)
- `mcp.rs`: `initialize`, `tools/list`, `tools/call` (stdio) — stage 1 tools
- `screenshot.rs`: `grim -g "x,y WxH"` → PNG
- `ocr.rs`: `tesseract … tsv` → lines with `x,y,conf` (relative to the window)
- **criterion (on the test laptop) — PASSED**: through MCP `wm_windows` →
  `wm_screenshot` → `wm_ocr` gives lines with position (prompt `[user@host -]$`),
  `examples/tools_list.json` generated from the live server

## Stage 3 — hand: mouse and keyboard (sway cursor + wtype) — verified live 26.12.2026
- `mouse.rs`: movement in Bezier steps via sway `seat <seat> cursor move dx dy`,
  click `cursor press|release buttonN` (double 80 ms); pointer position tracked
  in the process (`Mutex<Pointer>`); on the first move in the process
  `cursor set` to a corner of the output area (synchronisation — sway cannot be
  asked where the cursor is; without this the cursor missed by an unknown
  offset); **steps clamped to the output area** (`clamp_steps`) — a Bezier arc
  beyond the screen lost deltas through sway clamping `cursor move`
- `keyboard.rs`: `wtype` — combinations `-M ctrl -P l -p l -m ctrl` (`super` →
  `logo`), text `-d 12 -- <text>` (unicode per wtype keymap); no shell
- tools `wm_move`, `wm_click`, `wm_scroll`, `wm_type`, `wm_key` — no
  `unsupported`; argument validation **before** moving the cursor
- `launch.rs`: child streams (stdin/stdout/stderr) go down — the application
  does not write to the MCP server's stdout (JSON-RPC goes there) and does not
  hold the caller's pipe
- **scroll through `wlrctl pointer scroll dy dx`** (26.12.2026): sway 1.12 with
  wlroots 0.20 on `cursor press button4` sends `axis_value120 = ±1` instead of
  ±120 and the client barely scrolls (50 presses in kitty = 0 lines, in firefox
  21 lines). `wlrctl`: 120 units = kitty 7 lines, firefox 14, mousepad ~55;
  `count` = wheel clicks of 15 units
- **verified live (26.12.2026, the test laptop, sway 1.12 on DRM eDP-1 1366x768,
  seat0 capabilities 3)**: `wm_windows` (kitty + xmessage), `wm_ocr` (prompt
  `[user@host -]$`), `wm_type` + `wm_key Return` (`echo TEST_DRM_123` → OCR sees
  `TEST_DRM_123`), `wm_click` in the xmessage OK button → window disappears,
  `wm_key ctrl+d` (`cat > file` → file `abc123`), `wm_scroll` in kitty
  (`seq 1 300` → `up 10` = 8 lines)
- **note**: on sway headless (`WLR_BACKENDS=headless`) seat0 has capabilities 0 —
  clients do not get `wl_pointer`, so clicking does not work; it works on DRM
  (real devices). Clicking into an X11 window (Xwayland) also works
- **criterion (on the test laptop, with sway and wtype) — PASSED 26.12.2026**:
  firefox on sway DRM: `wm_ocr` finds the address bar "Search or enter address"
  (263,58 193x15) → `wm_click` (359,65) → `wm_type about:support` →
  `wm_key Return` → `wm_ocr` reads the page "Troubleshooting Information —
  Mozilla Firefox" (Name Firefox, Version 162.0.2, OS FreeBSD 15.1-RELEASE)

## Stage 4 — several screens and polishing ✔ (verified live 26.12.2026)
- **several outputs**: `screens.rs` + the output area (bounding box of outputs —
  cursor bounds); second output for testing: `swaymsg create_output` →
  `HEADLESS-1` 1920x1080 @ (1366,0); after the session `swaymsg output
  HEADLESS-1 unplug`
- **`wm_launch` with `screen`**: the output name is checked **before** starting
  the process (`bad_syntax`, nothing starts), the window, once found, goes
  through `move container to output`, and `window.screen` is verified; DSL
  `launch screen=NAME …`
- **`wm_place`** (new tool, REQUIREMENTS item 3 "window = a work tool"):
  `screen`, `floating`, `x,y` (global), `width,height` — measured order:
  floating → screen → size → position (`resize` moves a floating window); DSL
  `place <id|-> key=value …`
- **`wm_ocr` with `psm`** (0–13): `psm=6` sees the OK button in xmessage,
  default psm 3 and psm 11 did not see it; DSL `ocr <id|-> [path|-] [psm]`
- **corrections from live measurement**: `windows.rs` — floating windows are
  `floating_con` (not `con`, earlier they disappeared from `wm_windows`),
  `screen` inherited from the workspace (the window has no `output` field),
  `rect` global without summing (summing gave 4098 instead of 1366 on the
  second output); OCR `conf` as f64 rounded to 0.1; `pid: 0` (Xwayland) does not
  match a window
- **`examples/agent_session.md`** — a full session with real responses:
  screens → `launch screen=HEADLESS-1 kitty` → text + Return → OCR → xmessage →
  screenshot → OCR psm 6 → click the OK button → window disappears → `place` →
  scroll
- **criterion (on the test laptop) — PASSED**: two outputs (`swaymsg create_output`
  → HEADLESS-1), window opened on the second screen (`launch screen=HEADLESS-1
  kitty` → window id 18: `screen:"HEADLESS-1"`, x=1366, 1920x1080), `wm_windows`
  shows `screen` correctly (also the filter `wm_windows {screen:"HEADLESS-1"}`
  and `wm_windows` after moving with `place`)
- `cargo test --release` 20 passed; `--selftest` all OK

## Later (when needed)
- `wm_ocr` crop and scale (`region`, `scale`) — live-measured on 26.12.2026
  (Interia cookie panel: white text on green, 1366x768; crop 800x120 and 3×
  enlargement → `psm 6` reads the button; lines come back relative to the window)
- `wm_map` — click map of known page dialogs (cookie consents, Firefox popups):
  JSONL entries matched by window title / OCR lines, appended as `hint` to
  `wm_windows` and `wm_ocr`
- application profiles (window on start, size), action queue, action history,
  clipboard.
