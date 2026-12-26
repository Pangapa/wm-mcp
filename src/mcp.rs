//! The MCP server — stdio, JSON-RPC 2.0, tools `wm_*` (docs/TOOLS.md).
//!
//! Core methods: initialize, notifications/initialized, ping, tools/list,
//! tools/call. Every `tools/call` answer is a ToolResult (JSON) in
//! `result.content[0].text`; `isError` = !ok.

use crate::error::{Error, Result};
use crate::protocol::Action;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};

pub const MCP_PROTOCOL: &str = "2025-06-18";

/// The tool list with inputSchema (English descriptions and parameter names).
pub fn tools_list() -> Vec<Value> {
    let no_params = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    let id_prop = json!({ "type": "integer", "description": "window id from wm_windows (omit = the focused window)" });
    vec![
        json!({
            "name": "wm_screens",
            "description": "List of screens (outputs): id, x, y, width, height, active.",
            "inputSchema": no_params
        }),
        json!({
            "name": "wm_windows",
            "description": "List of windows on the desktop: id, app_id, title, global geometry (x,y,width,height), screen, focused, floating. Window ids for other tools come from here.",
            "inputSchema": { "type": "object", "properties": {
                "screen": { "type": "string", "description": "optional screen filter (output name, e.g. HDMI-A-1)" }
            }, "additionalProperties": false }
        }),
        json!({
            "name": "wm_focus",
            "description": "Give keyboard focus to the window with the given id.",
            "inputSchema": { "type": "object", "properties": {
                "id": { "type": "integer", "description": "window id from wm_windows" }
            }, "required": ["id"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_launch",
            "description": "Launch an application without a shell (Command::new, never bash) in the Wayland session. Returns the pid and the first window, if it came up in time (up to 3 s).",
            "inputSchema": { "type": "object", "properties": {
                "program": { "type": "string", "description": "program name or path, e.g. firefox" },
                "args": { "type": "array", "items": { "type": "string" }, "description": "program arguments (list)" },
                "screen": { "type": "string", "description": "which screen to move the window to (output name from wm_screens)" }
            }, "required": ["program"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_place",
            "description": "Place a window: move it to a screen (output name from wm_screens), enable/disable floating, set position (x,y global in px) and size (width,height in px). Position and size only for a floating window (tiles are laid out by sway).",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "screen": { "type": "string", "description": "output name, e.g. HEADLESS-1" },
                "floating": { "type": "boolean", "description": "true = floating, false = tiled" },
                "x": { "type": "integer", "description": "top-left corner, global (floating only)" },
                "y": { "type": "integer", "description": "top edge, global (floating only)" },
                "width": { "type": "integer", "description": "width in px (floating only)" },
                "height": { "type": "integer", "description": "height in px (floating only)" }
            }, "additionalProperties": false }
        }),
        json!({
            "name": "wm_move",
            "description": "Pointer movement (Bezier + jitter, like a human) to the point (x,y) relative to the window — sway cursor move in steps.",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "x": { "type": "integer", "description": "relative to the window (0 = left edge)" },
                "y": { "type": "integer", "description": "relative to the window (0 = top edge)" },
                "time_ms": { "type": "integer", "description": "movement time in ms (default ~300-900 ms)" }
            }, "required": ["x", "y"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_click",
            "description": "Click at (x,y) relative to the window: human-like movement first, then the sway button (press/release; clicks=2 = double click, 80 ms gap).",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "button": { "type": "integer", "description": "1 left (default), 2 middle, 3 right" },
                "clicks": { "type": "integer", "description": "1 (default), 2 double, 3 triple" }
            }, "required": ["x", "y"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_scroll",
            "description": "Wheel scroll at (x,y) relative to the window — wlrctl pointer scroll (up/down/left/right).",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "direction": { "type": "string", "enum": ["up", "down", "left", "right"] },
                "count": { "type": "integer", "description": "1-50 (default 3)" }
            }, "required": ["x", "y", "direction"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_type",
            "description": "Type text into the focused window (wtype — sway's Wayland virtual keyboard, unicode characters).",
            "inputSchema": { "type": "object", "properties": {
                "text": { "type": "string" }
            }, "required": ["text"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_key",
            "description": "Press a key or a combination (e.g. Return, ctrl+l, alt+Tab, super+r) — wtype, the Wayland virtual keyboard.",
            "inputSchema": { "type": "object", "properties": {
                "key": { "type": "string" }
            }, "required": ["key"], "additionalProperties": false }
        }),
        json!({
            "name": "wm_screenshot",
            "description": "Screenshot of one window to PNG (grim -g window geometry). No id = the focused window.",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "path": { "type": "string", "description": "PNG path (default /tmp/wm_<id>.png)" }
            }, "additionalProperties": false }
        }),
        json!({
            "name": "wm_ocr",
            "description": "OCR of one window (tesseract, pol+eng): text lines with x,y,width,height,conf — relative to the window. No id = the focused window (takes a screenshot if the file is missing). With region and scale it crops and enlarges before OCR (small button text, cookie consents: region=bottom bar, scale=3, psm=6) — coordinates come back relative to the window.",
            "inputSchema": { "type": "object", "properties": {
                "id": id_prop,
                "path": { "type": "string", "description": "an existing PNG (instead of taking a screenshot)" },
                "psm": { "type": "integer", "description": "tesseract Page Segmentation Mode 0–13 (default 3; 6 = one block — buttons of X11 dialogs, 11 = sparse text)" },
                "region": { "type": "string", "description": "crop of the window for OCR: \"x,y,w,h\" (relative to the window; the rest of the window is skipped). E.g. the bottom consent bar: \"0,560,1366,208\"" },
                "scale": { "type": "integer", "description": "crop upscale 1–4 (default 1). Small text (buttons, consents) reads well at 2–3; without region it scales the whole window" }
            }, "additionalProperties": false }
        }),
        json!({
            "name": "wm_map",
            "description": "Click map: known page windows (cookie consents, Firefox popups) — pattern, situation, words (OCR phrases), often (how often it shows up: once per profile, disabled in user.js, only after a restart…), click, where, after. Without query = all entries; with query = matching ones (domain, phrase). The same entries are appended by the server as `hint` to wm_windows and wm_ocr results when the window title or OCR lines match.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string", "description": "phrase: domain (example.org, news), a word from the panel (cookies, translate) — without = all entries" }
            }, "additionalProperties": false }
        }),
    ]
}

fn int_i32(args: &Value, name: &str) -> Result<i32> {
    args.get(name)
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .ok_or_else(|| Error::bad_syntax(format!("missing number '{name}'")))
}

fn opt_u64(args: &Value, name: &str) -> Result<Option<u64>> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| Error::bad_syntax(format!("'{name}' is not an integer"))),
    }
}

fn str_arg(args: &Value, name: &str) -> Result<String> {
    args.get(name)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| Error::bad_syntax(format!("missing text '{name}'")))
}

fn opt_str(args: &Value, name: &str) -> Option<String> {
    args.get(name).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn opt_i32(args: &Value, name: &str) -> Result<Option<i32>> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(|x| Some(x as i32))
            .ok_or_else(|| Error::bad_syntax(format!("'{name}' is not an integer"))),
    }
}

fn opt_bool(args: &Value, name: &str) -> Result<Option<bool>> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| Error::bad_syntax(format!("'{name}' is not true/false"))),
    }
}

fn opt_u8(args: &Value, name: &str) -> Result<Option<u8>> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_u64() {
            Some(x) if x <= 255 => Ok(Some(x as u8)),
            _ => Err(Error::bad_syntax(format!("'{name}' is not a number 0–255"))),
        },
    }
}

fn opt_u8_or(args: &Value, name: &str, default: u8) -> Result<u8> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_u64()
            .map(|x| x as u8)
            .ok_or_else(|| Error::bad_syntax(format!("'{name}' is not a number"))),
    }
}

/// Turn a tool name + arguments into an Action.
pub fn to_action(name: &str, args: &Value) -> Result<Action> {
    match name {
        "wm_screens" => Ok(Action::Screens),
        "wm_windows" => Ok(Action::Windows { screen: opt_str(args, "screen") }),
        "wm_focus" => Ok(Action::Focus { id: opt_u64(args, "id")? }),
        "wm_launch" => {
            let program = str_arg(args, "program")?;
            let arg_list = args
                .get("args")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            Ok(Action::Launch { program, args: arg_list, screen: opt_str(args, "screen") })
        }
        "wm_place" => Ok(Action::Place {
            id: opt_u64(args, "id")?,
            screen: opt_str(args, "screen"),
            floating: opt_bool(args, "floating")?,
            x: opt_i32(args, "x")?,
            y: opt_i32(args, "y")?,
            width: opt_i32(args, "width")?,
            height: opt_i32(args, "height")?,
        }),
        "wm_move" => Ok(Action::Move {
            id: opt_u64(args, "id")?,
            x: int_i32(args, "x")?,
            y: int_i32(args, "y")?,
            time_ms: match args.get("time_ms").and_then(|v| v.as_u64()) {
                None => None,
                Some(v) => Some(v as u32),
            },
        }),
        "wm_click" => Ok(Action::Click {
            id: opt_u64(args, "id")?,
            x: int_i32(args, "x")?,
            y: int_i32(args, "y")?,
            button: opt_u8_or(args, "button", 1)?,
            clicks: opt_u8_or(args, "clicks", 1)?,
        }),
        "wm_scroll" => Ok(Action::Scroll {
            id: opt_u64(args, "id")?,
            x: int_i32(args, "x")?,
            y: int_i32(args, "y")?,
            direction: str_arg(args, "direction")?,
            count: opt_u8_or(args, "count", 3)?,
        }),
        "wm_type" => Ok(Action::Type { text: str_arg(args, "text")? }),
        "wm_key" => Ok(Action::Key { key: str_arg(args, "key")? }),
        "wm_screenshot" => Ok(Action::Screenshot {
            id: opt_u64(args, "id")?,
            path: opt_str(args, "path"),
        }),
        "wm_ocr" => Ok(Action::Ocr {
            id: opt_u64(args, "id")?,
            path: opt_str(args, "path"),
            psm: opt_u8(args, "psm")?,
            region: match opt_str(args, "region") {
                Some(r) => Some(crate::crop::parse_region(&r)?),
                None => None,
            },
            scale: match opt_u8(args, "scale")? {
                Some(s) => {
                    crate::crop::check_scale(s)?;
                    Some(s)
                }
                None => None,
            },
        }),
        "wm_map" => Ok(Action::Map { query: opt_str(args, "query") }),
        other => Err(Error::bad_syntax(format!("unknown tool '{other}'"))),
    }
}

fn reply(id: Value, result: std::result::Result<Value, (i64, String)>) -> Value {
    match result {
        Ok(w) => json!({ "jsonrpc": "2.0", "id": id, "result": w }),
        Err((code, text)) => json!({
            "jsonrpc": "2.0", "id": id,
            "error": { "code": code, "message": text }
        }),
    }
}

fn handle(method: &str, params: &Value) -> std::result::Result<Value, (i64, String)> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "wm_mcp", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_list() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or((-32602, "tools/call: missing 'name'".to_string()))?;
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let result = match to_action(name, &args) {
                Ok(action) => crate::actions::execute(action),
                Err(e) => crate::protocol::ToolResult::error(e),
            };
            let text = serde_json::to_string(&result).unwrap_or_else(|_| "{}".to_string());
            let ok = result.ok;
            Ok(json!({
                "content": [ { "type": "text", "text": text } ],
                "isError": !ok
            }))
        }
        other => Err((-32601, format!("unknown method '{other}'"))),
    }
}

/// The stdio server loop. Returns 0 on EOF.
pub fn serve() -> i32 {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let reader = BufReader::new(stdin.lock());
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(t) {
            Ok(v) => v,
            Err(_) => {
                let resp = reply(Value::Null, Err((-32700, "does not parse as JSON".into())));
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
                continue;
            }
        };
        let id = request.get("id").cloned();
        let method = request
            .get("method")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let result = handle(method, &params);
        if id.is_none() {
            continue; // notification — no reply
        }
        let resp = reply(id.unwrap_or(Value::Null), result);
        if writeln!(out, "{resp}").is_err() {
            break;
        }
        let _ = out.flush();
    }
    0
}
