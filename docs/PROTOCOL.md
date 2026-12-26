# PROTOCOL — what goes to the agent (data model + DSL)

## 1. Data model (JSON, tool response)

Every tool answers with the same shape:

```json
{ "ok": true, "data": { … } }
{ "ok": false, "error": { "code": "missing_component", "message": "SWAYSOCK is not set" } }
```

### Screen (`Screen`)

| field | type | meaning |
| --- | --- | --- |
| `id` | string | sway output name, e.g. `HDMI-A-1`, `eDP-1`, `WL-1` |
| `x`, `y` | i32 | position of the top-left corner in the output layout |
| `width`, `height` | i32 | logical size in pixels (px) |
| `active` | bool | whether the output is active |

### Window (`Window`)

| field | type | meaning |
| --- | --- | --- |
| `id` | u64 | sway `con_id` (stable within a session) |
| `app_id` | string | e.g. `firefox`, `org.gnome.Terminal` |
| `title` | string | window title (may be empty) |
| `x`, `y` | i32 | window top-left corner, **global** (in the output layout) |
| `width`, `height` | i32 | window size (px) |
| `screen` | string | `id` of the screen the window stands on |
| `focused` | bool | whether the window has keyboard focus |
| `floating` | bool | floating (true) or tiled (false) |

### Simple action result

| action | `data` |
| --- | --- |
| `wm_focus` | `{ "id": 12, "focused": true }` |
| `wm_launch` | `{ "pid": 4711, "program": "firefox", "window": {...} \| null }` |
| `wm_place` | `{ "window": {...} }` (window after the change: screen, floating, x, y, width, height) |
| `wm_click` / `wm_scroll` | `{ "x": 700, "y": 450, "button": 1, "clicks": 1 }` / `{ "x": 700, "y": 450, "direction": "down", "count": 5 }` |
| `wm_type` | `{ "chars": 12 }` |
| `wm_key` | `{ "key": "ctrl+l" }` |
| `wm_screenshot` | `{ "path": "/tmp/wm_12.png", "width": 1280, "height": 720 }` |
| `wm_ocr` | `{ "path": "…", "lines": [ { "text": "…", "x": 12, "y": 34, "width": 80, "height": 16, "conf": 91.5 } ], "psm": 6 }` (`psm` only when given; with `region`/`scale` also `region`, `scale` and `crop`) |
| `wm_map` | `{ "count": 2, "path": "…", "entries": [ { "pattern": "…", "situation": "…", "words": ["…"], "click": ["…"], "where": "…", "after": ["…"], "often": "…", "measurement": "…", "matched": "word: cookies" } ] }` |

`screen` in `Window` is the output name from `wm_screens` (inherited from the
workspace in the sway tree — the window itself has no `output` field).

When a window title or OCR lines match an entry of the click map (`wm_map`),
`wm_windows` and `wm_ocr` results also carry `hint` — a list of matching map
entries (up to 4).

## 2. Action DSL — one text line (for the agent)

The DSL is input readable for a human and an LLM; `dsl.rs` translates it
**1:1** into an `Action` (the same as an MCP tool). One line = one action.

```
screens                              → list of screens
windows                              → list of windows
windows HEADLESS-1                   → list of windows on an output
focus 12                             → focus window id 12
place 12 screen=HEADLESS-1           → move window 12 to an output
place 12 floating=on x=1500 y=100 width=700 height=800
launch firefox -private-window https://example.com
launch screen=HEADLESS-1 kitty       → launch and move the window to an output
click 12 340 210                     → click in window 12 at a window-relative point
click 12 340 210 3                   → right button
click 12 340 210 1 2                 → double click
move 12 340 210                      → move the pointer (Bezier+jitter) to (340,210) in window 12
scroll 12 340 210 down 5             → 5 wheel clicks down (wlrctl pointer scroll)
type "hello world"                   → type into the focused window
key ctrl+l                           → press a key combination
screenshot 12                        → screenshot of window 12 → /tmp/wm_12.png
ocr 12                               → OCR of window 12 (lines with x,y,conf)
ocr 12 - 6                           → OCR with psm 6 (file `-` = take a screenshot; 6 = text block)
```

DSL rules:
- **an empty line and `#` are a comment**; an unknown command = error `bad_syntax`.
- **the window number** is the `id` from `wm_windows`; no number = the focused
  window (use `-` where an id is expected).
- **DSL coordinates are relative to the window** (0,0 = window top-left corner),
  not the screen — the agent does not need to add the window's `x,y` to the
  point, `wm_mcp` does it. Exception: `place … x=N y=N` — global position
  (output layout, as in `wm_screens`).
- **`key=value` fields** in `launch` (`screen=`) and `place` (`screen=`,
  `floating=on|off`, `x=`, `y=`, `width=`, `height=`); `x` and `y` together,
  `width` and `height` together.
- **text** in quotes may contain spaces; without quotes — up to the end of the
  line.
- **`psm` in `ocr`**: third token after `path` (0–13); `-` instead of a file =
  take a screenshot. Optional `region=x,y,w,h` and `scale=1-4` crop and enlarge
  before OCR.
- **`scroll` direction**: `up`, `down`, `left`, `right`; `count` 1–50.

## 3. Error shape (codes)

| code | when |
| --- | --- |
| `missing_component` | no sway/`SWAYSOCK`/Wayland, no `grim`, no `tesseract`, no `wtype`, no `wlrctl`, no `ffmpeg` |
| `no_window` | there is no window with that `id` |
| `unsupported` | reserved: feature not implemented yet (unused by the code) |
| `bad_syntax` | the DSL does not parse; bad `psm`; unknown `screen`; `x,y`/`width,height` without a floating window |
| `sway_error` | sway IPC returned `success:false` |
| `process_error` | `Command` did not start / exited with an error |

## 4. Example full exchange (tools/call)

Request:

```json
{ "jsonrpc":"2.0", "id":7, "method":"tools/call",
  "params": { "name":"wm_windows", "arguments": {} } }
```

Response:

```json
{ "jsonrpc":"2.0", "id":7, "result": { "content": [ { "type":"text",
  "text":"{\"ok\":true,\"data\":{\"windows\":[{\"id\":12,\"app_id\":\"firefox\",\"title\":\"Mozilla Firefox\",\"x\":0,\"y\":0,\"width\":1280,\"height\":742,\"screen\":\"eDP-1\",\"focused\":true,\"floating\":false}]}}" } ] } }
```

(The `result.content[0].text` content is the JSON from section 1 — exactly as
`ToolResult` returns it.)
