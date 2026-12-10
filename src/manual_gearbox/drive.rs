//! Drive layout switch (all / rear / front wheels driven) for the player's car.
//!
//! The drivetrain update (`0x145198890`, `rsi` = the drivetrain) walks the car's wheels: `[drivetrain + 8]`
//! is the car, `[car + 0x64]` its wheel count, `[car + 0x2e8 + 8 * i]` its wheels. A wheel is driven when bit
//! 0x10 of `[wheel + 0x1198]` is set and the float at `+8` of its drive data (`[wheel + 0x1188]`) is above 0
//! (`0x145198890`, `0x14519b420`, `0x1451d5e40`, `0x1451d67c0` all test both).
//!
//! The share at `+8` is made again each frame from the drive weights at `+4` (`0x145191a10`: a wheel's weight /
//! all the wheels' weights), so the switch writes the weights: the original drive weight on the wheels that
//! should drive, 0 on the others, and the flag. The drive data may be the model's: cars of the same model nearby
//! drive the same way while the switch is on. Everything comes back when stock is asked for or the player drives
//! another car.
//!
//! The title lists the front wheels first: wheels 0 and 1 of a car (2 and 3 drive a rear-drive car), wheel 0 of
//! a bike (wheel 1 drives it).

use std::sync::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

const CAR: u64 = 0x8;
const WHEEL_COUNT: u64 = 0x64;
const WHEELS: u64 = 0x2e8;
const WHEEL_DRIVE: u64 = 0x1188;
const WHEEL_FLAGS: u64 = 0x1198;
const DRIVEN: u8 = 0x10;
/// The wheel's drive weight (from the handling): the drivetrain's per-frame pass (`0x145191a10`) makes the share
/// at `+8` from it (weight / all the wheels' weights) each frame, so the weight is what is changed.
const DRIVE_WEIGHT: u64 = 0x4;

pub const STOCK: u8 = 0;
pub const ALL: u8 = 1;
pub const REAR: u8 = 2;
pub const FRONT: u8 = 3;

/// The layout asked for (the menu sets it), and the one the player's car has now (for the display: the
/// car's own layout while stock).
pub static WANTED: AtomicU8 = AtomicU8::new(STOCK);
pub static SHOWN: AtomicU8 = AtomicU8::new(STOCK);
pub static OVERRIDDEN: AtomicU8 = AtomicU8::new(0);
/// The layout the player's car (the last one driven) has of its own: the menu leaves it out of its choices.
pub static OWN: AtomicU8 = AtomicU8::new(STOCK);

/// The layout after `from` in the menu (`dir` 1 or -1): stock, AWD, RWD, FWD, without the car's own (stock is
/// that). A wanted layout that is the car's own counts as stock.
pub fn step(from: u8, dir: i32, own: u8) -> u8 {
    let mut at = if from == own { STOCK } else { from };
    loop {
        at = (i32::from(at) + dir).rem_euclid(4) as u8;
        if at == STOCK || at != own {
            return at;
        }
    }
}

/// What the title set, before the switch touched it: each drive data's weight, each wheel's flags.
struct Seen {
    shares: HashMap<u64, f32>,
    flags: HashMap<u64, u8>,
    /// The car changed now (its wheels), to put back when another is driven or stock is asked for.
    active: Vec<u64>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
static LOGGED: AtomicU64 = AtomicU64::new(0);

pub fn name(layout: u8) -> &'static str {
    match layout {
        ALL => "AWD",
        REAR => "RWD",
        FRONT => "FWD",
        _ => "-",
    }
}

fn ok(p: u64) -> bool {
    p >= 0x1_0000 && p >> 47 == 0 && p & 7 == 0
}

unsafe fn rd<T: Copy>(at: u64) -> T {
    // SAFETY: the caller's promise.
    unsafe { (at as *const T).read_unaligned() }
}

unsafe fn wr<T: Copy>(at: u64, v: T) {
    // SAFETY: the caller's promise.
    unsafe { (at as *mut T).write_unaligned(v) }
}

fn layout_of(front: bool, rear: bool) -> u8 {
    match (front, rear) {
        (true, true) => ALL,
        (false, true) => REAR,
        (true, false) => FRONT,
        _ => STOCK,
    }
}

/// Wheel `i` of `count` at the front: the first of a bike or trike, the first two of a car or truck.
fn at_front(i: usize, count: usize) -> bool {
    if count < 4 { i == 0 } else { i < 2 }
}

/// Called in the drivetrain update of the player's car (the title's thread), `drivetrain` its `rsi`.
///
/// # Safety
/// `drivetrain` is the drivetrain the title is updating.
pub unsafe fn update(drivetrain: u64) {
    if !ok(drivetrain) {
        return;
    }
    // SAFETY: the drivetrain's car, checked before use.
    let car: u64 = unsafe { rd(drivetrain + CAR) };
    if !ok(car) {
        return;
    }
    // SAFETY: the car's wheel count.
    let count: i32 = unsafe { rd(car + WHEEL_COUNT) };
    if !(2..=10).contains(&count) {
        return;
    }
    let count = count as usize;
    let mut wheels = [0u64; 10];
    for (i, w) in wheels.iter_mut().enumerate().take(count) {
        // SAFETY: the car's wheel list.
        *w = unsafe { rd(car + WHEELS + 8 * i as u64) };
        if !ok(*w) {
            return;
        }
    }
    let wheels = &wheels[..count];
    let wanted = WANTED.load(Relaxed);
    let mut guard = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = guard.get_or_insert_with(|| Seen { shares: HashMap::new(), flags: HashMap::new(), active: Vec::new() });
    // Another car: the last one's own values back (its drive data belongs to its model and stays; its wheels
    // only while they still point at the same drive data).
    if seen.active.first().is_some_and(|w| *w != wheels[0]) {
        // SAFETY: wheels and drive data the switch changed; a wheel is written only if it still looks the same.
        unsafe { restore(seen) };
    }
    let mut drives = [0u64; 10];
    for (i, &w) in wheels.iter().enumerate() {
        // SAFETY: the wheel's drive data pointer and flags.
        let (drive, flags): (u64, u8) = unsafe { (rd(w + WHEEL_DRIVE), rd(w + WHEEL_FLAGS)) };
        if !ok(drive) {
            return;
        }
        drives[i] = drive;
        if !seen.active.contains(&w) {
            seen.flags.insert(w, flags);
        }
        // SAFETY: the drive data's weight.
        seen.shares.entry(drive).or_insert_with(|| unsafe { rd(drive + DRIVE_WEIGHT) });
    }
    let drives = &drives[..count];
    let mut shares = [0f32; 10];
    let mut own_flags = [0u8; 10];
    for i in 0..count {
        shares[i] = seen.shares[&drives[i]];
        own_flags[i] = seen.flags[&wheels[i]];
    }
    let share = |i: usize| shares[i];
    let driven = |i: usize| own_flags[i] & DRIVEN != 0 && share(i) > 0.0;
    let own = layout_of((0..count).any(|i| at_front(i, count) && driven(i)), (0..count).any(|i| !at_front(i, count) && driven(i)));
    OWN.store(own, Relaxed);
    let driven_count = (0..count).filter(|&i| driven(i)).count();
    let total: f32 = (0..count).filter(|&i| driven(i)).map(share).sum::<f32>() / driven_count.max(1) as f32;
    // Two wheels sharing drive data must get the same share.
    let usable = wanted != STOCK && own != STOCK && total > 0.0;
    let layout = if usable { wanted } else { own };
    let takes = |i: usize| match layout {
        ALL => true,
        REAR => !at_front(i, count),
        _ => at_front(i, count),
    };
    let consistent = (0..count).all(|i| (0..count).all(|j| drives[i] != drives[j] || takes(i) == takes(j)));
    if !usable || !consistent {
        if seen.active.first() == Some(&wheels[0]) {
            // SAFETY: as above.
            unsafe { restore(seen) };
        }
    } else {
        for i in 0..count {
            let on = takes(i);
            // SAFETY: the wheels of the car the title is updating, and their drive data; written only when
            // they differ.
            unsafe {
                let s = if on { total } else { 0.0f32 };
                if rd::<f32>(drives[i] + DRIVE_WEIGHT) != s {
                    wr(drives[i] + DRIVE_WEIGHT, s);
                }
                let f = if on { own_flags[i] | DRIVEN } else { own_flags[i] & !DRIVEN };
                if rd::<u8>(wheels[i] + WHEEL_FLAGS) != f {
                    wr(wheels[i] + WHEEL_FLAGS, f);
                }
            }
        }
        seen.active = wheels.to_vec();
    }
    let layout = if usable && consistent { layout } else { own };
    SHOWN.store(layout, Relaxed);
    OVERRIDDEN.store(u8::from(layout != own), Relaxed);
    let key = wheels[0] ^ u64::from(wanted) << 56;
    if LOGGED.swap(key, Relaxed) != key {
        tracing::info!(
            wheels = count,
            own = name(own),
            wanted = name(wanted),
            now = name(layout),
            shares = ?(0..count).map(|i| (driven(i), share(i))).collect::<Vec<_>>(),
            drive_data = ?drives.iter().map(|d| format!("{d:#x}")).collect::<Vec<_>>(),
            "manual6: drive layout"
        );
    }
}

/// Puts back what the switch changed on the car in `seen.active`.
///
/// # Safety
/// The drive data in `seen.shares` is the title's (a model's, it outlives the cars).
unsafe fn restore(seen: &mut Seen) {
    for w in std::mem::take(&mut seen.active) {
        let Some(&flags) = seen.flags.get(&w) else { continue };
        // SAFETY: a wheel the switch changed: written only while it still points at drive data we know.
        unsafe {
            let drive: u64 = rd(w + WHEEL_DRIVE);
            if seen.shares.contains_key(&drive) {
                wr(w + WHEEL_FLAGS, flags);
            }
        }
    }
    for (&drive, &share) in &seen.shares {
        // SAFETY: the caller's promise.
        unsafe {
            if rd::<f32>(drive + DRIVE_WEIGHT) != share {
                wr(drive + DRIVE_WEIGHT, share);
            }
        }
    }
}

