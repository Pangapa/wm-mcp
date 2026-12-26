//! Launching an application — without a shell (`Command::new`, not `sh -c`).
//!
//! The process gets the Wayland session environment (`WAYLAND_DISPLAY`, `DISPLAY`,
//! `SWAYSOCK`, `XDG_RUNTIME_DIR` from the current process — the MCP server runs in the
//! sway session). After the start we wait up to 3 s for the process window in `get_tree`.

use crate::error::{Error, Result};
use std::process::{Command, Stdio};

pub struct Launched {
    pub pid: u32,
    pub window: Option<crate::protocol::Window>,
}

/// Start a program with arguments; returns the pid and (if it came up in time) the first window.
pub fn launch(program: &str, args: &[String]) -> Result<Launched> {
    if program.trim().is_empty() {
        return Err(Error::bad_syntax("launch: empty program"));
    }
    let mut cmd = Command::new(program);
    cmd.args(args);
    // the Wayland and sway session — inherited, but written explicitly so that
    // an MCP server started from elsewhere sees the same values
    for key in ["WAYLAND_DISPLAY", "DISPLAY", "SWAYSOCK", "XDG_RUNTIME_DIR"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    // streams go down: the application must not write to the MCP server stdout
    // (JSON-RPC goes there) nor hold a pipe the caller waits on
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = cmd.spawn().map_err(|e| {
        Error::process_error(format!("cannot start '{program}': {e}"))
    })?;
    let pid = child.id();
    // we do not wait for it to finish (the application lives on) — the child is left to be adopted
    let window = find_window(pid, 3000);
    Ok(Launched { pid, window })
}

/// Wait up to `wait_ms` for a window of the process with the given pid (checking every 300 ms).
fn find_window(pid: u32, wait_ms: u64) -> Option<crate::protocol::Window> {
    let attempts = (wait_ms / 300).max(1);
    for _ in 0..attempts {
        if let Ok(tree) = crate::sway::tree() {
            if let Some(window) = crate::windows::window_for_pid(&tree, pid) {
                return Some(window);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    None
}
