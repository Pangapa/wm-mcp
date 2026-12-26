//! A screenshot of one window — `grim -g "x,y WxH" file` (wlr-screencopy).
//!
//! Only the window, not the whole screen (less data, no foreign content from the
//! background). The window geometry is global (Window x,y,width,height), grim understands "x,y WxH".

use crate::error::{Error, Result};
use crate::protocol::Window;
use std::path::Path;
use std::process::Command;

/// Save the window to a PNG file.
pub fn screenshot_window(window: &Window, path: &Path) -> Result<()> {
    if window.width <= 0 || window.height <= 0 {
        return Err(Error::no_window(format!(
            "window {} has a bad size {}x{}",
            window.id, window.width, window.height
        )));
    }
    let geometry = format!("{},{} {}x{}", window.x, window.y, window.width, window.height);
    let result = Command::new("grim")
        .args(["-g", &geometry])
        .arg(path)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::missing_component("grim is missing (pkg install grim)")
            } else {
                Error::process_error(format!("grim: {e}"))
            }
        })?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        return Err(Error::process_error(format!(
            "grim exited with code {:?}: {}",
            result.status.code(),
            stderr.trim()
        )));
    }
    Ok(())
}

/// The default window screenshot path: /tmp/wm_<id>.png.
pub fn default_path(id: u64) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("/tmp/wm_{id}.png"))
}
