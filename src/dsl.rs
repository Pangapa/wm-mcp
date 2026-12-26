//! The agent action DSL — one text line → Action (docs/PROTOCOL.md §2).
//!
//! DSL coordinates are **relative to the window** (0,0 = the window's top-left corner).
//! Instead of a window number you may pass `-` (or nothing, where allowed) = the focused window.

use crate::error::{Error, Result};
use crate::protocol::Action;

/// Split a line into tokens; double quotes group spaces.
fn tokens(s: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_content = false;
    for ch in s.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_content = true;
            }
            ' ' | '\t' if !in_quotes => {
                if has_content {
                    out.push(std::mem::take(&mut cur));
                    has_content = false;
                }
            }
            c => {
                cur.push(c);
                has_content = true;
            }
        }
    }
    if in_quotes {
        return Err(Error::bad_syntax("unclosed quote"));
    }
    if has_content {
        out.push(cur);
    }
    Ok(out)
}

fn int_i32(tok: &str, what: &str) -> Result<i32> {
    tok.parse::<i32>()
        .map_err(|_| Error::bad_syntax(format!("{what}: not a number ('{tok}')")))
}

fn int_u64(tok: &str, what: &str) -> Result<u64> {
    tok.parse::<u64>()
        .map_err(|_| Error::bad_syntax(format!("{what}: not a window id ('{tok}')")))
}

/// `-` or nothing = the focused window (None); otherwise a window number.
fn opt_id(tok: Option<&String>, what: &str) -> Result<Option<u64>> {
    match tok.map(|s| s.as_str()) {
        None | Some("-") => Ok(None),
        Some(s) => Ok(Some(int_u64(s, what)?)),
    }
}

fn button(tok: Option<&String>) -> Result<u8> {
    let v = match tok {
        None => 1,
        Some(s) => s
            .parse::<u8>()
            .map_err(|_| Error::bad_syntax(format!("click: button is not a number ('{s}')")))?,
    };
    if !(1..=3).contains(&v) {
        return Err(Error::bad_syntax(format!("click: button must be 1–3 ({v})")));
    }
    Ok(v)
}

fn clicks(tok: Option<&String>) -> Result<u8> {
    let v = match tok {
        None => 1,
        Some(s) => s
            .parse::<u8>()
            .map_err(|_| Error::bad_syntax(format!("click: click count is not a number ('{s}')")))?,
    };
    if !(1..=3).contains(&v) {
        return Err(Error::bad_syntax(format!(
            "click: click count must be 1–3 ({v})"
        )));
    }
    Ok(v)
}

/// Parse one DSL line into an action.
pub fn parse(line: &str) -> Result<Action> {
    let t = line.trim();
    if t.is_empty() {
        return Err(Error::bad_syntax("empty line"));
    }
    if t.starts_with('#') {
        return Err(Error::bad_syntax("a comment, not an action"));
    }
    let tok = tokens(t)?;
    let command = tok[0].as_str();
    match command {
        "screens" => {
            if tok.len() != 1 {
                return Err(Error::bad_syntax("screens: takes no arguments"));
            }
            Ok(Action::Screens)
        }
        "windows" => {
            if tok.len() > 2 {
                return Err(Error::bad_syntax("windows: only an optional screen name"));
            }
            Ok(Action::Windows { screen: tok.get(1).cloned() })
        }
        "focus" => {
            if tok.len() != 2 {
                return Err(Error::bad_syntax("focus: give a window id (focus 12)"));
            }
            Ok(Action::Focus { id: Some(int_u64(&tok[1], "focus")?) })
        }
        "launch" => {
            // launch [screen=NAME] program [args...]
            let mut i = 1;
            let mut screen = None;
            if let Some(t) = tok.get(i) {
                if let Some(w) = t.strip_prefix("screen=") {
                    if w.is_empty() {
                        return Err(Error::bad_syntax("launch: screen= without an output name"));
                    }
                    screen = Some(w.to_string());
                    i += 1;
                }
            }
            if tok.len() <= i {
                return Err(Error::bad_syntax(
                    "launch: give a program (launch firefox; with a screen: launch screen=HEADLESS-1 firefox)",
                ));
            }
            Ok(Action::Launch {
                program: tok[i].clone(),
                args: tok[i + 1..].to_vec(),
                screen,
            })
        }
        "place" => {
            // place <id|-> screen=N | floating=on|off | x=N y=N | width=N height=N
            if tok.len() < 3 {
                return Err(Error::bad_syntax(
                    "place: place <id|-> [screen=N] [floating=on|off] [x=N] [y=N] [width=N] [height=N]",
                ));
            }
            let id = opt_id(tok.get(1), "place")?;
            let (mut screen, mut floating) = (None, None);
            let (mut x, mut y, mut width, mut height) = (None, None, None, None);
            for t in &tok[2..] {
                let (key, value) = t.split_once('=').ok_or_else(|| {
                    Error::bad_syntax(format!("place: expected key=value (got '{t}')"))
                })?;
                match key {
                    "screen" => {
                        if value.is_empty() {
                            return Err(Error::bad_syntax("place: screen= without an output name"));
                        }
                        screen = Some(value.to_string());
                    }
                    "floating" => {
                        floating = Some(match value {
                            "on" | "true" | "1" => true,
                            "off" | "false" | "0" => false,
                            other => {
                                return Err(Error::bad_syntax(format!(
                                    "place: floating=on|off (got '{other}')"
                                )))
                            }
                        })
                    }
                    "x" => x = Some(int_i32(value, "place x")?),
                    "y" => y = Some(int_i32(value, "place y")?),
                    "width" => width = Some(int_i32(value, "place width")?),
                    "height" => height = Some(int_i32(value, "place height")?),
                    other => {
                        return Err(Error::bad_syntax(format!(
                            "place: unknown field '{other}' (screen, floating, x, y, width, height)"
                        )))
                    }
                }
            }
            Ok(Action::Place { id, screen, floating, x, y, width, height })
        }
        "click" => {
            if tok.len() < 4 || tok.len() > 6 {
                return Err(Error::bad_syntax(
                    "click: click <id|-> <x> <y> [button 1-3] [clicks 1-3]",
                ));
            }
            Ok(Action::Click {
                id: opt_id(tok.get(1), "click")?,
                x: int_i32(&tok[2], "click x")?,
                y: int_i32(&tok[3], "click y")?,
                button: button(tok.get(4))?,
                clicks: clicks(tok.get(5))?,
            })
        }
        "move" => {
            if tok.len() < 4 || tok.len() > 5 {
                return Err(Error::bad_syntax("move: move <id|-> <x> <y> [time_ms]"));
            }
            let time = match tok.get(4) {
                None => None,
                Some(s) => {
                    let v = s
                        .parse::<u32>()
                        .map_err(|_| Error::bad_syntax(format!("move: time_ms is not a number ('{s}')")))?;
                    if v == 0 || v > 10_000 {
                        return Err(Error::bad_syntax(format!("move: time_ms 1–10000 ({v})")));
                    }
                    Some(v)
                }
            };
            Ok(Action::Move {
                id: opt_id(tok.get(1), "move")?,
                x: int_i32(&tok[2], "move x")?,
                y: int_i32(&tok[3], "move y")?,
                time_ms: time,
            })
        }
        "scroll" => {
            if tok.len() != 6 {
                return Err(Error::bad_syntax(
                    "scroll: scroll <id|-> <x> <y> <up|down|left|right> <count 1-50>",
                ));
            }
            let count = tok[5]
                .parse::<u8>()
                .map_err(|_| Error::bad_syntax(format!("scroll: count is not a number ('{}')", tok[5])))?;
            if count == 0 || count > 50 {
                return Err(Error::bad_syntax(format!("scroll: count must be 1–50 ({count})")));
            }
            Ok(Action::Scroll {
                id: opt_id(tok.get(1), "scroll")?,
                x: int_i32(&tok[2], "scroll x")?,
                y: int_i32(&tok[3], "scroll y")?,
                direction: tok[4].clone(),
                count,
            })
        }
        "type" => {
            // the rest of the line verbatim; quotes may hold spaces
            let rest = t[command.len()..].trim();
            if rest.is_empty() {
                return Err(Error::bad_syntax("type: give the text (type \"hello\")"));
            }
            let text = if rest.starts_with('"') {
                if !rest.ends_with('"') || rest.len() < 2 {
                    return Err(Error::bad_syntax("type: unclosed quote"));
                }
                rest[1..rest.len() - 1].to_string()
            } else {
                rest.to_string()
            };
            Ok(Action::Type { text })
        }
        "key" => {
            if tok.len() != 2 {
                return Err(Error::bad_syntax("key: give one key (key ctrl+l)"));
            }
            Ok(Action::Key { key: tok[1].clone() })
        }
        "screenshot" => {
            if tok.len() < 2 || tok.len() > 3 {
                return Err(Error::bad_syntax("screenshot: screenshot <id|-> [path]"));
            }
            Ok(Action::Screenshot {
                id: opt_id(tok.get(1), "screenshot")?,
                path: tok.get(2).cloned(),
            })
        }
        "ocr" => {
            // ocr <id|-> [path|-] [psm 0-13] [region=x,y,w,h] [scale=1-4]
            if tok.len() < 2 {
                return Err(Error::bad_syntax("ocr: ocr <id|-> [path|-] [psm 0-13] [region=x,y,w,h] [scale=1-4]"));
            }
            let id = opt_id(tok.get(1), "ocr")?;
            let path = match tok.get(2).map(|s| s.as_str()) {
                None | Some("-") => None,
                Some(s) if s.contains('=') => None,
                Some(s) => Some(s.to_string()),
            };
            let psm = match tok.get(3) {
                None => None,
                Some(s) if s.contains('=') => None,
                Some(s) => {
                    let v = s
                        .parse::<u8>()
                        .map_err(|_| Error::bad_syntax(format!("ocr: psm is not a number ('{s}')")))?;
                    if v > 13 {
                        return Err(Error::bad_syntax(format!("ocr: psm 0–13 (got {v})")));
                    }
                    Some(v)
                }
            };
            let mut region = None;
            let mut scale = None;
            for s in tok.iter().skip(3) {
                if !s.contains('=') {
                    continue;
                }
                let (key, value) = s.split_once('=').unwrap_or((s.as_str(), ""));
                match key {
                    "region" => region = Some(crate::crop::parse_region(value)?),
                    "scale" => {
                        let v = value.parse::<u8>().map_err(|_| {
                            Error::bad_syntax(format!("ocr: scale is not a number ('{value}')"))
                        })?;
                        crate::crop::check_scale(v)?;
                        scale = Some(v);
                    }
                    other => {
                        return Err(Error::bad_syntax(format!(
                            "ocr: unknown key '{other}' (region, scale)"
                        )))
                    }
                }
            }
            Ok(Action::Ocr { id, path, psm, region, scale })
        }
        "map" => {
            // map [phrase...] — click-map entries (no phrase = all)
            let query = if tok.len() > 1 {
                Some(tok[1..].join(" "))
            } else {
                None
            };
            Ok(Action::Map { query })
        }
        other => Err(Error::bad_syntax(format!(
            "unknown DSL command '{other}' (screens, windows, focus, launch, place, click, move, scroll, type, key, screenshot, ocr, map)"
        ))),
    }
}
