# Agent session — from zero to a click (measured live, 26.12.2026)

the test laptop (FreeBSD 15.1, sway 1.12, wlroots 0.20.3). Two outputs:
`eDP-1` (1366x768) and a virtual `HEADLESS-1` (1920x1080, x=1366) created with
`swaymsg create_output` (after the session: `swaymsg output HEADLESS-1 unplug`).

Below are real responses (JSON shortened to the fields the agent reads).
Each step is either a DSL line (`wm_mcp --dsl '<line>'`) or the same MCP tool
(`wm_...`).

## 1. Where am I — screens and windows

```
screens       → wm_screens
```
```json
{"screens":[
  {"id":"eDP-1","x":0,"y":0,"width":1366,"height":768,"active":true},
  {"id":"HEADLESS-1","x":1366,"y":0,"width":1920,"height":1080,"active":true}
]}
```

## 2. An application on the second screen — no shell

```
launch screen=HEADLESS-1 kitty      → wm_launch {program:"kitty", screen:"HEADLESS-1"}
```
```json
{"pid":21165,"program":"kitty","window":{
  "id":18,"app_id":"kitty","title":"kitty","x":1366,"y":0,"width":1920,"height":1080,
  "screen":"HEADLESS-1","focused":false,"floating":false}}
```

`wm_launch` checks `screen` **before** starting the process (a wrong name =
`bad_syntax`, nothing starts; verified: `launch screen=NOPE xmessage` → error,
`pgrep` empty). An X11 window (Xwayland) has `pid: 0` in the sway tree, so for
xmessage `window` comes out `null` — the id is then taken from `windows`.

## 3. Keyboard and OCR (text in the window)

```
focus 18
type "echo SESSION_WM_OK"
key Return
ocr 18
```
```json
{"lines":[
  {"text":"[user@host -]$ echo SESSION_WM_OK","x":4,"y":12,"width":267,"height":15,"conf":88.0},
  {"text":"SESSION_WM_OK","x":2,"y":31,"width":98,"height":14,"conf":78.0},
  {"text":"[user@host -]$ |","x":4,"y":45,"width":125,"height":18,"conf":87.1}
]}
```
(This is the read after closing xmessage, when kitty is 1920 px wide; at 960 px
OCR read `SESSION_WM_0K` — it confuses `O` with `0`, that is tesseract, not the
command.)

## 4. An X11 window: screenshot, OCR with `psm=6`, click the button

```
launch xmessage -buttons OK:0 "Example session"    → window: null (Xwayland: pid 0 in the sway tree)
windows                                            → id 20, screen HEADLESS-1, x=2326, 960x1080
ocr 20 - 6                                         → psm 6 (default psm 3 does not see the button)
```
```json
{"path":"/tmp/wm_20.png","psm":6,"lines":[
  {"text":"session","x":86,"y":10,"width":34,"height":11,"conf":89.9},
  {"text":"OK","x":10,"y":1061,"width":41,"height":9,"conf":38.5}
]}
```
Center of "OK" = (10+41/2, 1061+9/2) ≈ **(30, 1065)** — relative to the window.

```
click 20 30 1065
```
```json
{"ok":true,"data":{"x":2356,"y":1065,"button":1,"clicks":1}}
```
After the click `windows` shows only kitty — xmessage is closed.

The first attempt at this click (xmessage id 19, the same point) **missed**:
the Bezier arc went beyond the screen, sway clamped `cursor move` to the layout
bounds and lost deltas. `mouse::clamp_steps` keeps the steps inside the output
area — after the fix the click hits (second run, id 20).

## 5. A floating window — position and size

```
place 15 floating=on width=700 height=800 x=1400 y=100
```
```json
{"window":{"id":15,"app_id":"firefox","x":1400,"y":100,"width":700,"height":800,
         "screen":"HEADLESS-1","floating":true}}
```
The order in `wm_place` matters (measured): `floating` → `screen` → size →
position. `resize` of a floating window moves the window, so a position set
before the size ran away (1500,100 → 1302,-23).

## 6. Scroll

```
scroll 18 300 400 up 10       → wlrctl pointer scroll -150 0
```
In kitty: `scroll … up 10` = `wlrctl pointer scroll -150 0` → 8 lines (measured
on window 13: the first OCR line 162 → 154). Calibration (26.12.2026, `count` =
15 wlrctl units): kitty 120 → 7 lines, firefox 120 → 14 lines, mousepad 120 →
~55 lines. Scroll through sway `cursor press button4–7` **does not work** in
this pair of versions (sway 1.12 + wlroots 0.20 sends `axis_value120 = ±1`) —
that is why `wlrctl`.

## 7. OCR crop and scale — a small button on a green bar

White text on a coloured bar is often lost by OCR of the whole window; a crop
of the region and 3× enlargement lets `psm 6` read it:

```
ocr 23 - 6 region=0,560,1366,208 scale=3
```
```json
{"path":"/tmp/wm_23.png","psm":6,"region":"0,560,1366,208","scale":3,
 "crop":{"x":0,"y":560,"width":1366,"height":208},"lines":[
  {"text":"GO TO THE SERVICE","x":896,"y":604,"width":159,"height":15,"conf":71.4}
]}
```
The crop uses `ffmpeg` (`crop=w:h:x:y,scale=iw*N:ih*N:flags=lanczos`) and the
line coordinates come back relative to the window (`x = origin_x + x'/scale`).
