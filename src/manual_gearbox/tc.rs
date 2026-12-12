//! Traction control for the player's car: when the wheels that drive it spin faster than the road goes by
//! them, RT's throttle is eased back (it never adds any) until they grip again.
//!
//! The drivetrain update of the player's car (the title's thread) gives the car's wheels (see drive.rs:
//! `[drivetrain + 8]` the car, `+0x64` the count, `+0x2e8` the wheels). Per wheel: `+0x14` its spin (rad/s),
//! `+0xa0` its ground contacts, `+0x1290` its radius (m), `+0xb94` the road's speed along it (m/s), driven
//! when bit 0x10 of `+0x1198` is set and its drive share (`[+0x1188] + 8`) is above 0. Slip is
//! (wheel's speed - road's speed) / wheel's speed, forwards only.
//!
//! The pad hooks scale RT by [`scale`] before the title and the gearbox see it; not while LT is held too
//! (a burnout). Levels: 0 off, 1 low (lets
//! it slip the most), 2 medium, 3 high.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

use super::peek;

const CAR: u64 = 0x8;
const WHEEL_COUNT: u64 = 0x64;
const WHEELS: u64 = 0x2e8;
const SPIN: u64 = 0x14;
const CONTACTS: u64 = 0xa0;
const ROAD_ALONG: u64 = 0xb94;
const DRIVE_DATA: u64 = 0x1188;
const FLAGS: u64 = 0x1198;
const DRIVEN: u8 = 0x10;
const RADIUS: u64 = 0x1290;

pub const OFF: u8 = 0;
pub const MAX_LEVEL: u8 = 3;
/// The slip each level lets through before it eases the throttle.
const ALLOWED: [f32; 4] = [f32::INFINITY, 0.32, 0.20, 0.12];
/// How fast the throttle goes as the slip passes the allowance (all of it at +0.3 over), and the least
/// it keeps (some drive, to keep the car moving on ice).
const GAIN: f32 = 3.3;
const FLOOR: f32 = 0.1;
/// Seconds: closing quickly, opening again slowly.
const CLOSE: f32 = 0.035;
const OPEN: f32 = 0.3;
/// A spin this much faster than the road (m/s) at least: low-speed noise is no slip.
const MIN_EXCESS: f32 = 1.0;
/// How long the last reading counts for the pad (ms): past it (on foot, paused) RT passes untouched.
const STALE_MS: u64 = 200;

pub static LEVEL: AtomicU8 = AtomicU8::new(OFF);
/// The brake (LT) held with the throttle: a burnout (or a launch on the brake), so traction control
/// steps aside, as a real car's does, until it is let go.
pub static BRAKE_HELD: AtomicBool = AtomicBool::new(false);
/// LT pressed this far counts as held.
pub const BRAKE_AT: f32 = 0.3;
/// The throttle share the pad passes (f32 bits), when it was worked out (ms), and whether it holds back now.
static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);
static AT: AtomicU64 = AtomicU64::new(0);
pub static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Run {
    scale: f32,
    last_ms: u64,
    /// The most slip while it held back, for the log.
    worst: f32,
    since: u64,
}

static RUN: Mutex<Run> = Mutex::new(Run { scale: 1.0, last_ms: 0, worst: 0.0, since: 0 });

/// One driven wheel's slip (0 none), or None when it does not count (in the air, going backwards, odd values).
fn wheel_slip(wheel: u64) -> Option<(bool, f32)> {
    let flags: u8 = peek(wheel + FLAGS)?;
    let data: u64 = peek(wheel + DRIVE_DATA)?;
    let share: f32 = if data > 0x10000 { peek(data + 8)? } else { 0.0 };
    let driven = flags & DRIVEN != 0 && share > 0.0;
    if !driven {
        return Some((false, 0.0));
    }
    let contacts: u32 = peek(wheel + CONTACTS)?;
    let spin: f32 = peek(wheel + SPIN)?;
    let radius: f32 = peek(wheel + RADIUS)?;
    let road: f32 = peek(wheel + ROAD_ALONG)?;
    if contacts == 0 || contacts > 16 || !(0.1..=3.0).contains(&radius) || !spin.is_finite() || !road.is_finite() {
        return None;
    }
    let rolling = spin * radius;
    if rolling < 0.0 || road < -0.3 || rolling.abs() > 300.0 {
        return None;
    }
    Some((true, slip_of(rolling, road)))
}

/// Forward slip from the wheel's speed and the road's (m/s).
fn slip_of(rolling: f32, road: f32) -> f32 {
    let excess = rolling - road.max(0.0);
    if excess < MIN_EXCESS {
        return 0.0;
    }
    excess / rolling.max(0.5)
}

/// The throttle share for a slip at a level, before smoothing.
fn goal(level: u8, slip: f32) -> f32 {
    let over = slip - ALLOWED[usize::from(level.min(MAX_LEVEL))];
    if over <= 0.0 { 1.0 } else { (1.0 - over * GAIN).max(FLOOR) }
}

/// Eases `scale` towards `goal` over `dt` seconds.
fn ease(scale: f32, goal: f32, dt: f32) -> f32 {
    let tau = if goal < scale { CLOSE } else { OPEN };
    let s = scale + (goal - scale) * (1.0 - (-dt / tau).exp());
    if s > 0.999 && goal >= 1.0 { 1.0 } else { s }
}

/// Called in the drivetrain update of the player's car, `drivetrain` its `rsi`; `now` ms.
pub fn update(drivetrain: u64, now: u64) {
    let level = if BRAKE_HELD.load(Relaxed) { OFF } else { LEVEL.load(Relaxed) };
    let mut run = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let dt = if run.last_ms == 0 { 0.0 } else { now.saturating_sub(run.last_ms) as f32 / 1000.0 };
    run.last_ms = now;
    let slip = if level == OFF { None } else { worst_slip(drivetrain) };
    let target = slip.map_or(1.0, |s| goal(level, s));
    run.scale = if dt > 0.0 && dt <= 0.2 { ease(run.scale, target, dt) } else { target.max(run.scale) };
    let active = run.scale < 0.97;
    if active {
        run.worst = run.worst.max(slip.unwrap_or(0.0));
    }
    let was = ACTIVE.swap(active, Relaxed);
    if active && !was {
        run.since = now;
    } else if was && !active {
        tracing::info!(level, worst_slip = run.worst, ms = now - run.since, "manual6: traction control held the throttle");
        run.worst = 0.0;
    }
    SCALE.store(run.scale.to_bits(), Relaxed);
    AT.store(now, Relaxed);
}

/// The most slip of the car's driven wheels that count (None: no driven wheel reads).
fn worst_slip(drivetrain: u64) -> Option<f32> {
    let car: u64 = peek(drivetrain + CAR)?;
    let count: i32 = peek(car + WHEEL_COUNT)?;
    if !(2..=10).contains(&count) {
        return None;
    }
    let mut worst: Option<f32> = None;
    for i in 0..count as u64 {
        let wheel: u64 = peek(car + WHEELS + 8 * i)?;
        if let Some((true, s)) = wheel_slip(wheel) {
            worst = Some(worst.map_or(s, |w: f32| w.max(s)));
        }
    }
    worst
}

/// The driven wheels on the ground: how fast they roll and how fast the road passes under them along their
/// heading (m/s, the mean of both; below zero backwards). None when no driven wheel touches or reads.
pub fn driven_speeds(drivetrain: u64) -> Option<(f32, f32)> {
    let car: u64 = peek(drivetrain + CAR)?;
    let count: i32 = peek(car + WHEEL_COUNT)?;
    if !(2..=10).contains(&count) {
        return None;
    }
    let (mut rolling, mut road, mut n) = (0.0f32, 0.0f32, 0u32);
    for i in 0..count as u64 {
        let wheel: u64 = peek(car + WHEELS + 8 * i)?;
        let flags: u8 = peek(wheel + FLAGS)?;
        let data: u64 = peek(wheel + DRIVE_DATA)?;
        let share: f32 = if data > 0x10000 { peek(data + 8)? } else { 0.0 };
        if flags & DRIVEN == 0 || share <= 0.0 {
            continue;
        }
        let contacts: u32 = peek(wheel + CONTACTS)?;
        let spin: f32 = peek(wheel + SPIN)?;
        let radius: f32 = peek(wheel + RADIUS)?;
        let along: f32 = peek(wheel + ROAD_ALONG)?;
        if contacts == 0 || contacts > 16 || !(0.1..=3.0).contains(&radius) || !spin.is_finite() || !along.is_finite() {
            continue;
        }
        if (spin * radius).abs() > 300.0 || along.abs() > 300.0 {
            continue;
        }
        rolling += spin * radius;
        road += along;
        n += 1;
    }
    (n > 0).then(|| (rolling / n as f32, road / n as f32))
}

/// The share of RT the title gets now (1: all of it).
pub fn scale(now: u64) -> f32 {
    if LEVEL.load(Relaxed) == OFF || BRAKE_HELD.load(Relaxed) || now.saturating_sub(AT.load(Relaxed)) > STALE_MS {
        return 1.0;
    }
    f32::from_bits(SCALE.load(Relaxed)).clamp(FLOOR, 1.0)
}

/// For the display: 0 off, 1 on, 2 holding back now.
pub fn lamp(now: u64) -> u8 {
    match LEVEL.load(Relaxed) {
        OFF => 0,
        _ if ACTIVE.load(Relaxed) && now.saturating_sub(AT.load(Relaxed)) <= STALE_MS => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slip_needs_a_real_spin() {
        assert_eq!(slip_of(0.8, 0.0), 0.0, "creeping off: noise");
        assert_eq!(slip_of(20.0, 19.5), 0.0, "rolling");
        assert!((slip_of(10.0, 5.0) - 0.5).abs() < 1e-6);
        assert!((slip_of(4.0, -0.2) - 1.0).abs() < 1e-6, "a burnout from standing");
    }

    #[test]
    fn levels_let_through_less_and_less() {
        let s = 0.3;
        assert_eq!(goal(1, s), 1.0);
        assert!(goal(2, s) < 1.0 && goal(3, s) < goal(2, s));
        assert_eq!(goal(3, 5.0), FLOOR);
        assert_eq!(goal(OFF, 5.0), 1.0);
    }

    #[test]
    fn it_closes_fast_and_opens_slowly() {
        let mut s = 1.0;
        for _ in 0..6 {
            s = ease(s, 0.2, 0.016);
        }
        assert!(s < 0.35, "{s}");
        let mut t = 0;
        while s < 0.95 && t < 200 {
            s = ease(s, 1.0, 0.016);
            t += 1;
        }
        assert!((40..120).contains(&t), "{t} steps to mostly open");
    }
}
