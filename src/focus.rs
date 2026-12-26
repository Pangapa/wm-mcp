//! Focus and window layout — sway commands over IPC.
//!
//! This is the "window = the agent's work tool" from the requirements: focus, move to
//! a screen, floating/tiled, position and size (sway only sets position and size
//! for a floating window — tiles are laid out by sway itself).

use crate::error::{Error, Result};

/// Give focus to the window with the given con_id.
pub fn focus(id: u64) -> Result<()> {
    // we check that the window exists — sway answers success:false for a bad id,
    // but we prefer our own error code `no_window`
    crate::windows::by_id(id)?;
    crate::sway::command(&format!("[con_id={id}] focus"))
}

/// Check that an output with this name exists (from the live screen list).
pub fn check_screen(screen: &str) -> Result<()> {
    let screens = crate::screens::screens()?;
    if screens.iter().any(|e| e.id == screen) {
        return Ok(());
    }
    let known: Vec<&str> = screens.iter().map(|e| e.id.as_str()).collect();
    Err(Error::bad_syntax(format!(
        "no such screen '{screen}' (there are: {})",
        known.join(", ")
    )))
}

/// Move a window to a screen (output name, e.g. HDMI-A-1).
pub fn to_screen(id: u64, screen: &str) -> Result<()> {
    crate::windows::by_id(id)?;
    crate::sway::command(&format!("[con_id={id}] move container to output {screen}"))
}

/// Make the window floating or put it back to tiled.
pub fn set_floating(id: u64, enabled: bool) -> Result<()> {
    let window = crate::windows::by_id(id)?;
    if window.floating != enabled {
        let action = if enabled { "enable" } else { "disable" };
        crate::sway::command(&format!("[con_id={id}] floating {action}"))?;
    }
    Ok(())
}

/// The top-left corner of a floating window — globally (output layout,
/// the same coordinates as `x,y` in `wm_screens` and `wm_windows`).
pub fn set_position(id: u64, x: i32, y: i32) -> Result<()> {
    let window = crate::windows::by_id(id)?;
    if !window.floating {
        return Err(Error::bad_syntax(format!(
            "window {} is not floating (tiles are laid out by sway) — set floating: true",
            window.id
        )));
    }
    crate::sway::command(&format!("[con_id={id}] move absolute position {x} {y} px"))
}

/// The size of a floating window in pixels.
pub fn set_size(id: u64, width: i32, height: i32) -> Result<()> {
    if width <= 0 || height <= 0 {
        return Err(Error::bad_syntax(format!(
            "the size must be positive (got {width}x{height})"
        )));
    }
    let window = crate::windows::by_id(id)?;
    if !window.floating {
        return Err(Error::bad_syntax(format!(
            "window {} is not floating (tiles are laid out by sway) — set floating: true",
            window.id
        )));
    }
    crate::sway::command(&format!(
        "[con_id={id}] resize set width {width} px height {height} px"
    ))
}
