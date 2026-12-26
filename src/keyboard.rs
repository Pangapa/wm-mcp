//! The keyboard — the Wayland virtual keyboard through `wtype`.
//!
//! Sway has `zwp_virtual_keyboard_v1` (sway/input/input-manager.c), and `wtype`
//! (x11/wtype in ports) types text and keys into the focused window.
//! Injection: no shell (`Command::new("wtype")`), the Wayland session environment
//! inherited explicitly (WAYLAND_DISPLAY, XDG_RUNTIME_DIR).
//!
//! wtype flags (main.c): `-M <mod>` press a modifier, `-m <mod>` release,
//! `-P <key>` press, `-p <key>` release, `-d <ms>` pause between
//! characters, `--` end of options (text may start with a dash).
//! wtype modifier names: shift, ctrl, alt, logo (we say "super").

use crate::error::{Error, Result};
use std::process::{Command, Stdio};

/// A key to press: modifiers + key name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub modifiers: Vec<String>,
    pub name: String,
}

/// Split "ctrl+shift+l" into modifiers and a name.
pub fn parse_key(key: &str) -> Result<Key> {
    let parts: Vec<&str> = key.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return Err(Error::bad_syntax("key: empty"));
    }
    let known_modifiers = ["ctrl", "alt", "shift", "super"];
    let mut mods = Vec::new();
    let mut name: Option<String> = None;
    for (i, part) in parts.iter().enumerate() {
        let lower = part.to_lowercase();
        let is_mod = known_modifiers.contains(&lower.as_str());
        let is_last = i == parts.len() - 1;
        if is_mod && !is_last {
            mods.push(lower);
        } else if is_last {
            name = Some((*part).to_string());
        } else {
            return Err(Error::bad_syntax(format!(
                "key: unknown modifier '{part}' in '{key}'"
            )));
        }
    }
    match name {
        Some(n) if !n.is_empty() => Ok(Key { modifiers: mods, name: n }),
        _ => Err(Error::bad_syntax(format!("key: missing key name in '{key}'"))),
    }
}

/// Our modifier name → the wtype name.
pub fn wtype_name(modifier: &str) -> &str {
    match modifier {
        "super" => "logo",
        other => other,
    }
}

/// wtype arguments for a combination: ctrl+l → `-M ctrl -P l -p l -m ctrl`.
pub fn key_args(k: &Key) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    for m in &k.modifiers {
        a.push("-M".to_string());
        a.push(wtype_name(m).to_string());
    }
    a.push("-P".to_string());
    a.push(k.name.clone());
    a.push("-p".to_string());
    a.push(k.name.clone());
    for m in k.modifiers.iter().rev() {
        a.push("-m".to_string());
        a.push(wtype_name(m).to_string());
    }
    a
}

/// wtype arguments for text: `-d 12 -- <text>` (12 ms pause between characters).
pub fn text_args(chars: &str) -> Vec<String> {
    vec![
        "-d".to_string(),
        "12".to_string(),
        "--".to_string(),
        chars.to_string(),
    ]
}

/// Run wtype without a shell; an error with the code and stderr when it fails.
fn run_wtype(args: &[String]) -> Result<()> {
    let mut cmd = Command::new("wtype");
    cmd.args(args);
    // the Wayland session — inherited, but written explicitly (the MCP server may
    // start from somewhere other than the user's terminal)
    for key in ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());
    let output = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::missing_component(
                "wtype not found (pkg install wtype) — the Wayland virtual keyboard",
            )
        } else {
            Error::process_error(format!("wtype: {e}"))
        }
    })?;
    if !output.status.success() {
        let code = output
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(Error::process_error(format!(
            "wtype failed (code {code}): {}",
            stderr.trim()
        )));
    }
    Ok(())
}

/// Press a key / combination (e.g. "Return", "ctrl+l").
pub fn key(text: &str) -> Result<()> {
    let k = parse_key(text)?;
    run_wtype(&key_args(&k))
}

/// Type text into the focused window (character by character, 12 ms pause).
pub fn text(chars: &str) -> Result<()> {
    if chars.is_empty() {
        return Err(Error::bad_syntax("text: empty text"));
    }
    run_wtype(&text_args(chars))
}
