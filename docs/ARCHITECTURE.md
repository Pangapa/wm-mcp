# ARCHITECTURE — building blocks and who talks to whom

```
                       agent (Kora / another LLM)
                              │  MCP (stdio, JSON-RPC 2.0)
                              ▼
                     ┌─────────────────┐
                     │     wm_mcp      │   one Rust process
                     │  mcp.rs → actions│
                     └───┬──────┬──────┘
        sway IPC (unix)  │      │  Wayland (wl_seat/librt)
        get_tree/get_outputs    │  zwlr_virtual_pointer_v1
        [con_id=N] focus  │      │  zwlr_virtual_keyboard_v1
                          ▼      ▼
                     ┌─────────────────┐        ┌──────────┐
                     │   sway 1.12     │◄───────│ apps     │ (firefox, …)
                     │ (compositor)    │        └──────────┘
                     └───────┬─────────┘
                             │ wlr-screencopy (via grim -g)
                             ▼
                          window PNG ──► tesseract ──► lines (x, y, conf)
```

## Why sway and not our own compositor

- **Virtual keyboard and pointer** — sway has them
  (`sway/input/input-manager.c:9-10,336,368,432,438`), labwc does not
  (`labwc/src/input/` has no `virtual-keyboard.c`). Without this we cannot type
  a single letter in Wayland.
- **IPC with window geometry** — sway reports a JSON tree (`get_tree`): `rect`,
  `app_id`, `focused`, `output`. `wlr-foreign-toplevel-management` (which labwc
  has) gives neither the position nor the size of a window.
- **Several outputs** — `get_outputs` with `x,y,width,height` and an active flag.
- **Light** — sway is one small compositor from ports, not 45 thousand lines of
  our own graphics library.

## Module breakdown (each function = one Rust file)

| file | responsibility | dependency |
| --- | --- | --- |
| `error.rs` | `Error { code, message }`, `Result<T>` | — |
| `protocol.rs` | types exchanged with the agent: `Screen`, `Window`, `Rect`, `ToolResult`, `Action` | serde |
| `dsl.rs` | DSL parser (one line) → `Action` | protocol |
| `motion.rs` | human-like movement: Bezier curve, jitter, number of steps and timings | — |
| `sway.rs` | i3-ipc frame (type + length + JSON), socket, `request`/`command` | serde_json |
| `windows.rs` | sway tree → `Vec<Window>` (`con` + `floating_con`; screen from the parent) | protocol, sway |
| `screens.rs` | `get_outputs` → `Vec<Screen>`, output area (bounding box of outputs for the cursor) | protocol, sway |
| `focus.rs` | focus, move to screen, floating on/off, position, size, screen check | sway |
| `launch.rs` | `Command::new(program)` with the Wayland env, returns `pid` and window | protocol |
| `mouse.rs` | pointer: stepped move (`cursor move`, clamped to the area), click (`cursor press/release`), scroll (`wlrctl pointer scroll`) | motion, sway, screens |
| `keyboard.rs` | keyboard: wtype (`-M/-m`, `-P/-p`, text `-d 12 --`) | — |
| `screenshot.rs` | `grim -g "x,y WxH" path` → PNG path | — |
| `ocr.rs` | `tesseract path stdout -l pol+eng tsv` → lines with x,y,conf | protocol |
| `crop.rs` | OCR crop and scale: ffmpeg `crop`/`scale` → lines back in window coordinates | ocr |
| `map.rs` | click map: JSONL entries, matching by window title / OCR lines, hints | — |
| `actions.rs` | dispatcher: `Action` → result `ToolResult` (appends `hint` from the click map) | all |
| `mcp.rs` | stdio loop: `initialize`, `tools/list`, `tools/call` | all |
| `selftest.rs` | `--selftest`: checks logic without a compositor | motion, sway, windows, dsl |
| `main.rs` | flags: `--mcp`, `--selftest`, `--windows`, `--screens`, `--dsl`, `--version` | all |

## Flow rule

1. The agent calls an MCP tool (JSON-RPC) or passes a DSL line.
2. `mcp.rs` maps the tool name to an `Action` (`protocol.rs`).
3. `Action` goes to the owner of the function (sway / mouse / keyboard /
   screenshot / OCR / map).
4. Everything comes back as `ToolResult { ok, data, error }` — one JSON shape,
   no exceptions. An error is also a result (`ok:false`,
   `error:{code, message}`).

## Limitations and pitfalls (so we do not guess twice)

- `sway IPC`: socket in `$SWAYSOCK`; frame: `"i3-ipc"` (6 B) + `len: u32 LE` +
  `type: u32 LE` + JSON. Type 0 = RUN_COMMAND, 1 = GET_WORKSPACES, 4 = GET_TREE,
  3 = GET_OUTPUTS. Response: the same frame (the first 14 B are the header).
- `get_tree` returns window leaves in `nodes` (tiled) and `floating_nodes` — a
  leaf has `type = "con"` (tiling) or `type = "floating_con"` (floating —
  verified on sway 1.12); containers (`type = "workspace"`/`"output"`) are not
  windows.
- **`rect` in sway 1.12 is already global** (output layout): on the second
  output (HEADLESS-1 from x=1366) the workspace and the window have
  `rect.x = 1366`, tiles next to each other 0 and 683. Summing over parents
  counted 1366 three times (4098 instead of 1366 — measured 26.12.2026), so we
  take the node's `rect`. The window's `screen` is inherited: the `output` node
  has `name`, the workspace has the `output` field.
- **Mouse: sway IPC, not our own Wayland pointer.** sway has
  `seat <seat> cursor` (sway/commands/seat/cursor.c): `move dx dy` (relative),
  `set x y` (jump in layout pixels), `press|release buttonN`. Absolute movement
  = a sequence of Bezier steps from `motion.rs` sent as `cursor move` deltas;
  we track the position in the process (`mouse.rs`, `Mutex<Pointer>`), on the
  first move `cursor set` to a corner of the output area, **steps clamped to
  the output area** (`mouse::clamp_steps`) — sway clamps `cursor move` to the
  layout bounds and an arc beyond the screen lost deltas (the click missed).
- **Scroll: `wlrctl pointer scroll dy dx`**, not sway `button4–7`: sway 1.12
  with wlroots 0.20 on `cursor press button4` sends `axis_value120 = ±1`
  (instead of ±120), so the client barely scrolls (50 presses in kitty = 0
  lines). `wlrctl` (wlr-virtual-pointer, source "finger") works: 120 units =
  kitty 7 lines, firefox 14, mousepad ~55 (26.12.2026).
- **Keyboard: `wtype`.** sway has `zwp_virtual_keyboard_v1`, and `wtype` from
  ports types text (`-d 12 -- <text>`, unicode per wtype keymap) and keys
  (`-M ctrl -P l -p l -m ctrl`, `super` → `logo`). No shell, with env
  `WAYLAND_DISPLAY`/`XDG_RUNTIME_DIR`.
- **Floating window: the order of sway commands matters.** `floating enable` →
  `move container to output` → `resize set width W px height H px` →
  `move absolute position x y px`: `resize` moves a floating window, so a
  position before the size ran away (1500,100 → 1302,-23, measured).
- **OCR: `psm`.** tesseract's default psm (3) does not see buttons of X11
  dialogs (xmessage); `--psm 6` does. `conf` computed as f64 and rounded to 0.1
  (f32 gave `85.19999694824219` in JSON).
- **OCR crop: ffmpeg, then coordinates back to the window.** `crop=w:h:x:y`,
  scaled with `scale=iw*N:ih*N:flags=lanczos`; `x = origin_x + x'/scale`,
  `y = origin_y + y'/scale` — lines always come back relative to the window.
  `scale` > 1 without `region` on an existing PNG is `bad_syntax`.
- **Click map (`wm_map`)**: JSONL entries matched against the window title and
  OCR lines; the server appends matching entries as `hint` to `wm_windows` and
  `wm_ocr` results. A missing file is not an error (zero hints). Path: `WM_MAP`
  (env) → `~/.config/wm_mcp/click-map.jsonl`.
- `grim -g` takes `"x,y WxH"` (space, not comma) — verified live.
- **Second output for tests**: `swaymsg create_output` (HEADLESS-1
  1920x1080 @1366,0); after the session `swaymsg output HEADLESS-1 unplug`.
