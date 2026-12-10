//! Launch control: standing in a forward gear, LT and RT held together hold the engine at the launch revs
//! with the clutch in (no drive to the wheels, see the clutch in `update_returned`), and LT let go drops the
//! clutch: the car leaves with those revs (traction control, when on, takes the spin from there).
//!
//! While it holds, the game gets no LT (it would brake or reverse) and all of RT; the engine's revs are
//! capped at the mark after each of the gearbox's updates (a limiter: easing RT instead swung the revs
//! between half and all of the mark, the game smoothing the throttle and the free engine quick). Letting RT go, moving off or
//! leaving the car stands it down without a launch.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

/// The launch revs as a share of the engine's top in percent (menu.ini `launch=`, 0 off); the menu's steps.
pub static PERCENT: AtomicU8 = AtomicU8::new(0);
pub const STEPS: [u8; 6] = [0, 40, 50, 60, 70, 80];
/// Holding now (the clutch is in for it).
pub static HOLDING: AtomicBool = AtomicBool::new(false);
static SINCE: AtomicU64 = AtomicU64::new(0);

/// Both triggers held this far arm it; LT under `LET_GO` launches.
const PRESSED: f32 = 0.5;
const LET_GO: f32 = 0.2;
/// Standing: below this (km/h) it may arm; past `MOVING` while holding it stands down.
const STANDING: f32 = 3.0;
const MOVING: f32 = 8.0;

/// What the car is doing, for [`step`].
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub driving: bool,
    /// km/h (below zero unknown).
    pub speed: f32,
    /// The gear shown: 0 reverse, 1.. forward (below zero neutral).
    pub gear: i32,
    pub rpm: f32,
    pub top_rpm: f32,
}

/// The revs to hold (rpm) for an engine whose top is `top_rpm` (0 off).
pub fn mark(top_rpm: f32) -> f32 {
    top_rpm * f32::from(PERCENT.load(Relaxed)) / 100.0
}

/// One pad reading: the triggers (`lt`, `rt`) the game gets. `now` ms.
pub fn step(lt: f32, rt: f32, car: Car, now: u64) -> (f32, f32) {
    let percent = PERCENT.load(Relaxed);
    let holding = HOLDING.load(Relaxed);
    let usable = percent > 0 && car.driving && car.gear >= 1 && car.top_rpm > 1000.0 && car.speed >= 0.0;
    if !holding {
        if usable && car.speed < STANDING && lt >= PRESSED && rt >= PRESSED {
            HOLDING.store(true, Relaxed);
            SINCE.store(now, Relaxed);
            tracing::info!(percent, mark = car.top_rpm * f32::from(percent) / 100.0, "manual6: launch control holding");
        } else {
            return (lt, rt);
        }
    }
    // Holding (or just armed).
    if !usable || car.speed > MOVING || rt < LET_GO {
        HOLDING.store(false, Relaxed);
        tracing::info!(speed = car.speed, rt, "manual6: launch control stood down");
        return (lt, rt);
    }
    if lt < LET_GO {
        HOLDING.store(false, Relaxed);
        tracing::info!(
            rpm = car.rpm,
            held_ms = now.saturating_sub(SINCE.load(Relaxed)),
            "manual6: launch control: launch"
        );
        return (lt, rt);
    }
    (0.0, rt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(speed: f32, rpm: f32) -> Car {
        Car { driving: true, speed, gear: 1, rpm, top_rpm: 7000.0 }
    }

    #[test]
    fn it_holds_the_revs_and_launches_when_lt_goes() {
        PERCENT.store(60, Relaxed);
        HOLDING.store(false, Relaxed);
        // Mark 4200 rpm.
        assert_eq!(step(1.0, 1.0, car(0.0, 900.0), 0), (0.0, 1.0), "armed: LT kept from the game, RT all through");
        assert!(HOLDING.load(Relaxed));
        assert_eq!(step(1.0, 1.0, car(0.0, 4300.0), 20), (0.0, 1.0), "the limiter is the engine's cap, not RT");
        assert!((mark(7000.0) - 4200.0).abs() < 0.1);
        assert_eq!(step(0.0, 1.0, car(0.0, 4200.0), 30), (0.0, 1.0), "LT let go: launch, all of RT");
        assert!(!HOLDING.load(Relaxed));
        // Off: nothing changes.
        PERCENT.store(0, Relaxed);
        assert_eq!(step(1.0, 1.0, car(0.0, 900.0), 40), (1.0, 1.0));
        // Rolling: it does not arm; RT let go stands it down.
        PERCENT.store(60, Relaxed);
        assert_eq!(step(1.0, 1.0, car(20.0, 3000.0), 50), (1.0, 1.0));
        step(1.0, 1.0, car(0.0, 900.0), 60);
        assert_eq!(step(1.0, 0.0, car(0.0, 900.0), 70), (1.0, 0.0));
        assert!(!HOLDING.load(Relaxed));
        PERCENT.store(0, Relaxed);
    }
}
