//! The mouse — the pointer through sway IPC (`seat <seat> cursor <...>`).
//!
//! Sway moves the cursor on command itself (sway/commands/seat/cursor.c):
//! - `cursor move dx dy` — relative movement (wlr_cursor_move),
//! - `cursor set x y` — jump to coordinates in pixels (0..layout width),
//! - `cursor press|release buttonN` — a button (1 left, 2 middle, 3 right).
//!
//! **Scrolling goes through `wlrctl pointer scroll dy dx`** (wlr-virtual-pointer,
//! continuous axis), not through sway `cursor press button4–7`: in sway 1.12
//! with wlroots 0.20 a wheel click sends `axis_value120 = ±1` instead of ±120, so
//! the client (kitty, GTK) gets 1/120 of a click and barely scrolls —
//! measured 26.12.2026: sway `press button4` × 50 in kitty = 0 lines,
//! in Firefox 21 lines (Firefox counts 15 px per `axis`); `wlrctl pointer scroll`
//! 120 = kitty 7 lines, Firefox 14, mousepad ~55. `wlrctl` connects to the
//! first seat (sway has one: seat0).
//!
//! Movement to the target goes in steps from `motion.rs` (Bezier curve + jitter + pauses),
//! so the pointer flows along an arc like a hand, not a teleport.
//!
//! Wayland offers no "where is the cursor" query — we track the position in the
//! process (last known). After a server restart we start from (0, 0); the first
//! move sets the cursor eventually anyway, because we sum the deltas to the target.

use crate::error::{Error, Result};
use crate::motion::Step;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How many `wlrctl pointer scroll` units make one wheel click (15 = what sway
/// gives for one click in `axis`; measured: 15 ≈ 0.9 line in
/// kitty, ~1.8 lines in Firefox, ~7 lines in mousepad).
pub const SCROLL_UNIT: i32 = 15;

/// The sway seat name — the first seat is called `seat0`; override with $WM_MCP_SEAT.
pub const DEFAULT_SEAT: &str = "seat0";

/// The seat name we talk to (from the environment or the default).
pub fn seat_name() -> String {
    match std::env::var("WM_MCP_SEAT") {
        Ok(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => DEFAULT_SEAT.to_string(),
    }
}

/// The approximate pointer state kept in the server process (between calls).
#[derive(Debug, Clone, Copy, Default)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
}

static POINTER: Mutex<Pointer> = Mutex::new(Pointer { x: 0, y: 0 });

/// Where the cursor is (as far as we know).
pub fn position() -> (i32, i32) {
    match POINTER.lock() {
        Ok(w) => (w.x, w.y),
        Err(_) => (0, 0),
    }
}

/// Remember the cursor position (after a move).
pub fn set_position(x: i32, y: i32) {
    if let Ok(mut w) = POINTER.lock() {
        w.x = x;
        w.y = y;
    }
}

impl Pointer {
    /// Turn the absolute step plan into relative deltas (that is what sway gets).
    pub fn deltas(from: (i32, i32), steps: &[Step]) -> Vec<(i32, i32)> {
        let mut result = Vec::with_capacity(steps.len());
        let mut previous = from;
        for k in steps {
            result.push((k.x - previous.0, k.y - previous.1));
            previous = (k.x, k.y);
        }
        result
    }
}

/// The sway command: relative movement by (dx, dy). Pure — testable without sway.
pub fn move_command(seat: &str, dx: i32, dy: i32) -> String {
    format!("seat {seat} cursor move {dx} {dy}")
}

/// The sway command: set the cursor at the screen point (x, y) (pixels).
/// Sway maps it to an absolute 0..1 through `root->width/height`.
pub fn set_command(seat: &str, x: i32, y: i32) -> String {
    format!("seat {seat} cursor set {x} {y}")
}

/// Whether the cursor position in this process is already in sync with our tracking.
static SYNCED: AtomicBool = AtomicBool::new(false);

/// Sway cannot be asked where the cursor is, and a process (CLI, a fresh MCP server)
/// starts assuming (0, 0) — so on the first move in the process we set the cursor
/// really at (x, y) (`cursor set`, corner of the output area) and from there count
/// the Bezier deltas. Without this the cursor misses by an unknown offset.
pub fn sync(seat: &str, x: i32, y: i32) -> Result<()> {
    if SYNCED.load(Ordering::SeqCst) {
        return Ok(());
    }
    crate::sway::command(&set_command(seat, x, y))?;
    set_position(x, y);
    SYNCED.store(true, Ordering::SeqCst);
    Ok(())
}

/// Clamp the planned steps to the output area [x0,x1) × [y0,y1).
///
/// Sway clamps `cursor move` to the layout bounds — a step past the screen lost
/// the difference and the cursor did not reach the target (measured 26.12.2026: a click
/// in the xmessage button on HEADLESS-1 missed, because the Bezier arc went
/// off the screen). The last step (the target) is inside, so it stays untouched.
pub fn clamp_steps(steps: &mut [Step], x0: i32, y0: i32, x1: i32, y1: i32) {
    for k in steps.iter_mut() {
        k.x = k.x.clamp(x0, (x1 - 1).max(x0));
        k.y = k.y.clamp(y0, (y1 - 1).max(y0));
    }
}

/// The sway command: press or release button 1–9.
pub fn button_command(seat: &str, button: u8, press: bool) -> String {
    let action = if press { "press" } else { "release" };
    format!("seat {seat} cursor {action} button{button}")
}

/// Scroll direction → a unit vector (dy, dx) in the wlrctl convention
/// (positive dy = down, positive dx = right).
pub fn scroll_direction(direction: &str) -> Result<(i32, i32)> {
    match direction {
        "up" => Ok((-1, 0)),
        "down" => Ok((1, 0)),
        "left" => Ok((0, -1)),
        "right" => Ok((0, 1)),
        other => Err(Error::bad_syntax(format!(
            "scroll: direction is up/down/left/right (got '{other}')"
        ))),
    }
}

/// `wlrctl` arguments for scroll: `pointer scroll <dy> <dx>`.
/// `count` = wheel clicks, each `SCROLL_UNIT` (15).
pub fn scroll_args(direction: &str, count: u8) -> Result<Vec<String>> {
    let (dy, dx) = scroll_direction(direction)?;
    let value = count as i32 * SCROLL_UNIT;
    Ok(vec![
        "pointer".to_string(),
        "scroll".to_string(),
        (dy * value).to_string(),
        (dx * value).to_string(),
    ])
}

/// How many steps for `time_ms` (one step every ~15 ms, 4–90 steps).
pub fn step_count(time_ms: u32) -> usize {
    ((time_ms as usize) / 15).clamp(4, 90)
}

fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

fn sleep(ms: u64) {
    if ms > 0 {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// Move the pointer to (global_x, global_y) in `time_ms` (Bezier steps + jitter).
pub fn move_to(global_x: i32, global_y: i32, time_ms: u32) -> Result<()> {
    let seat = seat_name();
    if position() == (global_x, global_y) {
        return Ok(());
    }
    // sway cannot be asked about the cursor position — on the first move in
    // the process we put it in the corner of the output area so that our deltas hit the target
    let area = crate::screens::area()?;
    let (rx, ry) = area.map(|o| (o.x, o.y)).unwrap_or((0, 0));
    sync(&seat, rx, ry)?;
    let start = position();
    if start == (global_x, global_y) {
        return Ok(());
    }
    let mut steps = crate::motion::steps(
        start,
        (global_x, global_y),
        step_count(time_ms),
        seed(),
    )?;
    // the Bezier arc must not leave the screen — sway would clamp the cursor and lose the deltas
    if let Some(o) = area {
        clamp_steps(&mut steps, o.x, o.y, o.x + o.width, o.y + o.height);
    }
    let deltas = Pointer::deltas(start, &steps);
    for (d, k) in deltas.iter().zip(steps.iter()) {
        if *d != (0, 0) {
            crate::sway::command(&move_command(&seat, d.0, d.1))?;
        }
        sleep(k.pause_ms as u64);
    }
    set_position(global_x, global_y);
    Ok(())
}

/// Check the click arguments before anything moves the cursor.
pub fn check_click(button: u8, clicks: u8) -> Result<()> {
    if !(1..=3).contains(&button) {
        return Err(Error::bad_syntax(format!(
            "click: button must be 1–3 (got {button})"
        )));
    }
    if !(1..=3).contains(&clicks) {
        return Err(Error::bad_syntax(format!(
            "click: click count must be 1–3 (got {clicks})"
        )));
    }
    Ok(())
}

/// Click: button 1–3, `clicks` 1–3 (2 = double: 80 ms gap).
pub fn click(button: u8, clicks: u8) -> Result<()> {
    check_click(button, clicks)?;
    let seat = seat_name();
    for i in 0..clicks {
        crate::sway::command(&button_command(&seat, button, true))?;
        sleep(40);
        crate::sway::command(&button_command(&seat, button, false))?;
        if i + 1 < clicks {
            sleep(80);
        }
    }
    Ok(())
}

/// Check the scroll arguments (direction and count) before it moves the cursor.
pub fn check_scroll(direction: &str, count: u8) -> Result<()> {
    scroll_direction(direction)?;
    if count == 0 || count > 50 {
        return Err(Error::bad_syntax(format!("scroll: count must be 1–50 (got {count})")));
    }
    Ok(())
}

/// Scroll: direction up/down/left/right, `count` wheel clicks (1–50) —
/// `wlrctl pointer scroll <dy> <dx>` (virtual pointer, "finger" source,
/// continuous axis; see the comment at the top of the file on why not sway button4–7).
pub fn scroll(direction: &str, count: u8) -> Result<()> {
    check_scroll(direction, count)?;
    let args = scroll_args(direction, count)?;
    let mut cmd = Command::new("wlrctl");
    cmd.args(&args);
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
                "wlrctl not found (pkg install wlrctl) — scroll through wlr-virtual-pointer",
            )
        } else {
            Error::process_error(format!("wlrctl: {e}"))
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
            "wlrctl failed (code {code}): {}",
            stderr.trim()
        )));
    }
    Ok(())
}
