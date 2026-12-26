//! Human-like movement: a Bezier curve + jitter + step timing.
//!
//! A Wayland virtual pointer receives relative movement (`dx, dy`), so moving
//! "where it should be" is a sequence of steps. The Bezier gives the arc (a human does
//! not travel in a straight line), the jitter gives the hand tremor, the timing gives the
//! slowdown at the target.

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// absolute position after this step (screen px)
    pub x: i32,
    pub y: i32,
    /// how many ms to wait after this step before the next one
    pub pause_ms: u16,
}

/// A point on a degree-3 Bezier curve (t in [0,1]).
pub fn bezier(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    t: f64,
) -> (f64, f64) {
    let u = 1.0 - t;
    let a = u * u * u;
    let b = 3.0 * u * u * t;
    let c = 3.0 * u * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// A simple deterministic generator (xorshift64*) — no dependencies.
fn rand01(seed: &mut u64) -> f64 {
    let mut x = *seed;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *seed = x;
    let b = x.wrapping_mul(0x2545F4914F6CDD1D);
    (b >> 11) as f64 / (1u64 << 53) as f64
}

/// A random value in [min, max].
fn rand_range(seed: &mut u64, min: f64, max: f64) -> f64 {
    min + rand01(seed) * (max - min)
}

/// Movement steps from `start` to `goal`.
///
/// - `count`: how many steps (40–60 for 0.6 s is human pace),
/// - `seed`: deterministic (a test can be repeated),
/// - the last step lands **exactly** on `goal`,
/// - jitter ±3 px at random, but only mid-way (calm at the start and the goal).
pub fn steps(
    start: (i32, i32),
    goal: (i32, i32),
    count: usize,
    seed: u64,
) -> Result<Vec<Step>> {
    if count == 0 {
        return Err(Error::bad_syntax("steps: the step count must be > 0"));
    }
    let mut z = if seed == 0 { 0x9E3779B97F4A7C15 } else { seed };
    let p0 = (start.0 as f64, start.1 as f64);
    let p3 = (goal.0 as f64, goal.1 as f64);

    // control points: a perpendicular offset mid-way (the arc), 10–25 % of the distance
    let dx = p3.0 - p0.0;
    let dy = p3.1 - p0.1;
    let distance = (dx * dx + dy * dy).sqrt();
    let offset = if distance < 1.0 { 0.0 } else { distance * rand_range(&mut z, 0.10, 0.25) };
    let sign = if rand01(&mut z) < 0.5 { -1.0 } else { 1.0 };
    // a vector perpendicular to the direction
    let (nx, ny) = if distance < 1.0 {
        (0.0, 0.0)
    } else {
        (-dy / distance, dx / distance)
    };
    let p1 = (
        p0.0 + dx * rand_range(&mut z, 0.20, 0.40) + nx * sign * offset * 0.6,
        p0.1 + dy * rand_range(&mut z, 0.20, 0.40) + ny * sign * offset * 0.6,
    );
    let p2 = (
        p0.0 + dx * rand_range(&mut z, 0.60, 0.80) + nx * sign * offset * 1.0,
        p0.1 + dy * rand_range(&mut z, 0.60, 0.80) + ny * sign * offset * 1.0,
    );

    let mut result = Vec::with_capacity(count);
    for i in 1..=count {
        if i == count {
            result.push(Step { x: goal.0, y: goal.1, pause_ms: 0 });
            break;
        }
        // t grows unevenly: the hand speeds up and slows down (ease in/out)
        let linear = i as f64 / count as f64;
        let t = linear * linear * (3.0 - 2.0 * linear);
        let (bx, by) = bezier(p0, p1, p2, p3, t);
        // jitter: ±3 px, smaller near the end
        let scale = if linear > 0.85 { 1.0 } else { 3.0 };
        let jx = rand_range(&mut z, -scale, scale);
        let jy = rand_range(&mut z, -scale, scale);
        let x = (bx + jx).round() as i32;
        let y = (by + jy).round() as i32;
        // pace: 8–20 ms per step (a human, 60 Hz screen)
        let pause_ms = rand_range(&mut z, 8.0, 20.0).round() as u16;
        result.push(Step { x, y, pause_ms });
    }
    Ok(result)
}

/// Classic human movement time between two points (Fitts: ~350–700 ms).
pub fn default_time(start: (i32, i32), goal: (i32, i32)) -> u32 {
    let dx = (goal.0 - start.0) as f64;
    let dy = (goal.1 - start.1) as f64;
    let distance = (dx * dx + dy * dy).sqrt();
    (300.0 + distance.ln().max(0.0) * 90.0).round().clamp(300.0, 900.0) as u32
}
