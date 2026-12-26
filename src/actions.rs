//! The action dispatcher — Action → result (ToolResult). The single place that knows
//! which function an action from `protocol.rs` goes to.

use crate::error::{Error, Result};
use crate::protocol::{Action, ToolResult, Window};
use serde_json::{json, Value};

/// The target window: the given id or the active (focused) one.
fn target_window(id: Option<u64>) -> Result<Window> {
    match id {
        Some(i) => crate::windows::by_id(i),
        None => crate::windows::active(),
    }
}

/// A point relative to the window → global; checks that it fits inside the window.
fn global_point(window: &Window, x: i32, y: i32) -> Result<(i32, i32)> {
    if x < 0 || y < 0 || x >= window.width || y >= window.height {
        return Err(Error::bad_syntax(format!(
            "point ({x},{y}) outside window {} ({}x{})",
            window.id, window.width, window.height
        )));
    }
    Ok((window.x + x, window.y + y))
}

fn action_screens() -> Result<Value> {
    let screens = crate::screens::screens()?;
    Ok(json!({ "screens": screens }))
}

fn action_windows(screen: Option<String>) -> Result<Value> {
    let mut list = crate::windows::windows()?;
    if let Some(sc) = screen {
        list.retain(|w| w.screen == sc);
    }
    Ok(json!({ "windows": list }))
}

fn action_focus(id: Option<u64>) -> Result<Value> {
    let id = id.ok_or_else(|| Error::bad_syntax("focus: give a window id"))?;
    crate::focus::focus(id)?;
    Ok(json!({ "id": id, "focused": true }))
}

fn action_launch(program: String, args: Vec<String>, screen: Option<String>) -> Result<Value> {
    // we check the screen BEFORE starting the program — a bad name does not spawn a process
    if let Some(sc) = screen.as_deref() {
        crate::focus::check_screen(sc)?;
    }
    let u = crate::launch::launch(&program, &args)?;
    // the window onto the chosen screen (if the app came up at once and a screen was given)
    let window = match (u.window, screen.as_deref()) {
        (Some(window), Some(sc)) => {
            crate::focus::to_screen(window.id, sc)?;
            let moved = crate::windows::by_id(window.id)?;
            if moved.screen != sc {
                return Err(Error::sway_error(format!(
                    "window {} did not land on screen '{sc}' (it is on '{}')",
                    window.id, moved.screen
                )));
            }
            Some(moved)
        }
        (window, _) => window,
    };
    Ok(json!({ "pid": u.pid, "program": program, "window": window }))
}

/// A window as a work tool: screen, floating/tiled, position and size.
///
/// Order matters (measured on sway 1.12): floating first, then the
/// screen (because `move container to output` moves the window to a new place), then
/// the size, and the position last — `resize` of a floating window moves it
/// (a position set before the resize ran away: 1500,100 → 1302,-23).
#[allow(clippy::too_many_arguments)]
fn action_place(
    id: Option<u64>,
    screen: Option<String>,
    floating: Option<bool>,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
) -> Result<Value> {
    if screen.is_none()
        && floating.is_none()
        && x.is_none()
        && y.is_none()
        && width.is_none()
        && height.is_none()
    {
        return Err(Error::bad_syntax(
            "place: give at least one (screen, floating, x, y, width, height)",
        ));
    }
    if x.is_some() != y.is_some() {
        return Err(Error::bad_syntax("place: give x and y together"));
    }
    if width.is_some() != height.is_some() {
        return Err(Error::bad_syntax("place: give width and height together"));
    }
    if let Some(sc) = screen.as_deref() {
        crate::focus::check_screen(sc)?;
    }
    let window = target_window(id)?;
    let id = window.id;
    if let Some(p) = floating {
        crate::focus::set_floating(id, p)?;
    }
    if let Some(sc) = screen.as_deref() {
        crate::focus::to_screen(id, sc)?;
    }
    if let (Some(w), Some(h)) = (width, height) {
        crate::focus::set_size(id, w, h)?;
    }
    if let (Some(px), Some(py)) = (x, y) {
        crate::focus::set_position(id, px, py)?;
    }
    let after = crate::windows::by_id(id)?;
    if let Some(sc) = screen.as_deref() {
        if after.screen != sc {
            return Err(Error::sway_error(format!(
                "window {id} is not on screen '{sc}' (it is on '{}')",
                after.screen
            )));
        }
    }
    Ok(json!({ "window": after }))
}

fn action_click(id: Option<u64>, x: i32, y: i32, button: u8, clicks: u8) -> Result<Value> {
    // arguments first, then the cursor — a bad button does not move the pointer
    crate::mouse::check_click(button, clicks)?;
    let window = target_window(id)?;
    let (gx, gy) = global_point(&window, x, y)?;
    let time = crate::motion::default_time((0, 0), (gx, gy));
    crate::mouse::move_to(gx, gy, time)?;
    crate::mouse::click(button, clicks)?;
    Ok(json!({ "x": gx, "y": gy, "button": button, "clicks": clicks }))
}

fn action_move(id: Option<u64>, x: i32, y: i32, time_ms: Option<u32>) -> Result<Value> {
    let window = target_window(id)?;
    let (gx, gy) = global_point(&window, x, y)?;
    let time = time_ms.unwrap_or_else(|| crate::motion::default_time((0, 0), (gx, gy)));
    crate::mouse::move_to(gx, gy, time)?;
    Ok(json!({ "x": gx, "y": gy }))
}

fn action_scroll(id: Option<u64>, x: i32, y: i32, direction: &str, count: u8) -> Result<Value> {
    crate::mouse::check_scroll(direction, count)?;
    let window = target_window(id)?;
    let (gx, gy) = global_point(&window, x, y)?;
    let time = crate::motion::default_time((0, 0), (gx, gy));
    crate::mouse::move_to(gx, gy, time)?;
    crate::mouse::scroll(direction, count)?;
    Ok(json!({ "x": gx, "y": gy, "direction": direction, "count": count }))
}

fn action_type(text: String) -> Result<Value> {
    let chars = text.chars().count();
    crate::keyboard::text(&text)?;
    Ok(json!({ "chars": chars }))
}

fn action_key(key: &str) -> Result<Value> {
    crate::keyboard::key(key)?;
    Ok(json!({ "key": key }))
}

fn action_screenshot(id: Option<u64>, path: Option<String>) -> Result<Value> {
    let window = target_window(id)?;
    let file = match path {
        Some(p) => std::path::PathBuf::from(p),
        None => crate::screenshot::default_path(window.id),
    };
    crate::screenshot::screenshot_window(&window, &file)?;
    Ok(json!({
        "path": file.display().to_string(),
        "width": window.width,
        "height": window.height
    }))
}

fn action_ocr(
    id: Option<u64>,
    path: Option<String>,
    psm: Option<u8>,
    region: Option<crate::crop::Region>,
    scale: Option<u8>,
) -> Result<Value> {
    if let Some(p) = psm {
        crate::ocr::check_psm(p)?;
    }
    let scale = scale.unwrap_or(1);
    crate::crop::check_scale(scale)?;

    let (png, window) = match path {
        Some(p) => (std::path::PathBuf::from(p), None),
        None => {
            let window = target_window(id)?;
            let file = crate::screenshot::default_path(window.id);
            crate::screenshot::screenshot_window(&window, &file)?;
            (file, Some(window))
        }
    };

    let mut data = json!({ "path": png.display().to_string() });
    if let Some(o) = &window {
        data["title"] = json!(o.title);
    }
    let lines = if region.is_some() || scale > 1 {
        // a crop (and upscale) — small button text reads better than from the whole window
        let region = match region {
            Some(r) => r,
            None => match &window {
                Some(o) => (0, 0, o.width, o.height),
                None => {
                    return Err(Error::bad_syntax(
                        "scale without a region on an existing PNG — give region=x,y,w,h",
                    ))
                }
            },
        };
        if let Some(o) = &window {
            crate::crop::check_region_in_window(region, o.width, o.height)?;
        }
        let tmp = std::path::PathBuf::from(format!("{}.ocr.png", png.display()));
        crate::crop::cut_and_upscale(&png, &tmp, region, scale)?;
        let lines = crate::ocr::ocr_file(&tmp, "pol+eng", psm);
        let _ = std::fs::remove_file(&tmp);
        let lines = lines?;
        data["region"] = json!(format!("{},{},{},{}", region.0, region.1, region.2, region.3));
        if scale > 1 {
            data["scale"] = json!(scale);
        }
        data["crop"] = json!({ "x": region.0, "y": region.1, "width": region.2, "height": region.3 });
        crate::crop::rescale_lines(lines, region, scale)
    } else {
        crate::ocr::ocr_file(&png, "pol+eng", psm)?
    };
    data["lines"] = json!(lines);
    if let Some(p) = psm {
        data["psm"] = json!(p);
    }
    Ok(data)
}

fn action_map(query: Option<String>) -> Result<Value> {
    let entries = crate::map::search(query.as_deref());
    let file = crate::map::path().map(|p| p.display().to_string());
    Ok(json!({ "count": entries.len(), "path": file, "entries": entries }))
}

/// Text to match against the click map: (window titles, OCR lines).
/// Title — from `wm_windows`, `wm_launch`, `wm_ocr`; OCR lines — from `wm_ocr`.
/// Kept apart, because a pattern domain matches only in the title, while a `words`
/// phrase matches in both (the word "Allegro" in the body is often a stock quote, not a panel name).
fn text_from_data(data: &Value) -> (String, String) {
    let mut titles: Vec<String> = Vec::new();
    let mut line_text: Vec<String> = Vec::new();
    if let Some(windows) = data.get("windows").and_then(|v| v.as_array()) {
        for o in windows {
            if let Some(t) = o.get("title").and_then(|v| v.as_str()) {
                titles.push(t.to_string());
            }
            if let Some(a) = o.get("app_id").and_then(|v| v.as_str()) {
                titles.push(a.to_string());
            }
        }
    }
    if let Some(window) = data.get("window").and_then(|v| v.as_object()) {
        if let Some(t) = window.get("title").and_then(|v| v.as_str()) {
            titles.push(t.to_string());
        }
        if let Some(a) = window.get("app_id").and_then(|v| v.as_str()) {
            titles.push(a.to_string());
        }
    }
    if let Some(t) = data.get("title").and_then(|v| v.as_str()) {
        titles.push(t.to_string());
    }
    if let Some(lines) = data.get("lines").and_then(|v| v.as_array()) {
        for l in lines {
            if let Some(t) = l.get("text").and_then(|v| v.as_str()) {
                line_text.push(t.to_string());
            }
        }
    }
    (titles.join("\n"), line_text.join("\n"))
}

/// Append `hint` from the click map when the title or OCR lines match an entry.
fn append_hint(mut data: Value) -> Value {
    let (title, text) = text_from_data(&data);
    if title.trim().is_empty() && text.trim().is_empty() {
        return data;
    }
    let hints = crate::map::hints(&title, &text);
    if !hints.is_empty() {
        if let Some(obj) = data.as_object_mut() {
            obj.insert("hint".to_string(), json!(hints));
        }
    }
    data
}

/// Execute an action and return the result in one shape.
pub fn execute(action: Action) -> ToolResult {
    use Action::*;
    let result: Result<Value> = match action {
        Screens => action_screens(),
        Windows { screen } => action_windows(screen),
        Focus { id } => action_focus(id),
        Launch { program, args, screen } => action_launch(program, args, screen),
        Place { id, screen, floating, x, y, width, height } => {
            action_place(id, screen, floating, x, y, width, height)
        }
        Click { id, x, y, button, clicks } => action_click(id, x, y, button, clicks),
        Move { id, x, y, time_ms } => action_move(id, x, y, time_ms),
        Scroll { id, x, y, direction, count } => action_scroll(id, x, y, &direction, count),
        Type { text } => action_type(text),
        Key { key } => action_key(&key),
        Screenshot { id, path } => action_screenshot(id, path),
        Ocr { id, path, psm, region, scale } => action_ocr(id, path, psm, region, scale),
        Map { query } => action_map(query),
    };
    ToolResult::from_result(result.map(append_hint))
}
