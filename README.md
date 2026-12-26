> **Status: experimental / test build — not production.**
>
> This is a working sketch published for testing and reading, not a supported product. It was built and measured on one machine: FreeBSD 15.1, sway 1.12 (wlroots 0.20), Rust 1.98.
>
> - sway/wlroots Wayland sessions only — no X11, nothing for GNOME/KDE/cosmic;
> - expect rough edges, missing features and breaking changes; no stability or compatibility promises;
> - nothing here is audited. It lets an AI agent move your mouse, type on your keyboard and take screenshots — run it in a session you are willing to hand over. Use at your own risk.
>
> Issues and pull requests are welcome, but nobody promises a response time.

# WM_MCP — a desktop for the agent

A light window manager where an **AI agent sees and moves windows like a human**:
a list of windows with geometry, launching applications, focus, mouse, keyboard,
a screenshot of a single window and OCR of that window — all through **one MCP
server**. No bash, no X11, no big compositor rewritten from scratch.

- **Window engine**: sway 1.12 (Wayland; from FreeBSD ports `sway-1.12`) — IPC with
  window geometry, multiple outputs and cursor control (`seat cursor move/press`);
  the keyboard is injected by `wtype` (sway's Wayland virtual keyboard).
- **Agent layer**: this project — `wm_mcp`, one small binary server in Rust.
- **Platform**: FreeBSD 15.1 (developed and measured on a FreeBSD test laptop),
  Rust 1.98, `grim` (screenshot), `tesseract` (OCR), `wlrctl` (scroll),
  `ffmpeg` (OCR crop and scale).
- **License**: MIT.

## What it does (and what it does not)

It does: screens, windows (id, `app_id`, title, x, y, width, height, focus, screen),
window focus, launching applications (one way — an MCP tool, not `bash`), mouse
movement with human-like logic (Bezier curve + jitter + time), click, scroll,
typing text and keys (virtual keyboard), a screenshot of **one window**, OCR of
**that window** (with an optional crop and scale of a window region), and a click
map of known page popups (`wm_map`).

It does not do: its own compositor, window decorations, panels, wallpapers,
animations. Windows are laid out the way sway wants (tiling or floating). There
are no hundreds of options.

## Requirements (FreeBSD)

```sh
pkg install sway grim tesseract wtype wlrctl ffmpeg   # sway-1.12, grim, tesseract-5.5, wtype, wlrctl, ffmpeg
pkg install rust                                      # rustc 1.98 (or rustup)
```

Sway needs a Wayland session (here: `seatd` + `sway` on a test account).
The screenshot, OCR, scroll and crop helpers are processes invoked without a
shell (`Command::new`): `grim` (wlr-screencopy), `tesseract`, `wtype`, `wlrctl`
and `ffmpeg`. If one of them is missing, only the tools that need it return an
error; the rest works.

## Quick start

```sh
cargo build --release            # binary: target/release/wm_mcp
target/release/wm_mcp --selftest # logic tests without a compositor
target/release/wm_mcp --mcp      # MCP server (stdio, JSON-RPC 2.0)
target/release/wm_mcp --windows  # peek at windows directly (debug)
target/release/wm_mcp --screens  # peek at screens directly (debug)
target/release/wm_mcp --dsl 'windows'  # run one DSL line
target/release/wm_mcp --version  # version
```

Running the server inside an agent (example MCP configuration):

```json
{ "mcpServers": { "wm": { "command": "/path/to/wm-mcp/target/release/wm_mcp", "args": ["--mcp"] } } }
```

The server reads `SWAYSOCK` (or `$XDG_RUNTIME_DIR/sway-ipc.<uid>.sock`) and
`WAYLAND_DISPLAY` from the environment — it must run inside the sway session.

## Project tree

```
wm_mcp/
├── Cargo.toml
├── LICENSE                    MIT
├── README.md                  this file
├── docs/
│   ├── REQUIREMENTS.md        what we need — the requirements list
│   ├── ARCHITECTURE.md        building blocks and who talks to whom (why sway)
│   ├── PROTOCOL.md            what goes to the agent: data model + action DSL
│   ├── TOOLS.md               MCP tools: name, parameters, response
│   ├── RULES.md               code rules: function = file, test, measurement
│   └── ROADMAP.md             stages 0–4 with "it works" criteria
├── src/                       (each function = its own file)
│   ├── main.rs                entry: --mcp, --selftest, --windows, --version
│   ├── lib.rs                 module list
│   ├── error.rs               Error (code + message) and Result
│   ├── protocol.rs            types: Screen, Window, Rect, ToolResult, Action
│   ├── dsl.rs                 agent action DSL: parsing and translation to Action
│   ├── motion.rs              human-like movement: Bezier, jitter, timed steps
│   ├── sway.rs                sway IPC client (i3-ipc frame, socket)
│   ├── windows.rs             parsing the sway tree → Vec<Window>
│   ├── screens.rs             parsing sway outputs → Vec<Screen>
│   ├── focus.rs               window focus (sway [con_id=N] focus)
│   ├── launch.rs              launching an application (Command, no shell)
│   ├── mouse.rs               pointer: stepped move, click, scroll (sway cursor)
│   ├── keyboard.rs            keyboard: text, keys (wtype)
│   ├── screenshot.rs          window screenshot (grim -g x,y WxH)
│   ├── ocr.rs                 window OCR (tesseract, pol+eng)
│   ├── crop.rs                OCR crop and scale (ffmpeg crop + scale)
│   ├── map.rs                 click map: known page popups and hints
│   ├── actions.rs             dispatcher: Action → result (ToolResult)
│   ├── mcp.rs                 MCP server: stdio JSON-RPC 2.0, tools/list, tools/call
│   └── selftest.rs            logic tests without a compositor
├── examples/
│   ├── tools_list.json        tools/list response (for verification)
│   ├── dsl.txt                DSL action examples
│   └── agent_session.md       a full agent session with real responses
└── tests/
    └── protocol.rs            integration tests (frames, parsing, DSL)
```

## MCP tools (summary; full descriptions in `docs/TOOLS.md`)

| tool | what it does | stage |
| --- | --- | --- |
| `wm_screens` | screens: id, x, y, width, height, active | 1 |
| `wm_windows` | windows: id, app_id, title, geometry, focus, screen | 1 |
| `wm_focus` | window focus (`id`) | 1 |
| `wm_launch` | launch an application (`program`, `args`, `screen`) | 1 |
| `wm_click` | click in a window (x, y relative to the window, `button`, `clicks`) | 3 |
| `wm_move` | mouse move with human-like logic (target x,y, `time_ms`) | 3 |
| `wm_scroll` | scroll in a window (x, y, `direction`, `count`) | 3 |
| `wm_type` | type text into the focused window (`text`) | 3 |
| `wm_key` | press a key, e.g. `Return`, `ctrl+l` (`key`) | 3 |
| `wm_screenshot` | window screenshot to PNG (`path`) | 2 |
| `wm_ocr` | window OCR — text lines with x,y position (`psm`, `region`, `scale`) | 2 |
| `wm_place` | place a window: `screen`, `floating`, x, y, `width`, `height` | 4 |
| `wm_map` | click map: known page popups (`query`), entries and `hint` | 4 |

## License and repository

MIT (`LICENSE`). The code is developed locally (`git` in `~/wm-mcp`) and
published on GitHub as `wm-mcp` — a niche: a window manager for agents on
FreeBSD.
