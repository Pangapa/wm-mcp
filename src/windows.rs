//! The sway tree → a list of windows (Window).
//!
//! An application window in the sway tree is a leaf with `type == "con"` (tiled) or
//! `type == "floating_con"` (floating — measured on sway 1.12: a floating
//! window has its own node type, not `con`) with `app_id` (Wayland) or
//! `window_properties.class` (X11).
//!
//! Coordinates: **in sway 1.12 `rect` is already global** (the output layout) — on
//! the second output (HEADLESS-1 starting at x=1366) the workspace and the window have
//! `rect.x = 1366`, and tiles next to each other 0 and 683; summing over parents counted
//! 1366 three times (4098 instead of 1366, measured 26.12.2026). So we take the node's `rect`.
//!
//! `screen` (the output name) lives on the output node (`name`) and on the workspace
//! (`output`) — the window itself has none, so it inherits it from its parent.

use crate::error::Result;
use crate::protocol::Window;
use serde_json::Value;

/// Collect windows from the whole tree.
pub fn windows_from_tree(tree: &Value) -> Vec<Window> {
    let mut result = Vec::new();
    collect(tree, "", &mut result);
    result
}

fn rect_x(node: &Value, field: &str) -> i32 {
    node.get("rect")
        .and_then(|r| r.get(field))
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32
}

fn collect(node: &Value, parent_screen: &str, result: &mut Vec<Window>) {
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let gx = rect_x(node, "x");
    let gy = rect_x(node, "y");

    // screen: the output node carries the name (`name`), the workspace the `output`
    // field; the window itself has nothing — it takes what came down from its parent
    let screen: String = if kind == "output" {
        node.get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        node.get("output")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| parent_screen.to_string())
    };

    let app_id = node
        .get("app_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            node.get("window_properties")
                .and_then(|w| w.get("class"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
        .to_string();

    let children_empty = node
        .get("nodes")
        .and_then(|n| n.as_array())
        .map(|a| a.is_empty())
        .unwrap_or(true)
        && node
            .get("floating_nodes")
            .and_then(|n| n.as_array())
            .map(|a| a.is_empty())
            .unwrap_or(true);

    // a leaf "con" (tiled) or "floating_con" (floating) with an app_id/class =
    // an application window; a container ("workspace", "output", "root") is not a window
    let is_window = (kind == "con" || kind == "floating_con") && children_empty && !app_id.is_empty();
    if is_window {
        let title = node
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let id = node.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        let focused = node.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
        let floating = kind == "floating_con"
            || node
                .get("floating")
                .and_then(|v| v.as_str())
                .map(|s| s != "auto_off" && s != "user_off")
                .unwrap_or(false);
        result.push(Window {
            id,
            app_id,
            title,
            x: gx,
            y: gy,
            width: rect_x(node, "width"),
            height: rect_x(node, "height"),
            screen: screen.clone(),
            focused,
            floating,
        });
        return;
    }

    // children: nodes and floating_nodes
    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(|n| n.as_array()) {
            for child in children {
                collect(child, &screen, result);
            }
        }
    }
}

/// The focused window in the tree (None when none has focus).
pub fn focused_in_tree(tree: &Value) -> Option<Window> {
    windows_from_tree(tree).into_iter().find(|w| w.focused)
}

/// The window belonging to the process with the given pid (for `wm_launch`).
pub fn window_for_pid(tree: &Value, pid: u32) -> Option<Window> {
    // first find the con_id of the node with the pid, then build a Window the same way
    fn find(node: &Value, pid: u32) -> Option<u64> {
        // pid 0 in the tree = an Xwayland (X11) window — nothing to match
        if pid != 0 && node.get("pid").and_then(|v| v.as_u64()) == Some(pid as u64) {
            if let Some(id) = node.get("id").and_then(|v| v.as_u64()) {
                return Some(id);
            }
        }
        for key in ["nodes", "floating_nodes"] {
            if let Some(children) = node.get(key).and_then(|n| n.as_array()) {
                for d in children {
                    if let Some(id) = find(d, pid) {
                        return Some(id);
                    }
                }
            }
        }
        None
    }
    let id = find(tree, pid)?;
    windows_from_tree(tree).into_iter().find(|w| w.id == id)
}

/// The window list from live sway (get_tree).
pub fn windows() -> Result<Vec<Window>> {
    let tree = crate::sway::tree()?;
    Ok(windows_from_tree(&tree))
}

/// The active (focused) window from live sway.
pub fn active() -> Result<Window> {
    let tree = crate::sway::tree()?;
    focused_in_tree(&tree).ok_or_else(|| {
        crate::error::Error::no_window("no window has focus (empty desktop?)")
    })
}

/// The window with the given id from live sway.
pub fn by_id(id: u64) -> Result<Window> {
    windows()?
        .into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| crate::error::Error::no_window(format!("no window with id {id}")))
}
