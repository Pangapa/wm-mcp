//! The sway IPC client (i3-ipc) — windows, screens, commands.
//!
//! Frame: "i3-ipc" (6 B) + payload length (u32 LE) + type (u32 LE) + payload.
//! Type 0 = RUN_COMMAND, 3 = GET_OUTPUTS, 4 = GET_TREE, 7 = GET_VERSION.
//! The reply carries the same header.

use crate::error::{Error, Result};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub const HEADER: &[u8; 6] = b"i3-ipc";
pub const TYPE_RUN_COMMAND: u32 = 0;
pub const TYPE_GET_OUTPUTS: u32 = 3;
pub const TYPE_GET_TREE: u32 = 4;
pub const TYPE_GET_VERSION: u32 = 7;

/// Encode one i3-ipc frame.
pub fn encode(kind: u32, payload: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + payload.len());
    out.extend_from_slice(HEADER);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(payload.as_bytes());
    out
}

/// Decode one frame from a buffer: (type, payload). Error when too short / bad header.
pub fn decode(buf: &[u8]) -> Result<(u32, String)> {
    if buf.len() < 14 {
        return Err(Error::sway_error(format!(
            "i3-ipc frame too short: {} B (header is 14 B)",
            buf.len()
        )));
    }
    if &buf[0..6] != HEADER {
        return Err(Error::sway_error("bad frame header (not i3-ipc)"));
    }
    let length = u32::from_le_bytes([buf[6], buf[7], buf[8], buf[9]]) as usize;
    let kind = u32::from_le_bytes([buf[10], buf[11], buf[12], buf[13]]);
    if buf.len() < 14 + length {
        return Err(Error::sway_error(format!(
            "i3-ipc frame cut short: {} B of payload out of {}",
            buf.len() - 14,
            length
        )));
    }
    let payload = String::from_utf8_lossy(&buf[14..14 + length]).to_string();
    Ok((kind, payload))
}

/// Where the sway socket is: $SWAYSOCK, then $XDG_RUNTIME_DIR/sway-ipc.<uid>.sock.
pub fn socket_path() -> Result<PathBuf> {
    if let Ok(s) = std::env::var("SWAYSOCK") {
        if !s.is_empty() {
            return Ok(PathBuf::from(s));
        }
    }
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        let uid = unsafe { libc_getuid() };
        let p = PathBuf::from(&dir).join(format!("sway-ipc.{uid}.sock"));
        if p.exists() {
            return Ok(p);
        }
    }
    // sway 1.12 may also keep the socket in /run/user/<uid>/ — try both places
    let uid = unsafe { libc_getuid() };
    for candidate in [
        format!("/run/user/{uid}/sway-ipc.{uid}.sock"),
        format!("/tmp/sway-ipc.{uid}.sock"),
    ] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return Ok(p);
        }
    }
    Err(Error::missing_component(
        "SWAYSOCK is not set and no sway socket was found (is sway running in this session?)",
    ))
}

// getuid without the libc crate (FreeBSD: getuid lives in libc, called through extern)
extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

/// One request to sway: type + payload → reply payload.
pub fn request(kind: u32, payload: &str) -> Result<String> {
    let path = socket_path()?;
    let mut stream = UnixStream::connect(&path).map_err(|e| {
        Error::missing_component(format!("cannot connect to sway ({}): {e}", path.display()))
    })?;
    stream
        .write_all(&encode(kind, payload))
        .map_err(|e| Error::sway_error(format!("write to sway: {e}")))?;

    // reply header
    let mut header = [0u8; 14];
    stream
        .read_exact(&mut header)
        .map_err(|e| Error::sway_error(format!("read header from sway: {e}")))?;
    if &header[0..6] != HEADER {
        return Err(Error::sway_error("sway reply without the i3-ipc header"));
    }
    let length = u32::from_le_bytes([header[6], header[7], header[8], header[9]]) as usize;
    let mut payload_reply = vec![0u8; length];
    stream
        .read_exact(&mut payload_reply)
        .map_err(|e| Error::sway_error(format!("read payload from sway: {e}")))?;
    Ok(String::from_utf8_lossy(&payload_reply).to_string())
}

/// Get_tree as JSON.
pub fn tree() -> Result<serde_json::Value> {
    let text = request(TYPE_GET_TREE, "")?;
    serde_json::from_str(&text)
        .map_err(|e| Error::sway_error(format!("get_tree is not JSON: {e}")))
}

/// Get_outputs as JSON.
pub fn outputs() -> Result<serde_json::Value> {
    let text = request(TYPE_GET_OUTPUTS, "")?;
    serde_json::from_str(&text)
        .map_err(|e| Error::sway_error(format!("get_outputs is not JSON: {e}")))
}

/// Run a sway command (type RUN_COMMAND); checks that every reply has success:true.
pub fn command(cmd: &str) -> Result<()> {
    let text = request(TYPE_RUN_COMMAND, cmd)?;
    let reply: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| Error::sway_error(format!("command reply is not JSON: {e}")))?;
    if let Some(list) = reply.as_array() {
        for element in list {
            if element.get("success").and_then(|v| v.as_bool()) != Some(true) {
                let err = element
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("no description");
                return Err(Error::sway_error(format!("sway rejected '{cmd}': {err}")));
            }
        }
    }
    Ok(())
}
