//! sway outputs → a list of screens (get_outputs).

use crate::error::Result;
use crate::protocol::Screen;
use serde_json::Value;

/// Parse the sway outputs array (`[{"name":"eDP-1","active":true,"rect":{...}}]`).
pub fn screens_from_json(outputs: &Value) -> Vec<Screen> {
    let mut result = Vec::new();
    let list = match outputs.as_array() {
        Some(l) => l,
        None => return result,
    };
    for w in list {
        let id = w
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        let rect = w.get("rect");
        let field = |p: &str| -> i32 {
            rect.and_then(|r| r.get(p))
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32
        };
        result.push(Screen {
            id,
            x: field("x"),
            y: field("y"),
            width: field("width"),
            height: field("height"),
            active: w.get("active").and_then(|v| v.as_bool()).unwrap_or(false),
        });
    }
    result
}

/// Screens from live sway.
pub fn screens() -> Result<Vec<Screen>> {
    let json = crate::sway::outputs()?;
    Ok(screens_from_json(&json))
}

/// The output layout area (bounding box of all screens) — sway keeps the
/// cursor inside it (`wlr_cursor_move` clamps to the layout bounds).
pub fn area() -> Result<Option<crate::protocol::Rect>> {
    Ok(area_of_screens(&screens()?))
}

/// Bounding box of a screen list (pure — testable without sway).
pub fn area_of_screens(screens: &[Screen]) -> Option<crate::protocol::Rect> {
    let first = screens.first()?;
    let (mut x0, mut y0) = (first.x, first.y);
    let (mut x1, mut y1) = (first.x + first.width, first.y + first.height);
    for e in screens.iter().skip(1) {
        x0 = x0.min(e.x);
        y0 = y0.min(e.y);
        x1 = x1.max(e.x + e.width);
        y1 = y1.max(e.y + e.height);
    }
    Some(crate::protocol::Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}
