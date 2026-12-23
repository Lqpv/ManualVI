//! Manual gearbox for GTA VI (Xbox Series build 1.0.2.1) on VIctory-family
//! layers. Drop this folder into your layer's crate, call [`install`] with the title's
//! mapped image base before title code runs, and pass every gamepad reading through
//! [`filter_pad`]. See README.md / AI-INSTALL.md / SPEC.md beside it.
//! License: see LICENSE (Copyright (c) 2026 Lqpv).
//!
//! (Build 1.0.2.1; RVAs from the preferred base 0x140000000.)
//!
//! The game's gearbox already has a lowest and a highest allowed gear: its
//! update 0x145199c60 (rcx = the gearbox) ends by clamping the gear it wants
//! (`+0xcc`) into `[+0xdc, +0xd8]`, then shifts there with its own clutch,
//! shift time and torque cut, and its rev limiter (0x14519e150) cuts the
//! throttle at the top of a gear. Manual mode holds both limits on the gear
//! the driver picked for the length of that update (restored on its
//! return), so the car shifts only when told, with the game's own shift.
//!
//! Gearbox fields: `+0x08` handling, `+0x28` ratios (f32 per gear, index
//! `+0xe4` reverse (negative), `+0xe8` first, up to `+0xd4 - 1` top),
//! `+0x74`, `+0x78` the speed-to-revs factors, `+0xc4` engaged gear, `+0xcc`
//! wanted gear, `+0xd8` / `+0xdc` highest / lowest allowed gear. The update's
//! arguments (seen in a drive, 2026-12-04): xmm1 the throttle (0 to 1, the
//! pad's RT a little smoothed), xmm2 / xmm3 the engine's idle and top speed
//! (rad/s: 78.54 = 750 rpm, 628.3 = 6000 rpm; the engine's `+0x74`, `+0x70`),
//! the fifth (stack) the engine's speed now (rad/s; the update multiplies it
//! by 60/2pi).
//!
//! Which gearbox is the player's: the one whose throttle follows the pad's
//! RT (a partly pressed trigger, or a released one while AI cars drive on,
//! tells them apart). Only that one is touched; every other vehicle drives
//! as before.
//!
//! Controls (pad, while the player drives): B and X pressed together switch
//! manual on and off (`VICTORY_MANUAL=1` starts on; not L3 + R3: that is the
//! game's special ability); B shifts up, X down (taps; holding either past
//! [`TAP`] gives the game its own action back, in automatic at once). A
//! downshift that would over-rev is refused. `VICTORY_MANUAL_KEYS=up,down`
//! picks other buttons (names: A B X Y LB RB LS RS UP DOWN LEFT RIGHT VIEW).
//! LB held (manual) is the clutch: the gearbox's drive state (`+0x50`) is 3, no
//! torque to the wheels, from each update's return to the next's entry, where
//! the game's own comes back (`VICTORY_MANUAL_CLUTCH=<button>`, `off` none).
//! Optional layer hooks: [`set_in_vehicle`] (the game's word on sitting in a
//! vehicle: nothing on foot) and [`set_reading_sink`] (readings for a gauge).
//! `VICTORY_MANUAL_LOG=1` logs the gearboxes twice a second.
//! `VICTORY_MANUAL_HUD=<file>`: a line for the gear display (`Gear-Overlay.ps1`)
//! is kept in that file, rewritten when it changes (at most ten times a second):
//! `<driving 0/1> <manual 0/1> <gear: R, N or 1..> <revs share> <rpm> <refused 0/1> <clutch 0/1>
//! <drive layout> <layout switched 0/1> <km/h, -1 unknown> <top rpm> <throttle 0..1> <traction control:
//! 0 off, 1 on, 2 holding back> <launch control: 0 off, 1 ready, 2 holding>`.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

mod hook;
pub(crate) mod drive;
pub(crate) mod perf;
pub(crate) mod tc;
pub(crate) mod launch;
pub(crate) mod keys;
pub(crate) mod shop;
pub(crate) mod kits;
pub(crate) mod free;
pub(crate) mod susp;
pub(crate) mod camber;
pub(crate) mod livery;
pub(crate) mod stickers;
pub(crate) mod arabic;
#[cfg(feature = "shop-diag")]
pub(crate) mod shop_diag;
#[cfg(feature = "shop-diag")]
pub(crate) mod torque_diag;
#[cfg(feature = "shop-diag")]
pub(crate) mod ds_diag;
#[cfg(feature = "garage-test")]
pub(crate) mod garage;
use hook::Regs;
use hook as callhook;

const PREFERRED: usize = 0x1_4000_0000;
pub(crate) const UPDATE: usize = 0x0519_9c60;
/// `push r15; push r14; push r13; push r12`.
pub(crate) const UPDATE_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];

const RATIOS: u64 = 0x28;
const ENGAGED: u64 = 0xc4;
const WANTED: u64 = 0xcc;
const GEARS: u64 = 0xd4;
const HIGHEST: u64 = 0xd8;
const LOWEST: u64 = 0xdc;
const REVERSE: u64 = 0xe4;
const FIRST: u64 = 0xe8;
/// The gearbox's drive state (`0x145199b70`, after the update, gives the wheels the engine's torque by it:
/// 0 all, 1 and 2 all unless the byte at +0x6c is set, 3 none, 4 times the clutch at +0x58, others none).
const DRIVE_STATE: u64 = 0x50;
/// The state the clutch held puts it in: no torque to the wheels.
const DRIVE_NONE: i32 = 3;

/// A press shorter than this is a shift; longer, the game gets the button.
const TAP: Duration = Duration::from_millis(250);
/// A downshift landing above this share of the gear's top revs is refused
/// (a "money shift"); up to it the car lands at or past the top and the
/// game's own limiter and engine braking take it from there (playtest,
/// 2026-12-04: a downshift should bring the revs up to the top).
const OVER_REV: f32 = 1.15;

/// Pad buttons (the GameInput bits `modules::gameinput` uses).
pub mod pad {
    pub const A: u32 = 0x4;
    pub const B: u32 = 0x8;
    pub const X: u32 = 0x10;
    pub const Y: u32 = 0x20;
    pub const UP: u32 = 0x40;
    pub const DOWN: u32 = 0x80;
    pub const LEFT: u32 = 0x100;
    pub const RIGHT: u32 = 0x200;
    pub const LB: u32 = 0x400;
    pub const RB: u32 = 0x800;
    pub const LS: u32 = 0x1000;
    pub const RS: u32 = 0x2000;
    pub const VIEW: u32 = 0x2;

    pub fn named(name: &str) -> Option<u32> {
        Some(match name.trim().to_ascii_uppercase().as_str() {
            "A" => A,
            "B" => B,
            "X" => X,
            "Y" => Y,
            "UP" => UP,
            "DOWN" => DOWN,
            "LEFT" => LEFT,
            "RIGHT" => RIGHT,
            "LB" => LB,
            "RB" => RB,
            "LS" | "L3" => LS,
            "RS" | "R3" => RS,
            "VIEW" => VIEW,
            _ => return None,
        })
    }
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static AFTER: AtomicUsize = AtomicUsize::new(0);
/// Manual mode on (the driver's switch).
static MANUAL: AtomicBool = AtomicBool::new(false);
/// Shifts asked for and not yet applied: + up, - down.
static PENDING: AtomicI32 = AtomicI32::new(0);
/// The pad's triggers as last read (f32 bits): left, right.
static TRIGGERS: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
/// The player's gearbox, and when it was last updated (ms since start).
static PLAYER: AtomicU64 = AtomicU64::new(0);
static PLAYER_SEEN: AtomicU64 = AtomicU64::new(0);
/// The gear manual mode holds (gearbox index), -1 for none yet.
static HELD: AtomicI32 = AtomicI32::new(-1);
/// For the display: the player's engaged gear as a driver counts it (0
/// reverse, 1 first, ...), the revs as a share of the top (f32 bits), rpm,
/// and when a downshift was last refused (ms).
static SHOWN_GEAR: AtomicI32 = AtomicI32::new(-1);
static SHOWN_REVS: AtomicU32 = AtomicU32::new(0);
static SHOWN_RPM: AtomicU32 = AtomicU32::new(0);
/// For the display too: the engine's top (rpm), RT's throttle (f32 bits), and the road speed (km/h, f32
/// bits; below zero when unknown), from the driven wheels' speed (the drivetrain's speed at the engine
/// over the engaged gear's ratio) times [`WHEEL_RADIUS`].
static SHOWN_TOP: AtomicU32 = AtomicU32::new(0);
static SHOWN_THROTTLE: AtomicU32 = AtomicU32::new(0);
static SHOWN_SPEED: AtomicU32 = AtomicU32::new(0xbf80_0000); // -1.0
/// A car wheel's rolling radius (m), for the display's speed when the car's own is not there: an estimate.
const WHEEL_RADIUS: f32 = 0.34;
/// The car's physical body (its record in the game's entity tables): one of these two classes (vtables,
/// from the image's base), `0x5e0` long, its car at `+8` (low 4 bits flags) and its velocity (m/s, x y z
/// floats) at `+0x80`.
const BODY_VTABLES: [u64; 2] = [0x65431d0, 0x6545240];
const BODY_SIZE: u64 = 0x5e0;
const BODY_VELOCITY: u64 = 0x80;
/// The entity tables: a `lea rdx, [rip + tables]` at `+5` of this code (checked first), a table of 0x238
/// bytes for each entity kind (the handle's bits 17..21); an entity's handle at `+0x9c`, its kind at `+0x30`.
const TABLES_CODE: usize = 0x50bb780;
const TABLES_BYTES: [u8; 12] = [0xb8, 0x11, 0x05, 0x00, 0x00, 0x48, 0x8d, 0x15, 0x24, 0x3c, 0xb0, 0x05];
/// Where the display's speed came from last (0 none, 1 the body's velocity, 2 the wheels' estimate): logged
/// when it changes.
static SPEED_SOURCE: AtomicU32 = AtomicU32::new(0);

/// A read that fails instead of faulting (memory that may be gone).
fn peek<T: Copy + Default>(at: u64) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if !pointer_ok(at & !7) {
        return None;
    }
    let mut v = T::default();
    let mut got = 0usize;
    let size = std::mem::size_of::<T>();
    // SAFETY: into our own value, at most its size.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, (&raw mut v).cast(), size, &mut got) };
    (ok != 0 && got == size).then_some(v)
}

/// The physical body of the entity `car` (its record in the entity tables), checked: its class, size and car.
fn body_of(car: u64) -> Option<u64> {
    let base = BASE.load(Relaxed) as u64;
    let code: [u8; 12] = peek(base + TABLES_CODE as u64)?;
    if code != TABLES_BYTES {
        return None;
    }
    let tables = (base + TABLES_CODE as u64 + 12).wrapping_add(peek::<i32>(base + TABLES_CODE as u64 + 8)? as i64 as u64);
    let handle: u32 = peek(car + 0x9c)?;
    if handle & 0x3e_0000 != 0x4_0000 {
        return None; // not a vehicle
    }
    let table = tables + u64::from((handle >> 17) & 31) * 0x238;
    let (capacity, width): (u32, u32) = (peek(table + 0x10)?, peek(table + 0x14)?);
    let index = u64::from(handle & 0x1_ffff);
    let slot: u8 = peek(table + 0x66)?;
    if capacity == 0 || capacity > 0x2_0000 || width == 0 || width > 256 || index >= u64::from(capacity) || u32::from(slot) >= width {
        return None;
    }
    let map: u64 = peek(table + 0x20)?;
    let at: u16 = peek(map + (index * u64::from(width) + u64::from(slot)) * 2)?;
    if at == u16::MAX {
        return None;
    }
    let arrays: u64 = peek(table + 0x30)?;
    let (array, stride): (u64, u64) = (peek(arrays + u64::from(slot) * 16)?, peek(arrays + u64::from(slot) * 16 + 8)?);
    if stride != BODY_SIZE || !pointer_ok(array) {
        return None;
    }
    let body = array + u64::from(at) * stride;
    let vt: u64 = peek(body)?;
    let owner: u64 = peek(body + 8)?;
    (BODY_VTABLES.iter().any(|&v| vt == base + v) && owner & !15 == car).then_some(body)
}

/// The game's pause flag: `cmp byte [rip + flag], 0` at this code (checked first), set while the game
/// is paused (its pause menu).
const PAUSE_CODE: usize = 0x4f7b6a0;
const PAUSE_BYTES: [u8; 11] = [0x80, 0x3d, 0xd1, 0xab, 0x4c, 0x02, 0x00, 0x0f, 0x95, 0xc0, 0xc3];

/// Whether the game is paused (false when the flag cannot be found).
pub fn paused() -> bool {
    let base = BASE.load(Relaxed) as u64;
    if base == 0 || peek::<[u8; 11]>(base + PAUSE_CODE as u64) != Some(PAUSE_BYTES) {
        return false;
    }
    let Some(disp) = peek::<i32>(base + PAUSE_CODE as u64 + 2) else { return false };
    let flag = (base + PAUSE_CODE as u64 + 7).wrapping_add(disp as i64 as u64);
    peek::<u8>(flag).is_some_and(|v| v != 0)
}

/// The car entity of a drivetrain: `[drivetrain + 8]` is its wheels' holder (`+0x2e8` the wheels, see
/// drive.rs), and each wheel names its car entity at `+0x1160`.
fn car_of(drivetrain: u64) -> Option<u64> {
    let holder: u64 = peek(drivetrain + 8)?;
    let wheel: u64 = peek(holder + 0x2e8)?;
    let car: u64 = peek(wheel + 0x1160)?;
    pointer_ok(car).then_some(car)
}

/// The real speed of the drivetrain's car (km/h), from its body's velocity; `None` when it cannot be found
/// or is not sane.
fn body_speed(drivetrain: u64) -> Option<f32> {
    let body = body_of(car_of(drivetrain)?)?;
    let v: [f32; 3] = peek(body + BODY_VELOCITY)?;
    let mps = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !mps.is_finite() || mps >= 180.0 {
        return None;
    }
    // The performance figures (0-100, top speed, G) from the same reading.
    perf::sample(body, START.elapsed().as_secs_f64(), v);
    Some(mps * 3.6)
}

static REFUSED_AT: AtomicU64 = AtomicU64::new(0);

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The title's image base (0 before the gearbox is installed).
pub(crate) fn base() -> u64 {
    BASE.load(Relaxed) as u64
}

/// The clutch in: the driver's (manual), or launch control's while it holds the revs.
fn clutch_in() -> bool {
    CLUTCH.load(Relaxed) || launch::HOLDING.load(Relaxed)
}

/// The triggers the game gets as launch control has them (the pad hooks, before traction control).
pub fn launch_triggers(lt: f32, rt: f32) -> (f32, f32) {
    let car = launch::Car {
        driving: in_car() && !paused(),
        speed: f32::from_bits(SHOWN_SPEED.load(Relaxed)),
        gear: SHOWN_GEAR.load(Relaxed),
        rpm: SHOWN_RPM.load(Relaxed) as f32,
        top_rpm: SHOWN_TOP.load(Relaxed) as f32,
    };
    launch::step(lt, rt, car, ms())
}

/// The share of RT traction control lets through now (the pad hooks).
pub fn throttle_share() -> f32 {
    tc::scale(ms())
}

fn ms() -> u64 {
    START.elapsed().as_millis() as u64
}

fn env_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

static KEYS: LazyLock<(u32, u32)> = LazyLock::new(|| {
    let default = (pad::B, pad::X);
    let Ok(text) = std::env::var("VICTORY_MANUAL_KEYS") else { return default };
    let mut it = text.split(',').map(pad::named);
    match (it.next().flatten(), it.next().flatten()) {
        (Some(up), Some(down)) if up != down => (up, down),
        _ => {
            tracing::warn!(keys = %text, "VICTORY_MANUAL_KEYS: want two different buttons as up,down; B,X kept");
            default
        }
    }
});

static LOG: LazyLock<bool> = LazyLock::new(|| env_on("VICTORY_MANUAL_LOG"));
/// `VICTORY_MANUAL_DUMP=1`: the player's gearbox and its handling data in the log, once a car (to find more
/// of the car's figures: its power, its brakes).
static DUMP: LazyLock<bool> = LazyLock::new(|| env_on("VICTORY_MANUAL_DUMP"));

/// Whether `len` bytes at `at` are committed and readable (one region).
fn readable(at: u64, len: u64) -> bool {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};
    // SAFETY: a query of our own address space into a struct of ours.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let n = unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
    n != 0
        && info.State == MEM_COMMIT
        && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
        && at + len <= info.BaseAddress as u64 + info.RegionSize as u64
}

/// # Safety
/// `gb` is a live gearbox.
unsafe fn dump(gb: u64, idle: f32, top: f32) {
    let words = |at: u64, len: u64| -> String {
        (0..len / 4)
            .map(|i| {
                // SAFETY: the caller's promise for the gearbox; the handling pointer checked below.
                let bits: u32 = unsafe { rd(at, 4 * i) };
                let v = f32::from_bits(bits);
                if v.is_finite() && v != 0.0 && v.abs() > 1e-6 && v.abs() < 1e7 { format!("{v}") } else { format!("#{bits:x}") }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    tracing::info!(gearbox = format_args!("{gb:#x}"), idle_rpm = idle * 9.549_297, top_rpm = top * 9.549_297, words = %words(gb, 0x100), "manual gearbox dump: gearbox");
    // SAFETY: as above.
    let handling: u64 = unsafe { rd(gb, 0x08) };
    // `VICTORY_MANUAL_DUMP_DIR=<folder>`: 64 KB around it in a file (raw bytes, 4 KB pages that are not
    // readable left zero), named by the transmission's address, for offline search.
    if pointer_ok(handling)
        && let Some(dir) = std::env::var_os("VICTORY_MANUAL_DUMP_DIR")
    {
        let from = (handling & !0xfff).saturating_sub(0x8000);
        let mut bytes = vec![0u8; 0x10000];
        for page in 0..16u64 {
            let at = from + page * 0x1000;
            if readable(at, 0x1000) {
                // SAFETY: committed, readable, a page of our own address space.
                unsafe { std::ptr::copy_nonoverlapping(at as *const u8, bytes.as_mut_ptr().add(page as usize * 0x1000), 0x1000) };
            }
        }
        let path = std::path::Path::new(&dir).join(format!("handling-{handling:x}-from-{from:x}-idle{:.0}-top{:.0}.bin", idle * 9.549_297, top * 9.549_297));
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes)) {
            Ok(()) => tracing::info!(path = %path.display(), "manual gearbox dump: 64 KB written"),
            Err(e) => tracing::warn!(error = %e, "manual gearbox dump: not written"),
        }
    }
    if pointer_ok(handling) {
        for part in (0..4u64).take_while(|p| readable(handling + p * 0x100, 0x100)) {
            tracing::info!(handling = format_args!("{handling:#x}"), from = format_args!("+{:#x}", part * 0x100), words = %words(handling + part * 0x100, 0x100), "manual gearbox dump: handling");
        }
    }
}

/// The clutch button: held in manual while driving, the drive is out after every gearbox update (the
/// throttle revs the engine, the wheels are free), and the title does not see the button. `VICTORY_MANUAL_CLUTCH=<button>` (default LB, the game's holster / trunk button in a car;
/// on foot it passes untouched), `off` for none.
static CLUTCH_KEY: LazyLock<u32> = LazyLock::new(|| match std::env::var("VICTORY_MANUAL_CLUTCH") {
    Ok(v) if matches!(v.trim(), "0" | "off" | "none") => 0,
    Ok(v) => pad::named(&v).unwrap_or_else(|| {
        tracing::warn!(key = %v, "VICTORY_MANUAL_CLUTCH: not a button name; LB kept");
        pad::LB
    }),
    Err(_) => pad::LB,
});
/// What the gearbox shows of the player's car, for a layer's gauge ([`set_reading_sink`]).
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    /// Engine revs now.
    pub rpm: f32,
    /// The engine's top (its rev limiter), rpm.
    pub top_rpm: f32,
    /// -1 reverse, 0 neutral, 1.. the forward gears.
    pub gear: i32,
    /// The clutch button is held.
    pub clutch: bool,
    /// Manual (else automatic).
    pub manual: bool,
}

static IN_VEHICLE: std::sync::OnceLock<fn() -> Option<bool>> = std::sync::OnceLock::new();
static SINK: std::sync::OnceLock<fn(Reading)> = std::sync::OnceLock::new();

/// Optional, from the layer, once: whether the player sits in a vehicle by the game's own word (for example
/// the natives IS_PED_SITTING_IN_ANY_VEHICLE and not IS_PED_ON_FOOT, see SPEC.md); `None` when it cannot
/// tell. With it the mod never acts on foot (the player's car is otherwise found by its throttle alone, and
/// a parked car beside the player can look like it). Without it, as before.
pub fn set_in_vehicle(f: fn() -> Option<bool>) {
    let _ = IN_VEHICLE.set(f);
}

/// Optional, from the layer, once: called with each update of the player's gearbox while the player sits in
/// a vehicle, for a gauge drawn by the layer (rpm, limiter, gear, clutch).
pub fn set_reading_sink(f: fn(Reading)) {
    let _ = SINK.set(f);
}

fn in_vehicle() -> Option<bool> {
    IN_VEHICLE.get().and_then(|f| f()).or_else(shop::seated)
}

/// The clutch is held (manual, driving).
static CLUTCH: AtomicBool = AtomicBool::new(false);
/// The player's gearbox and its own drive state, while the clutch held replaced it (put back at the next
/// update's entry, so the gearbox's own logic never sees ours).
static DRIVE_SAVED: Mutex<Option<(u64, i32)>> = Mutex::new(None);

/// Whether the player drives a car with a gearbox right now.
fn driving() -> bool {
    // The layer's word first ([`set_in_vehicle`]): on foot beside a car whose throttle looks like the pad's,
    // nothing.
    in_vehicle() != Some(false)
        && PLAYER.load(Relaxed) != 0
        && ms().saturating_sub(PLAYER_SEEN.load(Relaxed)) < 300
}

/// Quick shift (the menu's, menu.ini `quickshift=1`), in manual: the press of a shift button shifts, not its
/// release, the gear is in at once ([`quick_gear`]) instead of after the game's own clutch work (measured
/// 2026-12-12: clutch down 0.14 s, a wait of 0.1 s, the gear, clutch back 0.23 s, the throttle shut meanwhile),
/// and no downshift is refused for over-revving the engine.
static QUICK_SHIFT: AtomicBool = AtomicBool::new(false);

pub fn set_quick_shift(on: bool) {
    QUICK_SHIFT.store(on, Relaxed);
}

/// Pad-side state of the two shift buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Up,
    /// Just pressed: held back while it may still become the switch.
    Deciding(Instant),
    /// Manual: held back; a tap shifts, a hold gives the game its button.
    Shift(Instant),
    /// The game has it.
    Passed,
    /// Part of the switch: held back until let go.
    Switch,
}

struct PadSide {
    keys: [Key; 2],
    /// A tap held back in automatic is given to the game until then.
    pulse: [Option<Instant>; 2],
    /// Quick shift: this press has shifted already.
    fired: [bool; 2],
}

static PAD: Mutex<PadSide> = Mutex::new(PadSide { keys: [Key::Up, Key::Up], pulse: [None, None], fired: [false, false] });

/// Both shift buttons pressed this close together: the switch.
const TOGETHER: Duration = Duration::from_millis(150);
/// How long a held-back tap is given to the game in automatic.
const PULSE: Duration = Duration::from_millis(60);

/// Called with every pad reading before the title sees it: takes the shift
/// taps and the switch out while the player drives, and returns the buttons
/// the title gets.
pub fn filter_pad(buttons: u32, left_trigger: f32, right_trigger: f32, now: Instant) -> u32 {
    TRIGGERS[0].store(left_trigger.to_bits(), Relaxed);
    TRIGGERS[1].store(right_trigger.to_bits(), Relaxed);
    let mut side = PAD.lock().unwrap_or_else(PoisonError::into_inner);
    // In a garage's tuning menu the buttons are the menu's (the shift buttons are its back and its options,
    // the clutch its tab): the gearbox takes none, as on foot. In manual they used to be taken there, and the
    // menu could not be worked until the gearbox was switched to automatic.
    let garage = shop::menu_up();
    let (mut out, shift, toggled) = step(&mut side, buttons, now, driving() && !garage, MANUAL.load(Relaxed), QUICK_SHIFT.load(Relaxed), *KEYS);
    drop(side);
    // In manual, in a car (by the layer's word when it has one, else the found car): the clutch button is
    // the clutch's alone, held or not, so the game never gets it there (LB, the drive-by weapon, came
    // through whenever the found car was lost for a moment, and in manual the press to put it away did not).
    let in_car = match in_vehicle() {
        Some(inside) => inside,
        None => driving(),
    };
    let ours = *CLUTCH_KEY != 0 && MANUAL.load(Relaxed) && in_car && !garage;
    let clutch = ours && buttons & *CLUTCH_KEY != 0;
    if CLUTCH.swap(clutch, Relaxed) != clutch && *LOG {
        tracing::info!(clutch, "manual gearbox: clutch {}", if clutch { "in" } else { "out" });
    }
    if ours {
        out &= !*CLUTCH_KEY;
    }
    if toggled {
        set_manual(!MANUAL.load(Relaxed));
    }
    if shift != 0 {
        PENDING.fetch_add(shift, Relaxed);
    }
    out
}

pub fn manual_on() -> bool {
    MANUAL.load(Relaxed)
}

/// Manual on or off (the pad's switch, or the menu).
pub fn set_manual(on: bool) {
    MANUAL.store(on, Relaxed);
    HELD.store(-1, Relaxed);
    PENDING.store(0, Relaxed);
    tracing::info!(manual = on, "manual gearbox switched {}", if on { "on" } else { "off" });
}

/// One pad reading through the filter: the buttons the title gets, the
/// shift asked for (+n, -n, 0), and whether the switch (both shift buttons
/// together) was pressed. On foot everything passes untouched. `quick`: in manual a press shifts at once
/// (a hold still gives the game its button after the tap time, the gear changed all the same).
fn step(side: &mut PadSide, buttons: u32, now: Instant, driving: bool, manual: bool, quick: bool, keys: (u32, u32)) -> (u32, i32, bool) {
    let masks = [keys.0, keys.1];
    let mut out = buttons;
    let mut shift = 0;
    let mut toggled = false;
    if !driving {
        for i in 0..2 {
            side.keys[i] = if buttons & masks[i] != 0 { Key::Passed } else { Key::Up };
            side.pulse[i] = None;
            side.fired[i] = false;
        }
        return (out, 0, false);
    }
    // Newly pressed: deciding.
    for (i, dir) in [(0, 1), (1, -1)] {
        if buttons & masks[i] != 0 && side.keys[i] == Key::Up {
            side.keys[i] = Key::Deciding(now);
            side.fired[i] = manual && quick;
            if side.fired[i] {
                shift += dir;
            }
        }
    }
    // Both deciding: the switch.
    if let (Key::Deciding(a), Key::Deciding(b)) = (side.keys[0], side.keys[1])
        && (a.max(b) - a.min(b)) <= TOGETHER
    {
        side.keys = [Key::Switch, Key::Switch];
        toggled = true;
    }
    for (i, dir) in [(0, 1), (1, -1)] {
        let down = buttons & masks[i] != 0;
        side.keys[i] = match (down, side.keys[i]) {
            (true, Key::Deciding(t)) if now.duration_since(t) >= TOGETHER => {
                if manual { Key::Shift(t) } else { Key::Passed }
            }
            (true, Key::Shift(t)) if now.duration_since(t) >= TAP => Key::Passed,
            (true, k) => k,
            (false, Key::Deciding(_)) => {
                if manual {
                    if !side.fired[i] {
                        shift += dir;
                    }
                } else {
                    side.pulse[i] = Some(now + PULSE);
                }
                Key::Up
            }
            (false, Key::Shift(t)) => {
                if now.duration_since(t) < TAP && !side.fired[i] {
                    shift += dir;
                }
                Key::Up
            }
            (false, _) => Key::Up,
        };
        if !down {
            side.fired[i] = false;
        }
        if down && side.keys[i] != Key::Passed {
            out &= !masks[i];
        }
        match side.pulse[i] {
            Some(until) if now < until => out |= masks[i],
            Some(_) => side.pulse[i] = None,
            None => {}
        }
    }
    (out, shift, toggled)
}

/// The player's gearbox: the one whose throttle follows the pad's RT. Each
/// update is evidence: a partly pressed trigger the throttle follows is
/// strong (+3), a full or released one it agrees with weak (+1: parked and
/// stopped cars agree with a released trigger, cars on the gas with a full
/// one), any disagreement costs [`NEEDED`]. The player is kept until its own
/// evidence fails, so a moment where every car looks alike (a red light)
/// changes nothing.
struct Finder {
    candidates: Vec<(u64, u32, u64)>,
    player: u64,
}

const NEEDED: u32 = 20;
/// How long after a gas or brake key is pressed or let go the throttle may still be on its way (ms).
const KEY_SETTLES: u64 = 500;

static FINDER: Mutex<Finder> = Mutex::new(Finder { candidates: Vec::new(), player: 0 });

impl Finder {
    /// `throttle` the update's, `rt` the pad's right trigger, `cut` whether
    /// the game may be holding the throttle shut itself (a shift under way,
    /// the limiter); `unsure` when a disagreement proves nothing (a gas key just pressed or let go, the
    /// brake held: it is the gas when the car backs up); whether `gearbox` is the player's.
    fn see(&mut self, gearbox: u64, throttle: f32, rt: f32, cut: bool, unsure: bool, now: u64) -> bool {
        self.candidates.retain(|c| now.saturating_sub(c.2) < 2000);
        if !self.candidates.iter().any(|c| c.0 == self.player) {
            self.player = 0;
        }
        let gain = if rt > 0.05 && rt < 0.95 {
            if (throttle - rt).abs() < 0.1 { 3 } else { -1 }
        } else if rt <= 0.05 {
            if throttle < 0.05 { 1 } else if throttle > 0.3 { -1 } else { 0 }
        } else if throttle > 0.9 {
            1
        } else {
            -1
        };
        let at = match self.candidates.iter().position(|c| c.0 == gearbox) {
            Some(at) => at,
            None => {
                self.candidates.push((gearbox, 0, now));
                self.candidates.len() - 1
            }
        };
        // A shut throttle under a pressed trigger is the game's doing while it shifts or limits.
        let gain = if gain < 0 && (unsure || cut && throttle < 0.05) { 0 } else { gain };
        // The player loses its place slowly (a stray update), a stranger at once.
        let cost = if self.player == gearbox { 4 } else { NEEDED };
        let c = &mut self.candidates[at];
        c.2 = now;
        c.1 = match gain {
            g if g > 0 => (c.1 + g as u32).min(NEEDED * 4),
            g if g < 0 => c.1.saturating_sub(cost),
            _ => c.1,
        };
        let score = c.1;
        if self.player == gearbox && score < NEEDED / 2 {
            self.player = 0;
        }
        if self.player == 0 && score >= NEEDED {
            let best = self.candidates.iter().map(|c| c.1).max().unwrap_or(0);
            if score >= best {
                self.player = gearbox;
            }
        }
        self.player == gearbox
    }
}

/// A gearbox as read at the update's entry.
#[derive(Clone, Copy, Debug)]
struct Box_ {
    engaged: i32,
    wanted: i32,
    gears: i32,
    highest: i32,
    lowest: i32,
    reverse: i32,
    first: i32,
}

impl Box_ {
    /// Whether this looks like a gearbox with a reverse-less forward range to pick in.
    fn sane(&self) -> bool {
        self.gears >= 2
            && self.gears <= 16
            && self.first >= 0
            && self.first < self.gears
            && self.engaged >= 0
            && self.engaged < self.gears
            && self.highest < self.gears
            && self.lowest >= 0
            && self.lowest <= self.highest
    }
    fn top(&self) -> i32 {
        self.gears - 1
    }
}

/// The gear to hold after the pending shifts: `revs(g)` is the share of
/// gear `g`'s top revs at the present speed (None when unknown).
fn decide(b: &Box_, held: i32, mut pending: i32, revs: impl Fn(i32) -> Option<f32>) -> (i32, i32) {
    let mut gear = if held >= b.first && held <= b.top() { held } else { b.engaged.max(b.first) };
    let mut refused = 0;
    while pending > 0 {
        if gear < b.top() {
            gear += 1;
        }
        pending -= 1;
    }
    while pending < 0 {
        if gear > b.first {
            if revs(gear - 1).is_some_and(|r| r > OVER_REV) {
                refused += 1;
            } else {
                gear -= 1;
            }
        }
        pending += 1;
    }
    (gear, refused)
}

/// Quick shift: is `gear` one to put in at once? Only between forward gears: into and out of reverse the
/// game's own way.
fn quick_gear(b: &Box_, gear: i32) -> bool {
    gear != b.engaged && b.engaged >= b.first && gear >= b.first && gear <= b.top()
}

/// The limits to write: the held gear inside what the game itself allows;
/// in first, reverse stays reachable (stopping and backing up as stock).
fn limits(b: &Box_, gear: i32) -> (i32, i32) {
    let gear = gear.clamp(b.lowest.max(b.first), b.highest.max(b.first));
    let lowest = if gear == b.first && b.reverse >= 0 && b.reverse < b.first { b.lowest.min(b.reverse) } else { gear };
    (gear, lowest)
}

thread_local! {
    /// Updates under way on this thread: the return address, the gearbox,
    /// and its limits before we wrote them.
    static UNDER_WAY: std::cell::RefCell<Vec<(u64, u64, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// # Safety
/// `at` is a live gearbox (the update's own argument).
unsafe fn rd<T: Copy>(at: u64, off: u64) -> T {
    // SAFETY: the caller's promise.
    unsafe { ((at + off) as *const T).read_unaligned() }
}

/// # Safety
/// As [`rd`], during the update.
unsafe fn wr<T: Copy>(at: u64, off: u64, v: T) {
    // SAFETY: the caller's promise.
    unsafe { ((at + off) as *mut T).write_unaligned(v) }
}

pub(crate) fn pointer_ok(at: u64) -> bool {
    at >= 0x1_0000 && at >> 47 == 0 && at & 7 == 0
}

/// `rsi`: the caller's (the drivetrain, on the drivetrain update's call), as the thunk hands it on.
unsafe extern "C" fn update_entered(regs: *mut Regs, rsi: u64) {
    // SAFETY: the thunk's saved registers, during this call.
    let regs = unsafe { &mut *regs };
    let gb = regs.rcx;
    if !pointer_ok(gb) {
        return;
    }
    // The drive state the clutch replaced after the last update: the game's own back first.
    if let Some((saved_gb, state)) = DRIVE_SAVED.lock().ok().and_then(|mut s| s.take_if(|s| s.0 == gb)) {
        // SAFETY: the gearbox the title is about to update.
        unsafe { wr(saved_gb, DRIVE_STATE, state) };
    }
    // The clutch's share our slip wrote after the last update needs no putting back: the game's step has worked
    // it out again from the clutch's travel since (0x14519d530). Putting an old one back kept a gear change
    // waiting for as long as our clutch slipped (the game changes gear once the share is down at zero; measured
    // 2026-12-12: 0.7 to 3.5 s instead of a quarter of a second).
    #[cfg(feature = "shop-diag")]
    // SAFETY: the gearbox the title is about to update.
    let own_state: i32 = unsafe { rd(gb, DRIVE_STATE) };
    // SAFETY: the update's float arguments as the thunk saved them; the fifth
    // argument on the caller's stack, above the return address (`ret` is that slot).
    let (throttle, idle, redline, revs_now) = unsafe {
        (
            callhook::saved_xmm_f32(regs, 1),
            callhook::saved_xmm_f32(regs, 2),
            callhook::saved_xmm_f32(regs, 3),
            ((&raw const regs.ret as u64 + 0x28) as *const f32).read_unaligned(),
        )
    };
    // SAFETY: the gearbox the title is about to update.
    let b = unsafe {
        Box_ {
            engaged: rd(gb, ENGAGED),
            wanted: rd(gb, WANTED),
            gears: rd(gb, GEARS),
            highest: rd(gb, HIGHEST),
            lowest: rd(gb, LOWEST),
            reverse: rd(gb, REVERSE),
            first: rd(gb, FIRST),
        }
    };
    let now = ms();
    let triggers = [f32::from_bits(TRIGGERS[0].load(Relaxed)), f32::from_bits(TRIGGERS[1].load(Relaxed))];
    let cut = b.engaged != b.wanted || (redline > 0.0 && revs_now >= 0.95 * redline);
    // A driver on the keyboard has no trigger: a gas key held is one pressed ([`keys`]).
    let (gas_key, brake_key, key_changed) = keys::held(now);
    let unsure = now.saturating_sub(key_changed) < KEY_SETTLES || brake_key || triggers[0] > 0.05;
    let seen_rt = if gas_key { 1.0 } else { triggers[1] };
    let player = FINDER.lock().unwrap_or_else(PoisonError::into_inner).see(gb, throttle, seen_rt, cut, unsure, now);
    if player {
        if PLAYER.swap(gb, Relaxed) != gb {
            HELD.store(-1, Relaxed);
            PENDING.store(0, Relaxed);
            tracing::info!(gearbox = format_args!("{gb:#x}"), gears = b.gears, first = b.first, "manual gearbox: the player's car found");
            if *DUMP {
                // SAFETY: the gearbox the title is updating; its handling pointer checked before it is read.
                unsafe { dump(gb, idle, redline) };
            }
        }
        PLAYER_SEEN.store(now, Relaxed);
    }
    if *LOG {
        log_line(gb, &b, [throttle, idle, redline, revs_now], triggers, player);
    }
    if player && b.sane() {
        let gear = if b.engaged < b.first { 0 } else { b.engaged - b.first + 1 };
        SHOWN_GEAR.store(gear, Relaxed);
        // While our clutch slips, the revs we hold the engine at: the game's steps between two updates move
        // the engine itself off them.
        let revs_now = match f32::from_bits(SLIP_REVS.load(Relaxed)) {
            r if r > 0.0 && SLIP_GB.load(Relaxed) == gb => r,
            _ => revs_now,
        };
        let share = if redline > 0.0 { (revs_now / redline).clamp(0.0, 1.5) } else { 0.0 };
        SHOWN_REVS.store(share.to_bits(), Relaxed);
        SHOWN_RPM.store((revs_now * 9.549_297).max(0.0) as u32, Relaxed);
        SHOWN_TOP.store((redline * 9.549_297).max(0.0) as u32, Relaxed);
        SHOWN_THROTTLE.store(throttle.clamp(0.0, 1.0).to_bits(), Relaxed);
        // The layer's gauge ([`set_reading_sink`]): in manual and automatic alike, only while the player sits
        // in a vehicle.
        let shown_gear = if b.reverse >= 0 && b.engaged == b.reverse {
            -1
        } else if b.engaged < b.first {
            0
        } else {
            b.engaged - b.first + 1
        };
        if in_vehicle() != Some(false)
            && let Some(sink) = SINK.get()
        {
            sink(Reading {
                rpm: (revs_now * 9.549_297).max(0.0),
                top_rpm: redline * 9.549_297,
                gear: shown_gear,
                clutch: CLUTCH.load(Relaxed),
                manual: MANUAL.load(Relaxed),
            });
        }
    }
    // Turned round with RT held (the controls fix is on): first gear, the most torque, until it drives
    // forwards again (automatic only: in manual the driver's gear stands).
    // The drivetrain's speed at the engine (the gear's ratio times the driven wheels' speed, rad/s), the
    // seventh argument as 0x145198890 passes it (through 0x1451998f0's jump): below zero the wheels turn
    // against the gear (the car slides the other way). Read only on that call.
    let from_drive = regs.ret == (BASE.load(Relaxed) + DRIVE_CALL_RET) as u64;
    let drive: f32 = if from_drive {
        // SAFETY: that caller's stack, above the return address.
        unsafe { ((&raw const regs.ret as u64 + 0x38) as *const f32).read_unaligned() }
    } else {
        0.0
    };
    if player && from_drive {
        // SAFETY: that caller keeps its drivetrain in rsi (0x145198890; 0x1451998f0 gives it back before its jump).
        unsafe { drive::update(rsi) };
        // Traction control: the driven wheels' slip sets how much of RT the pad passes.
        tc::update(rsi, now);
        #[cfg(feature = "garage-test")]
        garage::probe(ms());
        #[cfg(feature = "shop-diag")]
        shop_diag::drivetrain_seen(rsi);
        susp::step(rsi);
        // The engine of this gearbox (`[drivetrain + 0x10]`: + 0x2a0 the engine, + 0x2a8 the gearbox), for the
        // slipping clutch to hold its revs.
        // SAFETY: the drivetrain the title is updating; each pointer checked before it is read.
        let engine = unsafe {
            let data: u64 = if pointer_ok(rsi) { rd(rsi, 0x10) } else { 0 };
            if pointer_ok(data) && rd::<u64>(data, 0x2a8) == gb { rd::<u64>(data, 0x2a0) } else { 0 }
        };
        ENGINE.store(if pointer_ok(engine) { engine } else { 0 }, Relaxed);
        // The engine's torque (Nm) and revs (rad/s) now, for the performance panel's power.
        if pointer_ok(engine) {
            // SAFETY: the engine of the drivetrain the title is updating.
            let (torque, spin): (f32, f32) = unsafe { (rd(engine, ENGINE_TORQUE), rd(engine, ENGINE_REVS)) };
            perf::engine(START.elapsed().as_secs_f64(), torque, spin);
        }
        // The road speed for the display: the driven wheels turn at the drivetrain's speed over the gear's ratio.
        // SAFETY: the ratio table of a sane gearbox has `gears` entries.
        let ratio: f32 = unsafe {
            let table: u64 = rd(gb, RATIOS);
            if b.sane() && b.engaged >= 0 && b.engaged < b.gears && pointer_ok(table & !7) {
                ((table + 4 * b.engaged as u64) as *const f32).read_unaligned()
            } else {
                0.0
            }
        };
        let estimate = if ratio.abs() > 0.05 && drive.is_finite() { (drive / ratio).abs() * WHEEL_RADIUS * 3.6 } else { -1.0 };
        let real = body_speed(rsi);
        let (speed, source) = match real {
            Some(kmh) => (kmh, 1),
            None if estimate >= 0.0 => (estimate, 2),
            None => (-1.0, 0),
        };
        if SPEED_SOURCE.swap(source, Relaxed) != source {
            let car = car_of(rsi).unwrap_or(0);
            tracing::info!(
                source = ["none", "car body", "wheel estimate"][source as usize],
                kmh = speed,
                estimate,
                car = format_args!("{car:#x}"),
                kind = peek::<u8>(car + 0x30).unwrap_or(255),
                handle = format_args!("{:#x}", peek::<u32>(car + 0x9c).unwrap_or(0)),
                body = format_args!("{:#x}", body_of(car).unwrap_or(0)),
                "manual6: display speed"
            );
        }
        SHOWN_SPEED.store(speed.min(999.0).to_bits(), Relaxed);
    }
    // The handbrake holds the driven wheels and the game shuts the throttle with it: no drive against it.
    let handbrake = f32::from_bits(HANDBRAKE.load(Relaxed)) > 0.01;
    let against = player && rt_throttle() && drive < -AGAINST && b.engaged >= b.first && triggers[1] > 0.05 && triggers[0] < 0.05 && !handbrake;
    if against {
        FIXED_AT.store(now, Relaxed);
    }
    // The slipping clutch (see `update_returned`): only where the game would take the drive away (the wheels
    // turning against the gear, or its own cut at +0x6c, seen after the update), from then until the wheels
    // have caught up with the engine, in any gear, while RT is held. Elsewhere the game's own drivetrain: a
    // weak engine in a tall gear bogs down as it should.
    // Only the player's car: other cars' updates must not touch the player's clutch.
    if from_drive && player && PLAYER.load(Relaxed) == gb {
        let forward = player && rt_throttle() && b.engaged >= b.first && triggers[0] < 0.05 && triggers[1] > 0.05 && redline > 0.0 && !handbrake;
        // Where the slipping clutch holds the engine: from idle at a touch of RT to `HOLD` of its top at full RT.
        let top = HOLD * redline;
        let hold = if idle > 0.0 && idle < top { idle + (top - idle) * triggers[1].min(1.0) } else { top };
        let was = SLIP_GB.load(Relaxed) == gb;
        let was_hard = was && SLIP_HARD.load(Relaxed);
        // Sliding backwards with RT held in a forward gear, the driven wheels turning backwards (the clutch or
        // the handbrake let go while the car still travels backwards): the clutch slips in earnest
        // ([`SLIP_HARD`]), as one let out does. The engine comes down from where it was ([`slip_revs`]) and the
        // wheels get its torque and what it gives up on the way ([`clutch_torque`]), until they turn as fast as
        // it does ([`clutch_caught`]) or it is down at idle with them no longer turning backwards. From there
        // the game's own drivetrain, engine and wheels as one: an engine strong enough for the gear keeps them
        // spinning and revs up with them, a weaker one is pulled down by the tyres. Nothing holds its revs up.
        // (The user, 2026-12-12: natural, each car by its engine, even where the torque falls.)
        let speeds = tc::driven_speeds(rsi);
        let back_slide = speeds.is_some_and(|(_, road)| road < -BACK_SLIDE);
        let count = f32::from_bits(SLIP_REVS.load(Relaxed));
        let start_hard = forward && against && back_slide;
        let stay_hard =
            forward && was_hard && !clutch_caught(drive, count, hold) && (against || count > idle.max(0.0) + CAUGHT_UP * hold);
        let hard = start_hard || stay_hard;
        let keep = forward && was && !was_hard && drive < CATCH_UP * hold;
        SLIP_GB.store(if hard || against || keep { gb } else { 0 }, Relaxed);
        SLIP_HARD.store(hard, Relaxed);
        if !hard {
            SLIP_REVS.store(0, Relaxed);
            SLIP_RATE.store(0, Relaxed);
        }
        MAY_SLIP_GB.store(if forward { gb } else { 0 }, Relaxed);
        HOLD_REVS.store(hold.to_bits(), Relaxed);
        IDLE_REVS.store(idle.to_bits(), Relaxed);
        DRIVE_NOW.store(drive.to_bits(), Relaxed);
    }
    let turned = player && PLAYER.load(Relaxed) == gb && b.sane() && now.saturating_sub(FIXED_AT.load(Relaxed)) < 150;
    #[cfg(feature = "shop-diag")]
    if from_drive && player && PLAYER.load(Relaxed) == gb {
        // Flags: 1 our clutch slips, 2 it may, 4 the wheels turn against the gear, 8 turned round, 0x10 manual,
        // 0x20 the clutch is in, 0x40 traction control holds back, 0x80 the handbrake is on, 0x100 the clutch
        // slips in earnest (sliding backwards).
        let flags = u32::from(SLIP_GB.load(Relaxed) == gb)
            | u32::from(MAY_SLIP_GB.load(Relaxed) == gb) << 1
            | u32::from(against) << 2
            | u32::from(turned) << 3
            | u32::from(MANUAL.load(Relaxed)) << 4
            | u32::from(clutch_in()) << 5
            | u32::from(tc::ACTIVE.load(Relaxed)) << 6
            | u32::from(handbrake) << 7
            | u32::from(SLIP_HARD.load(Relaxed)) << 8;
        torque_diag::gearbox(&b, own_state, throttle, drive, revs_now, idle, redline, triggers, flags);
    }
    if player && PLAYER.load(Relaxed) == gb {
        static LAST_LOG: AtomicU64 = AtomicU64::new(0);
        if now.saturating_sub(LAST_LOG.load(Relaxed)) >= 300 {
            LAST_LOG.store(now, Relaxed);
            // SAFETY: the gearbox the title is about to update.
            let (state, cut): (i32, u8) = unsafe { (rd(gb, DRIVE_STATE), rd(gb, 0x6c)) };
            tracing::info!(turned, slip = SLIP_GB.load(Relaxed) == gb, drive, engaged = b.engaged, wanted = b.wanted, state, cut, throttle, rpm = revs_now * 9.549_297, rt = triggers[1], "rt gearbox");
        }
    }
    TURNED_GB.store(if turned { gb } else { 0 }, Relaxed);
    if turned && !MANUAL.load(Relaxed) && in_vehicle() != Some(false) {
        UNDER_WAY.with(|u| u.borrow_mut().push((regs.ret, gb, b.highest, b.lowest)));
        // SAFETY: the player's gearbox during its update; restored on return.
        unsafe {
            wr(gb, HIGHEST, b.first);
            wr(gb, LOWEST, b.first);
        }
        regs.ret = AFTER.load(Relaxed) as u64;
        return;
    }
    if !player || PLAYER.load(Relaxed) != gb || !MANUAL.load(Relaxed) || !b.sane() || in_vehicle() == Some(false) {
        // In automatic too, with RT held, the return is taken: the slipping clutch is set after the update
        // (the gear limits go back as they were).
        if player && PLAYER.load(Relaxed) == gb && MAY_SLIP_GB.load(Relaxed) == gb && in_vehicle() != Some(false) {
            UNDER_WAY.with(|u| u.borrow_mut().push((regs.ret, gb, b.highest, b.lowest)));
            regs.ret = AFTER.load(Relaxed) as u64;
        }
        return;
    }
    // SAFETY: the ratio table of a sane gearbox has `gears` entries.
    let ratios: Vec<f32> = unsafe {
        let table: u64 = rd(gb, RATIOS);
        if !pointer_ok(table & !7) {
            return;
        }
        (0..b.gears as u64).map(|g| ((table + 4 * g) as *const f32).read_unaligned()).collect()
    };
    // The engine's revs in gear `g` at this road speed, as a share of its top:
    // they scale with the ratio (the wheels turn as fast in either gear).
    let now_ratio = ratios.get(b.engaged as usize).copied().unwrap_or(0.0);
    // While our clutch slips in earnest the engine turns on its own: the wheels' speed at the engine says how
    // fast the road is in this gear.
    let road_revs = if SLIP_GB.load(Relaxed) == gb && SLIP_HARD.load(Relaxed) { f32::from_bits(DRIVE_NOW.load(Relaxed)).max(0.0) } else { revs_now };
    let revs = |g: i32| {
        let r = ratios.get(g as usize).copied()?;
        let share = road_revs * r / now_ratio / redline;
        (share.is_finite() && r > 0.0).then_some(share)
    };
    // Only when the numbers look like an engine turning in a forward gear.
    // Turned round with RT held, the engine's revs say nothing of the road speed in another gear (the
    // wheels turn against the car's way): no downshift is refused then.
    let trusted = !turned && now_ratio > 0.0 && redline > idle && idle > 0.0 && revs_now >= 0.0 && revs_now <= 1.5 * redline;
    // Quick shift: any gear at any speed, down to first from fourth at full speed too (the user, 2026-12-12:
    // "even if it is not logical"); the engine is then spun past its top by the wheels and holds them back.
    let guarded = trusted && !QUICK_SHIFT.load(Relaxed);
    let pending = PENDING.swap(0, Relaxed);
    let (gear, refused) = decide(&b, HELD.load(Relaxed), pending, |g| if guarded { revs(g) } else { None });
    if refused > 0 {
        REFUSED_AT.store(now.max(1), Relaxed);
        tracing::info!(gear, "manual gearbox: downshift refused (over-rev)");
    }
    HELD.store(gear, Relaxed);
    let (highest, lowest) = limits(&b, gear);
    if QUICK_SHIFT.load(Relaxed) && quick_gear(&b, highest) {
        // The gear itself, before the update sees it: no gear wanted that is not in, so the game's clutch
        // (travel, share and where it is headed: all the way out) and its throttle stay as they are, and its
        // own count of a change under way starts again.
        // SAFETY: the player's gearbox the title is about to update; a gear inside its range.
        unsafe {
            wr(gb, ENGAGED, highest);
            wr(gb, WANTED, highest);
            wr(gb, CLUTCH_TRAVEL, 1.0f32);
            wr(gb, CLUTCH_SHARE, 1.0f32);
            wr(gb, CLUTCH_TARGET, 1.0f32);
            wr(gb, SHIFT_TIME, 0.0f32);
        }
    }
    UNDER_WAY.with(|u| u.borrow_mut().push((regs.ret, gb, b.highest, b.lowest)));
    // SAFETY: the player's gearbox during its update; restored on return.
    unsafe {
        wr(gb, HIGHEST, highest);
        wr(gb, LOWEST, lowest);
    }
    regs.ret = AFTER.load(Relaxed) as u64;
}

unsafe extern "C" fn update_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, gb, highest, lowest)) = UNDER_WAY.with(|u| u.borrow_mut().pop()) else {
        // Every taken return was pushed: cannot happen.
        std::process::abort();
    };
    // SAFETY: the stub's slot; the gearbox the update just finished with.
    unsafe {
        *slot = ret;
        wr(gb, HIGHEST, highest);
        wr(gb, LOWEST, lowest);
        // The clutch held: no torque to the wheels for the rest of this step (the drivetrain after the
        // update reads the drive state); the game's own state goes back at the next update's entry.
        // Turned round with RT held: the game cuts the drive (state 1 or 2 with the byte at +0x6c set, or
        // none); full torque instead, the game's own state back at the next update's entry.
        // Turned round with RT held: the game locks the engine to the wheels, which turn backwards, so
        // its revs fall to idle and its torque with them. A slipping clutch instead (state 4): the engine
        // keeps its own revs (ours, below) and the game's next step gives the wheels its torque at those
        // revs plus a pull towards its speed (0x14519bf80: the difference in speed times the engine's inertia
        // times `+0x58`, each step), as a clutch let out on a car rolling the other way does.
        // The game's own cut (state 1 or 2 with the byte at +0x6c set) while RT is held in a forward gear: a
        // slipping clutch from now on instead.
        if !clutch_in() && SLIP_GB.load(Relaxed) != gb && MAY_SLIP_GB.load(Relaxed) == gb {
            let own: i32 = rd(gb, DRIVE_STATE);
            // Only with the engine bogged down (the game cuts the drive so it does not stall): at the top of
            // its revs the cut is the limiter's, and a slip there would toggle with it every few steps.
            let engine = ENGINE.load(Relaxed);
            let hold = f32::from_bits(HOLD_REVS.load(Relaxed));
            let bogged = engine != 0 && hold > 0.0 && rd::<f32>(engine, ENGINE_REVS) < 0.8 * hold;
            if (own == 1 || own == 2) && rd::<u8>(gb, 0x6c) != 0 && bogged {
                SLIP_GB.store(gb, Relaxed);
            }
        }
        if !clutch_in() && SLIP_GB.load(Relaxed) == gb {
            let own: i32 = rd(gb, DRIVE_STATE);
            if (0..=4).contains(&own) {
                if let Ok(mut saved) = DRIVE_SAVED.lock() {
                    *saved = Some((gb, own));
                }
                wr(gb, DRIVE_STATE, DRIVE_SLIP);
                let engine = ENGINE.load(Relaxed);
                let hold = f32::from_bits(HOLD_REVS.load(Relaxed));
                // Per step of the physics (several a frame, back to back): its own length, not the clock.
                let dt = match f32::from_bits(STEP_DT.load(Relaxed)) {
                    d if d > 0.0 => d,
                    _ => 1.0 / 60.0,
                };
                if SLIP_HARD.load(Relaxed) {
                    // Sliding backwards: a clutch that really slips. The engine turns at our own count of its
                    // revs (from where it was when this began; the game's steps in between pull the engine
                    // itself about), coming down towards idle; the wheels get its torque and what it gives up
                    // on the way, nothing else ([`wheels_given`], at the next step).
                    // All of the clutch here. Less does not reach the wheels: the game's step works `+0x58` out
                    // again from the clutch's travel (`+0x54`; 0x14519d530, from 0x14519c470) before it gives
                    // them their torque. It only reaches the throttle, read before that (0x14519da80), which
                    // the game shuts for a clutch still coming in (`+0x58` to the power 0.4, 40% at a tenth;
                    // measured 2026-12-12: the engine stayed at 146 Nm and the wheels never caught up).
                    wr(gb, CLUTCH_SHARE, 1.0f32);
                    if engine != 0 {
                        let from = match f32::from_bits(SLIP_REVS.load(Relaxed)) {
                            r if r > 0.0 => r,
                            _ => rd::<f32>(engine, ENGINE_REVS),
                        };
                        let idle = f32::from_bits(IDLE_REVS.load(Relaxed));
                        let to = slip_revs(from, idle, dt);
                        SLIP_RATE.store(((to - from) / dt).to_bits(), Relaxed);
                        SLIP_REVS.store(to.to_bits(), Relaxed);
                        wr(engine, ENGINE_REVS, to);
                    }
                } else {
                    // Elsewhere (the game's own cut with the engine bogged, the wheels turning backwards at a
                    // crawl): all of the engine through the clutch, which ties it to the wheels; its revs
                    // nudged up towards where RT holds them.
                    wr(gb, CLUTCH_SHARE, 1.0f32);
                    if engine != 0 && hold > 0.0 {
                        let revs: f32 = rd(engine, ENGINE_REVS);
                        let to = if revs < hold { (revs.max(0.0) + SOFT_RISE * dt).min(hold) } else { hold };
                        wr(engine, ENGINE_REVS, to);
                    }
                }
            }
        }
        // The clutch: the driver's (manual), or launch control's while it holds the revs.
        if clutch_in() && PLAYER.load(Relaxed) == gb {
            // Let out again, the clutch slips from the engine's revs then.
            SLIP_REVS.store(0, Relaxed);
            SLIP_RATE.store(0, Relaxed);
            let own: i32 = rd(gb, DRIVE_STATE);
            if (0..=4).contains(&own) {
                if let Ok(mut saved) = DRIVE_SAVED.lock() {
                    *saved = Some((gb, own));
                }
                wr(gb, DRIVE_STATE, DRIVE_NONE);
            }
            // Launch control: the engine's revs capped at its mark (rad/s at +0x34).
            let engine = ENGINE.load(Relaxed);
            if launch::HOLDING.load(Relaxed) && engine != 0 {
                let cap = launch::mark(SHOWN_TOP.load(Relaxed) as f32) / 9.549_297;
                let revs: f32 = rd(engine, ENGINE_REVS);
                if cap > 0.0 && revs.is_finite() && revs > cap {
                    wr(engine, ENGINE_REVS, cap);
                }
            }
        }
    }
}

fn log_line(gb: u64, b: &Box_, engine: [f32; 4], triggers: [f32; 2], player: bool) {
    static LAST: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
    let now = ms();
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    last.retain(|l| now.saturating_sub(l.1) < 5000);
    if let Some(l) = last.iter_mut().find(|l| l.0 == gb) {
        if now.saturating_sub(l.1) < 500 {
            return;
        }
        l.1 = now;
    } else if last.len() < 12 {
        last.push((gb, now));
    } else {
        return;
    }
    tracing::info!(
        gearbox = format_args!("{gb:#x}"),
        engaged = b.engaged,
        wanted = b.wanted,
        gears = b.gears,
        highest = b.highest,
        lowest = b.lowest,
        reverse = b.reverse,
        first = b.first,
        throttle = engine[0],
        rpm = engine[3] * 9.549_297,
        idle_rpm = engine[1] * 9.549_297,
        top_rpm = engine[2] * 9.549_297,
        lt = triggers[0],
        rt = triggers[1],
        player,
        manual = MANUAL.load(Relaxed),
        held = HELD.load(Relaxed),
        "manual gearbox: seen"
    );
}

/// The display's line now.
fn hud_line() -> String {
    let gear = match SHOWN_GEAR.load(Relaxed) {
        g if g < 0 => "N".to_owned(),
        0 => "R".to_owned(),
        g => g.to_string(),
    };
    let refused = ms().saturating_sub(REFUSED_AT.load(Relaxed)) < 600 && REFUSED_AT.load(Relaxed) != 0;
    format!(
        "{} {} {} {:.3} {} {} {} {} {} {:.0} {} {:.2} {} {}",
        // Paused, or in a garage's tuning menu: hidden (the display fades it out as on foot).
        u8::from(in_car() && !paused() && !shop::menu_up()),
        u8::from(MANUAL.load(Relaxed)),
        gear,
        f32::from_bits(SHOWN_REVS.load(Relaxed)),
        SHOWN_RPM.load(Relaxed),
        u8::from(refused),
        u8::from(CLUTCH.load(Relaxed)),
        drive::name(drive::SHOWN.load(Relaxed)),
        drive::OVERRIDDEN.load(Relaxed),
        f32::from_bits(SHOWN_SPEED.load(Relaxed)),
        SHOWN_TOP.load(Relaxed),
        f32::from_bits(SHOWN_THROTTLE.load(Relaxed)),
        tc::lamp(ms()),
        // Launch control: 0 off, 1 ready, 2 holding the revs.
        if launch::HOLDING.load(Relaxed) { 2 } else { u8::from(launch::PERCENT.load(Relaxed) > 0) }
    )
}

/// Keeps `VICTORY_MANUAL_HUD`'s file up to date (a thread of ours: no file
/// work in the title's update).
pub(crate) fn hud_thread(path: std::path::PathBuf) {
    let _ = std::thread::Builder::new().name("victory-manual-hud".into()).spawn(move || {
        let mut last = String::new();
        let mut was_in = false;
        let mut was_paused = false;
        let mut last_perf = String::new();
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let now_paused = paused();
            if now_paused != was_paused {
                was_paused = now_paused;
                tracing::info!(paused = now_paused, "manual6: game paused");
            }
            let now_in = in_car();
            if now_in != was_in {
                was_in = now_in;
                tracing::info!(
                    in_car = now_in,
                    finder = driving(),
                    seated = SEATED.load(Relaxed),
                    "manual6: display in car"
                );
            }
            // The performance figures beside the line, for the display's panel.
            let perf_text = perf::text(START.elapsed().as_secs_f64());
            if perf_text != last_perf {
                let file = path.with_file_name("manual6-perf.txt");
                let tmp = file.with_extension("tmp");
                if std::fs::write(&tmp, &perf_text).is_ok() {
                    let _ = std::fs::rename(&tmp, &file);
                }
                last_perf = perf_text;
            }
            let line = hud_line();
            if line != last {
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, &line).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
                last = line;
            }
        }
    });
}

/// Installs the gearbox hook (always: it only acts on the player's car,
/// and only in manual mode).
///
/// # Safety
/// `base` is the title's mapped image, and no title code runs yet.
pub unsafe fn install(base: usize) {
    if std::env::var("VICTORY_MANUAL").is_ok_and(|v| v == "0" || v == "off") {
        return;
    }
    BASE.store(base, Relaxed);
    stickers::install(base);
    MANUAL.store(env_on("VICTORY_MANUAL"), Relaxed);
    let stub = match callhook::after_stub(update_returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "manual gearbox not installed: no stub");
            return;
        }
    };
    AFTER.store(stub, Relaxed);
    if let Some(path) = std::env::var_os("VICTORY_MANUAL_HUD") {
        hud_thread(path.into());
    }
    // SAFETY: the caller's promise; `hook_entry` checks the prologue.
    // SAFETY: the thunk passes rsi as the second argument (rdx); Before's callers ignore it.
    let entered: callhook::Before = unsafe { std::mem::transmute(update_entered as unsafe extern "C" fn(*mut Regs, u64)) };
    match unsafe { callhook::hook_entry(base + UPDATE, &UPDATE_PROLOGUE, entered) } {
        Ok(()) => tracing::info!(
            at = format_args!("{:#x}", PREFERRED + UPDATE),
            manual = MANUAL.load(Relaxed),
            keys = ?*KEYS,
            "manual gearbox hooked (both shift buttons together switch it; VICTORY_MANUAL_KEYS up,down; clutch VICTORY_MANUAL_CLUTCH)"
        ),
        Err(e) => tracing::warn!(error = %e, "manual gearbox: update 0x145199c60 not hooked (another build?)"),
    }
    // SAFETY: as above; `redirect_call` checks the call.
    let spin: callhook::Before = unsafe { std::mem::transmute(engine_spun as unsafe extern "C" fn(*mut Regs, u64)) };
    match unsafe { callhook::redirect_call(base + ENGINE_SPIN_CALL, base + ENGINE_SPIN, spin) } {
        Ok(()) => tracing::info!("manual6: engine step hooked"),
        Err(e) => tracing::warn!(error = %e, "manual6: engine step not hooked (another build?)"),
    }
    // SAFETY: as above; `redirect_call` checks the call.
    let given: callhook::Before = unsafe { std::mem::transmute(wheels_given as unsafe extern "C" fn(*mut Regs, u64)) };
    match unsafe { callhook::redirect_call(base + WHEEL_TORQUE_CALL, base + WHEEL_TORQUE, given) } {
        Ok(()) => tracing::info!("manual6: wheel torque hooked"),
        Err(e) => tracing::warn!(error = %e, "manual6: wheel torque not hooked (another build?)"),
    }
    // SAFETY: as above.
    unsafe { install_rt_throttle(base) };
}

/// The engine's step (0x14519b420) calls 0x14519bf80 for the torque the wheels get: the gearbox in rcx, the
/// step's length in xmm1, the engine's torque now in xmm2 and its inertia in xmm3 (its revs and the wheels'
/// speed at the engine on the stack). With the clutch slipping (drive state 4) that is the engine's torque plus
/// the difference in speed times that inertia over the step, and the inertia itself is added to the wheels':
/// a clutch that ties them to the engine within a step or two, whatever the gear.
const WHEEL_TORQUE_CALL: usize = 0x519b97c;
const WHEEL_TORQUE: usize = 0x519bf80;

/// Before that call, while our clutch slips in earnest on the player's car: the wheels get what the engine
/// gives ([`clutch_torque`]) and none of its inertia. At the wheels that is the engine's torque times the gear,
/// so a tall gear pushes them less, as it does with the clutch gripping.
/// Measured 2026-12-12 (the user's drive): tied to the engine's revs instead, the wheels spun as hard in sixth
/// as in second.
unsafe extern "C" fn wheels_given(regs: *mut Regs, _drivetrain: u64) {
    // SAFETY: the thunk's saved registers; the gearbox the title is stepping.
    unsafe {
        let gb = (*regs).rcx;
        if gb == 0 || gb != PLAYER.load(Relaxed) || SLIP_GB.load(Relaxed) != gb || !SLIP_HARD.load(Relaxed) || clutch_in() {
            return;
        }
        if rd::<i32>(gb, DRIVE_STATE) != DRIVE_SLIP {
            return;
        }
        let torque = callhook::saved_xmm_f32(regs, 2);
        let inertia = callhook::saved_xmm_f32(regs, 3);
        if !torque.is_finite() || !inertia.is_finite() {
            return;
        }
        callhook::set_saved_xmm_f32(regs, 2, clutch_torque(torque, inertia, f32::from_bits(SLIP_RATE.load(Relaxed))));
        callhook::set_saved_xmm_f32(regs, 3, 0.0);
    }
}

/// The torque a slipping clutch gives the wheels (Nm at the engine): what the engine makes now, less what it
/// spends revving itself up, plus what it gives up coming down (`rate`: how fast its revs change, rad/s each
/// second; `inertia`: its own, kg m2). Never backwards.
fn clutch_torque(engine: f32, inertia: f32, rate: f32) -> f32 {
    let rate = if rate.is_finite() { rate } else { 0.0 };
    (engine - inertia.max(0.0) * rate).max(0.0)
}


/// The drivetrain's step (0x145198890) calls the engine's (0x145199370) with the engine in rcx, the torque
/// the clutch takes from it in xmm2 and the torque that reaches the wheels (no more than the clutch can carry)
/// in xmm1. With the clutch locked the two are the same; with it slipping, the game still takes all of the
/// first from the engine, which drags it to the wheels' speed in one step (to idle when they barely turn).
const ENGINE_SPIN_CALL: usize = 0x5198e23;
const ENGINE_SPIN: usize = 0x5199370;
/// The length of the drivetrain's last step on the player's car, seconds (f32 bits; 0: none yet).
static STEP_DT: AtomicU32 = AtomicU32::new(0);

/// Before the engine's step: while our clutch slips in earnest on the player's car, the engine gives up nothing
/// here, so it stays in its strong band and keeps pushing, as a slipping clutch does.
unsafe extern "C" fn engine_spun(regs: *mut Regs, drivetrain: u64) {
    // SAFETY: the thunk's saved registers; the drivetrain the title is stepping.
    unsafe {
        let engine = (*regs).rcx;
        if engine == 0 || engine != ENGINE.load(Relaxed) || !pointer_ok(drivetrain) {
            return;
        }
        let data: u64 = rd(drivetrain, 0x10);
        if !pointer_ok(data) {
            return;
        }
        let gb: u64 = rd(data, 0x2a8);
        if gb == 0 || gb != PLAYER.load(Relaxed) {
            return;
        }
        #[cfg(feature = "shop-diag")]
        torque_diag::engine(
            ms(),
            ((&raw const (*regs).ret as u64 + 0x28) as *const f32).read_unaligned(),
            drivetrain,
            data,
            gb,
            engine,
            [callhook::saved_xmm_f32(regs, 1), callhook::saved_xmm_f32(regs, 2), callhook::saved_xmm_f32(regs, 3)],
            f32::from_bits(HOLD_REVS.load(Relaxed)),
            f32::from_bits(SHOWN_SPEED.load(Relaxed)),
        );
        if clutch_in() {
            return;
        }
        let taken = callhook::saved_xmm_f32(regs, 2);
        let reached = callhook::saved_xmm_f32(regs, 1);
        if !taken.is_finite() || !reached.is_finite() {
            return;
        }
        // The step's length (the fifth argument, on the stack above the return address): the slipping
        // clutch revs the engine up by it.
        let dt = ((&raw const (*regs).ret as u64 + 0x28) as *const f32).read_unaligned();
        if dt.is_finite() && dt > 0.0 && dt < 0.1 {
            STEP_DT.store(dt.to_bits(), Relaxed);
        }
        // Clutch gripping, RT held in a forward gear: the game caps the torque the wheels get at what their tyres
        // grip and throws the rest away, though the engine still gives all of it; the engine bogs and the car
        // slows as if the engine were weaker. The torque beyond the grip goes to the wheels instead (up to twice
        // the grip: no more than a burst), where it spins them up, as an engine stronger than its tyres does.
        let mut reached = reached;
        if SLIP_GB.load(Relaxed) != gb && MAY_SLIP_GB.load(Relaxed) == gb && taken.abs() > reached.abs() && reached.abs() > 1.0 {
            let more = taken.abs().min(2.0 * reached.abs()).copysign(reached);
            wr(data, 0x334, more);
            wr(data, 0x338, (taken.abs() - more.abs()).copysign(taken));
            reached = more;
        }
        // While our clutch slips in earnest the engine keeps the revs we gave it this step: the game's own
        // torque here would set it to the wheels' speed (to idle when they barely turn, where it has no torque
        // left).
        let _ = reached;
        if SLIP_GB.load(Relaxed) == gb && SLIP_HARD.load(Relaxed) {
            callhook::set_saved_xmm_f32(regs, 2, 0.0);
        }
    }
}

// ---- RT stays the throttle (no "brake until stopped" after the car turns round) ---------------------
/// 0x1406ad5e0 takes a vehicle's driving controls for this step (rdx: throttle at `+0x10`, brake at
/// `+0x14`, 0 to 1) and copies them into the vehicle (r9): into `+0x2a0` (via 0x1402c6290, from the controls at `+0x10`), then into
/// the control block at `+0x2e30` (its `+0x1a8` / `+0x1ac`), whose `+0x2a8` is the gearbox. Seen with
/// hardware write watches (2026-12-09): every later copy comes from here, so a change here reaches the
/// wheels, the gearbox and the brake lights alike. With RT held and the car moving backwards relative
/// to its nose (spun round at speed) the controls arrive as throttle 0, brake = RT, until it nearly stops.
const CONTROLS_IN: usize = 0x06a_d5e0;
/// `push rsi; push rdi; sub rsp, 0x48`.
const CONTROLS_IN_PROLOGUE: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x48];
const IN_THROTTLE: u64 = 0x10;
const IN_BRAKE: u64 = 0x14;
const VEHICLE_BLOCK: u64 = 0x2e30;
const BLOCK_GEARBOX: u64 = 0x2a8;

/// On unless `VICTORY_RT_THROTTLE=0`.
static RT_THROTTLE: LazyLock<bool> = LazyLock::new(|| !std::env::var("VICTORY_RT_THROTTLE").is_ok_and(|v| v == "0" || v == "off"));
/// The menu's switch for all that helps a slide backwards (menu.ini `slide=0`: off): RT staying the throttle
/// while the car travels against its gear (off, the game's own way: RT brakes it to a stop first), and with
/// it the slipping clutch that keeps the driven wheels spinning there.
static SLIDE_AID: AtomicBool = AtomicBool::new(true);

pub fn set_slide_aid(on: bool) {
    SLIDE_AID.store(on, Relaxed);
}

fn rt_throttle() -> bool {
    *RT_THROTTLE && SLIDE_AID.load(Relaxed)
}
/// `VICTORY_RT_LOG=1`: the player's controls in the log, five times a second.
static RT_LOG: LazyLock<bool> = LazyLock::new(|| true);

static CI_CALLS: AtomicU64 = AtomicU64::new(0);
static CI_PLAYER: AtomicU64 = AtomicU64::new(0);
static CI_FIX: AtomicU64 = AtomicU64::new(0);
/// When the controls were last fixed (ms): the car is turned round with RT held.
static FIXED_AT: AtomicU64 = AtomicU64::new(0);
/// The player's gearbox while turned round with RT held: full torque to the wheels after its update.
static TURNED_GB: AtomicU64 = AtomicU64::new(0);
/// The return address of 0x145198890's call of 0x1451998f0 (which jumps on to the update).
const DRIVE_CALL_RET: usize = 0x0519_8b85;
/// Wheels turning against the gear past this (rad/s at the engine, about 20 rpm).
const AGAINST: f32 = 2.0;
/// The drive state of a slipping clutch: the wheels get the engine's torque times `+0x58`, the engine
/// turns on its own.
const DRIVE_SLIP: i32 = 4;
/// How much of the engine's torque the slipping clutch passes (0 to 1).
const CLUTCH_SHARE: u64 = 0x58;
/// The clutch's travel (0 in, 1 out; the share is worked out from it each step) and where it is headed (0
/// while a gear is wanted that is not in yet), and the time a gear change has waited with the clutch in.
const CLUTCH_TRAVEL: u64 = 0x54;
const CLUTCH_TARGET: u64 = 0x60;
const SHIFT_TIME: u64 = 0x70;
/// The gearbox whose clutch slips (the player's, from turning against the gear until the wheels catch up).
static SLIP_GB: AtomicU64 = AtomicU64::new(0);
/// The clutch grips again when the wheels turn this share of the engine's speed.
const CATCH_UP: f32 = 0.97;
/// Slipping in earnest, it grips again when the wheels turn as fast as the engine, to within this share of the
/// speed RT holds the engine at (11 rad/s on the measured car).
const CAUGHT_UP: f32 = 0.03;
/// The clutch slips in earnest ([`slip_revs`]) while the car slides backwards: set at each update.
static SLIP_HARD: AtomicBool = AtomicBool::new(false);
/// Sliding backwards: the road passes under the driven wheels this fast backwards (m/s, about 7 km/h).
const BACK_SLIDE: f32 = 2.0;
/// A slipping clutch holds the engine at this share of its top with RT fully held (its strong band, below the
/// limiter); less RT, nearer idle.
const HOLD: f32 = 0.75;
/// The gearbox that may start slipping this step (RT held in a forward gear), the hold (rad/s), and the
/// engine of the player's drivetrain, with its speed (rad/s) at `+0x34`.
static MAY_SLIP_GB: AtomicU64 = AtomicU64::new(0);
static HOLD_REVS: AtomicU32 = AtomicU32::new(0);
static ENGINE: AtomicU64 = AtomicU64::new(0);
const ENGINE_REVS: u64 = 0x34;
/// The torque the engine makes now (Nm).
const ENGINE_TORQUE: u64 = 0x3c;
/// How fast the engine comes down while a clutch let out bites, rad/s each second: the wheels get the engine's
/// torque plus this times its inertia ([`clutch_torque`]; 925 Nm more on the measured car, about its best
/// torque again).
const FALL: f32 = 5000.0;
/// How fast our count of the engine's revs changed at the last update (rad/s each second; f32 bits).
static SLIP_RATE: AtomicU32 = AtomicU32::new(0);
/// The nudge up of the other slip, rad/s each second.
const SOFT_RISE: f32 = 600.0;
/// The engine's revs while our clutch slips (rad/s, f32 bits; 0: it does not slip), the driven wheels' speed at
/// the engine at the last update (rad/s), the engine's idle (rad/s) and the handbrake (0 to 1) as the
/// player's controls last had it.
static SLIP_REVS: AtomicU32 = AtomicU32::new(0);
static DRIVE_NOW: AtomicU32 = AtomicU32::new(0);
static IDLE_REVS: AtomicU32 = AtomicU32::new(0);
static HANDBRAKE: AtomicU32 = AtomicU32::new(0);
const IN_HANDBRAKE: u64 = 0x1c;

/// Have the wheels (`drive`, rad/s at the engine) caught up with the engine of a clutch slipping in earnest,
/// which turns at `count` (our count of its revs, 0 before the first)? `hold`: where RT holds the engine, the
/// measure of how close is close enough.
fn clutch_caught(drive: f32, count: f32, hold: f32) -> bool {
    count > 0.0 && drive >= count - CAUGHT_UP * hold
}

/// The engine's revs for the next step of a clutch slipping in earnest, from `from`: down at [`FALL`], not
/// below `idle` (the game keeps it turning there).
fn slip_revs(from: f32, idle: f32, dt: f32) -> f32 {
    let idle = if idle.is_finite() { idle.max(0.0) } else { 0.0 };
    if from.is_finite() { (from - FALL * dt).max(idle) } else { idle }
}

// ---- Sitting in a car: does the pad reach the found car's controls? ------------------------------------
/// Each step the game copies the driver's controls into the car (a new block each step, so no address
/// to learn). While the player drives, those controls follow the pad: the throttle is RT, the brake LT,
/// the steering moves with the stick. Out of the car the last ones stay frozen while the pad goes on
/// (RT and LT aim and shoot, the stick walks). The display follows that: seated on the pad's word in
/// the controls, standing after a while of the pad doing things the controls do not.
static SEATED: AtomicBool = AtomicBool::new(true);
static FOOT: AtomicU32 = AtomicU32::new(0);
/// The left stick, -1 to 1 (the pad filter writes it).
static STICK_X: AtomicU32 = AtomicU32::new(0);
static LAST_STICK: AtomicU32 = AtomicU32::new(0);
static LAST_CONTROLS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
static CONTROLS_HOOKED: AtomicBool = AtomicBool::new(false);
/// Steps of the pad going unheard before the display hides (~30 a second).
const FOOT_STEPS: u32 = 12;

pub fn set_stick(x: f32) {
    STICK_X.store(x.clamp(-1.0, 1.0).to_bits(), Relaxed);
}

/// The display's "in a car": the found car seen in the last 1.5 s (it drops out for a moment now and
/// then), and the pad reaching its controls.
fn in_car() -> bool {
    let game = in_vehicle();
    game != Some(false)
        && PLAYER.load(Relaxed) != 0
        && ms().saturating_sub(PLAYER_SEEN.load(Relaxed)) < 1500
        && (game == Some(true) || !CONTROLS_HOOKED.load(Relaxed) || SEATED.load(Relaxed))
}

/// One step of the found car's controls against the pad.
fn seat_step(controls: u64) {
    let lt = f32::from_bits(TRIGGERS[0].load(Relaxed));
    let rt = f32::from_bits(TRIGGERS[1].load(Relaxed));
    let stick = f32::from_bits(STICK_X.load(Relaxed));
    // SAFETY: the controls this step reads next (throttle, brake, handbrake, steering, steering input).
    let now: [f32; 5] = unsafe { [rd(controls, IN_THROTTLE), rd(controls, IN_BRAKE), rd(controls, 0x1c), rd(controls, 0x20), rd(controls, 0x24)] };
    let mut changed = false;
    for (i, v) in now.iter().enumerate() {
        if LAST_CONTROLS[i].swap(v.to_bits(), Relaxed) != v.to_bits() {
            changed = true;
        }
    }
    let stick_moved = (stick - f32::from_bits(LAST_STICK.swap(stick.to_bits(), Relaxed))).abs() > 0.1;
    let (throttle, brake) = (now[0].abs(), now[1]);
    let follows = (rt >= 0.15 && (throttle - rt).abs() < 0.08) || (lt >= 0.15 && ((brake - lt).abs() < 0.08 || (throttle - lt).abs() < 0.08));
    let seated = follows || changed;
    let unheard = (rt >= 0.3 && throttle < 0.01 && brake < 0.01) || (lt >= 0.3 && throttle < 0.01 && brake < 0.01) || (stick_moved && !changed);
    if seated {
        FOOT.store(0, Relaxed);
        if !SEATED.swap(true, Relaxed) {
            tracing::info!(follows, changed, "manual6: in the car");
        }
    } else if unheard && FOOT.fetch_add(1, Relaxed) + 1 >= FOOT_STEPS && SEATED.swap(false, Relaxed) {
        tracing::info!(lt, rt, throttle, brake, stick, "manual6: out of the car");
    }
}

unsafe extern "C" fn controls_entered(regs: *mut Regs) {
    CI_CALLS.fetch_add(1, Relaxed);
    // SAFETY: the thunk's saved registers, during this call.
    let (controls, vehicle) = unsafe { ((*regs).rdx, (*regs).r9) };
    if !pointer_ok(controls) || !pointer_ok(vehicle) {
        return;
    }
    let player = PLAYER.load(Relaxed);
    if player == 0 {
        return;
    }
    // SAFETY: the vehicle this step copies the controls into (it writes its control block next).
    if unsafe { rd::<u64>(vehicle + VEHICLE_BLOCK, BLOCK_GEARBOX) } != player {
        return;
    }
    CI_PLAYER.fetch_add(1, Relaxed);
    #[cfg(feature = "garage-test")]
    garage::PLAYER_VEHICLE.store(vehicle, Relaxed);
    seat_step(controls);
    if let Some(store) = store_of(controls) {
        PLAYER_STORE.store(store, Relaxed);
    }
    let lt = f32::from_bits(TRIGGERS[0].load(Relaxed));
    let rt = f32::from_bits(TRIGGERS[1].load(Relaxed));
    // SAFETY: the controls this step reads next.
    let (throttle, brake): (f32, f32) = unsafe { (rd(controls, IN_THROTTLE), rd(controls, IN_BRAKE)) };
    // SAFETY: as above.
    let handbrake: f32 = unsafe { rd(controls, IN_HANDBRAKE) };
    HANDBRAKE.store(if handbrake.is_finite() { handbrake.to_bits() } else { 0 }, Relaxed);
    let fix = rt_throttle()
        && in_vehicle() != Some(false)
        && SEATED.load(Relaxed)
        && rt > 0.05
        && lt < 0.05
        && throttle.abs() < 0.01
        && brake > 0.01
        && SHOWN_GEAR.load(Relaxed) != 0;
    if fix {
        CI_FIX.fetch_add(1, Relaxed);
        FIXED_AT.store(ms(), Relaxed);
        // SAFETY: the controls, before the step copies them.
        unsafe {
            wr(controls, IN_THROTTLE, brake.max(rt).min(1.0));
            wr(controls, IN_BRAKE, 0.0f32);
        }
    }
    if *RT_LOG {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = ms();
        if now.saturating_sub(LAST.load(Relaxed)) >= 200 {
            LAST.store(now, Relaxed);
            // SAFETY: as above.
            let raw: Vec<String> = (0u64..0x40).step_by(4).map(|o| format!("{:.2}", unsafe { rd::<f32>(controls, o) })).collect();
            tracing::info!(lt, rt, throttle, brake, fix, controls = format_args!("{controls:#x}"), gear = SHOWN_GEAR.load(Relaxed), calls = CI_CALLS.load(Relaxed), player_calls = CI_PLAYER.load(Relaxed), fixes = CI_FIX.load(Relaxed), raw = %raw.join(" "), "rt throttle");
        }
    }
}

/// Diagnostic: 0x1402c6290 (r8 = the controls, fifth argument = where they go) from any caller, while RT
/// looks turned into the brake.
unsafe extern "C" fn copy_entered(regs: *mut Regs) {
    let lt = f32::from_bits(TRIGGERS[0].load(Relaxed));
    let rt = f32::from_bits(TRIGGERS[1].load(Relaxed));
    if rt < 0.5 || lt > 0.05 {
        return;
    }
    // SAFETY: the thunk's saved registers; the fifth argument above the return address.
    let (p, ret, fifth) = unsafe { ((*regs).r8, (*regs).ret, ((&raw const (*regs).ret as u64 + 0x28) as *const u64).read_unaligned()) };
    if !pointer_ok(p) {
        return;
    }
    // SAFETY: the controls the copy reads next.
    let v: Vec<f32> = (0u64..0x40).step_by(4).map(|o| unsafe { rd::<f32>(p, o) }).collect();
    if !v.iter().any(|x| (x - rt).abs() < 0.03) {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = ms();
    if now.saturating_sub(LAST.load(Relaxed)) < 150 {
        return;
    }
    LAST.store(now, Relaxed);
    let base = BASE.load(Relaxed) as u64;
    let raw: Vec<String> = v.iter().map(|x| format!("{x:.2}")).collect();
    tracing::info!(caller = format_args!("{:#x}", ret.wrapping_sub(base) + PREFERRED as u64), p = format_args!("{p:#x}"), fifth = format_args!("{fifth:#x}"), rt, raw = %raw.join(" "), "rt copy");
}

/// The drivetrain step 0x14026f7a0 (rcx: a context whose `+0x10` is the control block, vehicle + 0x2e30):
/// reads the block's throttle `+0x1a8` and brake `+0x1ac` (the block is also refilled by interpolating
/// two control snapshots, 0x1451349a0, so the controls' own fix may not reach it).
const DRIVE_STEP: usize = 0x026f_7a0;
const DRIVE_STEP_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
static DS_FIX: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn drive_step_entered(regs: *mut Regs) {
    let player = PLAYER.load(Relaxed);
    if player == 0 || !rt_throttle() {
        return;
    }
    // SAFETY: the thunk's saved registers, during this call.
    let ctx = unsafe { (*regs).rcx };
    if !pointer_ok(ctx) {
        return;
    }
    // SAFETY: the step's context; it reads the block next.
    let block: u64 = unsafe { rd(ctx, 0x10) };
    // SAFETY: as above.
    if !pointer_ok(block) || unsafe { rd::<u64>(block, BLOCK_GEARBOX) } != player {
        return;
    }
    let lt = f32::from_bits(TRIGGERS[0].load(Relaxed));
    let rt = f32::from_bits(TRIGGERS[1].load(Relaxed));
    // SAFETY: as above.
    let (throttle, brake): (f32, f32) = unsafe { (rd(block, 0x1a8), rd(block, 0x1ac)) };
    let fix = in_vehicle() != Some(false) && SEATED.load(Relaxed) && rt > 0.05 && lt < 0.05 && throttle.abs() < 0.01 && brake > 0.01 && SHOWN_GEAR.load(Relaxed) != 0;
    if fix {
        DS_FIX.fetch_add(1, Relaxed);
        // SAFETY: the player's control block, before the step reads it.
        unsafe {
            wr(block, 0x1a8, brake.max(rt).min(1.0));
            wr(block, 0x1ac, 0.0f32);
        }
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = ms();
    if rt > 0.05 && now.saturating_sub(LAST.load(Relaxed)) >= 200 {
        LAST.store(now, Relaxed);
        tracing::info!(lt, rt, throttle, brake, fix, fixes = DS_FIX.load(Relaxed), "rt block");
    }
}

// ---- The signals: where the game keeps a vehicle's throttle and brake for everyone to read -------------
/// 0x145299ca0 sets a named signal (rcx: the vehicle's signal store, rdx: the name's hash in its high
/// half, r8: the value, an f32 then a u32 kind). The driving controls are filled from it (0x145047db0
/// reads "throttle" 0xea0151dc and "brake" 0x0e83633c into them), and so are the brake lights and the
/// rest: a fix here reaches every reader.
const SIGNAL_SET: usize = 0x0529_9ca0;
/// `push r15; push r14; push r13`.
const SIGNAL_SET_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
const SIG_THROTTLE: u32 = 0xea01_51dc;
const SIG_BRAKE: u32 = 0x0e83_633c;
/// 0x145047db0 fills a vehicle's controls (its sixth argument) from its signal store (rdx).
const CONTROLS_FILL: usize = 0x0504_7db0;
const CONTROLS_FILL_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

static PLAYER_STORE: AtomicU64 = AtomicU64::new(0);
const FILLS: usize = 32;
static FILL_P: [AtomicU64; FILLS] = [const { AtomicU64::new(0) }; FILLS];
static FILL_S: [AtomicU64; FILLS] = [const { AtomicU64::new(0) }; FILLS];
static FILL_N: AtomicUsize = AtomicUsize::new(0);
static SIG_FIX: AtomicU64 = AtomicU64::new(0);

fn store_of(controls: u64) -> Option<u64> {
    (0..FILLS).find(|&i| FILL_P[i].load(Relaxed) == controls).map(|i| FILL_S[i].load(Relaxed))
}

unsafe extern "C" fn controls_fill_entered(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers; the sixth argument above the return address.
    let (store, controls) = unsafe { ((*regs).rdx, ((&raw const (*regs).ret as u64 + 0x30) as *const u64).read_unaligned()) };
    if !pointer_ok(store) || !pointer_ok(controls & !7) {
        return;
    }
    if let Some(i) = (0..FILLS).find(|&i| FILL_P[i].load(Relaxed) == controls) {
        FILL_S[i].store(store, Relaxed);
        return;
    }
    let i = FILL_N.fetch_add(1, Relaxed) % FILLS;
    FILL_S[i].store(store, Relaxed);
    FILL_P[i].store(controls, Relaxed);
}

unsafe extern "C" fn signal_set_entered(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers, during this call.
    let (store, name, value) = unsafe { ((*regs).rcx, ((*regs).rdx >> 32) as u32, (*regs).r8) };
    if name != SIG_THROTTLE && name != SIG_BRAKE {
        return;
    }
    if !rt_throttle() || store == 0 || store != PLAYER_STORE.load(Relaxed) || !pointer_ok(value & !3) {
        return;
    }
    let lt = f32::from_bits(TRIGGERS[0].load(Relaxed));
    let rt = f32::from_bits(TRIGGERS[1].load(Relaxed));
    if in_vehicle() == Some(false) || !SEATED.load(Relaxed) || rt <= 0.05 || lt >= 0.05 || SHOWN_GEAR.load(Relaxed) == 0 {
        return;
    }
    // SAFETY: the value the setter reads next (an f32 first).
    let v: f32 = unsafe { (value as *const f32).read_unaligned() };
    let new = if name == SIG_BRAKE { (v > 0.0).then_some(0.0f32) } else { (v < 0.01).then_some(rt) };
    if let Some(new) = new {
        SIG_FIX.fetch_add(1, Relaxed);
        FIXED_AT.store(ms(), Relaxed);
        // SAFETY: as above.
        unsafe { (value as *mut f32).write_unaligned(new) };
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = ms();
        if *RT_LOG && now.saturating_sub(LAST.load(Relaxed)) >= 200 {
            LAST.store(now, Relaxed);
            tracing::info!(signal = if name == SIG_BRAKE { "brake" } else { "throttle" }, was = v, now = new, fixes = SIG_FIX.load(Relaxed), "rt signal");
        }
    }
}

unsafe fn install_rt_throttle(base: usize) {
    if !*RT_THROTTLE && !*RT_LOG {
        return;
    }
    // SAFETY: the caller's promise; `hook_entry` checks the prologue.
    match unsafe { callhook::hook_entry(base + CONTROLS_IN, &CONTROLS_IN_PROLOGUE, controls_entered) } {
        Ok(()) => {
            CONTROLS_HOOKED.store(true, Relaxed);
            tracing::info!("RT stays the throttle after a spin (VICTORY_RT_THROTTLE=0 turns it off)")
        }
        Err(e) => tracing::warn!(error = %e, "RT throttle fix not hooked (another build?)"),
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { callhook::hook_entry(base + DRIVE_STEP, &DRIVE_STEP_PROLOGUE, drive_step_entered) } {
        tracing::warn!(error = %e, "rt block fix not hooked");
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { callhook::hook_entry(base + CONTROLS_FILL, &CONTROLS_FILL_PROLOGUE, controls_fill_entered) } {
        tracing::warn!(error = %e, "rt controls fill not hooked");
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { callhook::hook_entry(base + SIGNAL_SET, &SIGNAL_SET_PROLOGUE, signal_set_entered) } {
        tracing::warn!(error = %e, "rt signal fix not hooked");
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { callhook::hook_entry(base + 0x02c_6290, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55], copy_entered) } {
        tracing::warn!(error = %e, "rt copy probe not hooked");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peek_reads_or_says_no() {
        let v: u64 = 0x1122_3344_5566_7788;
        assert_eq!(peek::<u64>(&raw const v as u64), Some(v));
        assert_eq!(peek::<u64>(0), None);
        // Reserved, never committed: no fault, just None.
        let free = unsafe {
            use windows_sys::Win32::System::Memory::{MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc};
            VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE, PAGE_NOACCESS)
        } as u64;
        assert_eq!(peek::<u64>(free), None);
        assert_eq!(body_speed(0x1000_0000), None);
    }

    fn gearbox() -> Box_ {
        // Reverse at 0, first at 1, six forward gears (0..=6).
        Box_ { engaged: 2, wanted: 2, gears: 7, highest: 6, lowest: 0, reverse: 0, first: 1 }
    }

    fn fresh() -> PadSide {
        PadSide { keys: [Key::Up, Key::Up], pulse: [None, None], fired: [false, false] }
    }

    #[test]
    fn taps_shift_and_holds_pass_through() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = fresh();
        let keys = (pad::B, pad::X);
        // A tap of B while driving in manual: hidden from the title, one shift up.
        assert_eq!(step(&mut s, pad::B | pad::A, ms(0), true, true, false, keys), (pad::A, 0, false));
        assert_eq!(step(&mut s, pad::A, ms(100), true, true, false, keys), (pad::A, 1, false));
        // A slower tap (past the switch window, inside the tap time): still a shift, down.
        assert_eq!(step(&mut s, pad::X, ms(200), true, true, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(380), true, true, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, 0, ms(420), true, true, false, keys), (0, -1, false));
        // Held past the tap time: the title gets X, no shift.
        assert_eq!(step(&mut s, pad::X, ms(500), true, true, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(700), true, true, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(800), true, true, false, keys), (pad::X, 0, false));
        assert_eq!(step(&mut s, 0, ms(900), true, true, false, keys), (0, 0, false));
        // On foot: untouched, at once.
        assert_eq!(step(&mut s, pad::B, ms(1000), false, true, false, keys), (pad::B, 0, false));
        assert_eq!(step(&mut s, 0, ms(1050), false, true, false, keys), (0, 0, false));
    }

    #[test]
    fn quick_shift_shifts_on_the_press() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = fresh();
        let keys = (pad::B, pad::X);
        // The press itself shifts, hidden from the title; its release does not shift again.
        assert_eq!(step(&mut s, pad::B | pad::A, ms(0), true, true, true, keys), (pad::A, 1, false));
        assert_eq!(step(&mut s, pad::B | pad::A, ms(60), true, true, true, keys), (pad::A, 0, false));
        assert_eq!(step(&mut s, pad::A, ms(100), true, true, true, keys), (pad::A, 0, false));
        // Two quick taps: two shifts.
        assert_eq!(step(&mut s, pad::X, ms(200), true, true, true, keys), (0, -1, false));
        assert_eq!(step(&mut s, 0, ms(230), true, true, true, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(260), true, true, true, keys), (0, -1, false));
        // Held past the tap time the title gets the button, and nothing more shifts.
        assert_eq!(step(&mut s, pad::X, ms(460), true, true, true, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(560), true, true, true, keys), (pad::X, 0, false));
        assert_eq!(step(&mut s, 0, ms(600), true, true, true, keys), (0, 0, false));
        // Both at once is still the switch: the two presses cancel out.
        assert_eq!(step(&mut s, pad::B | pad::X, ms(700), true, true, true, keys), (0, 0, true));
        assert_eq!(step(&mut s, 0, ms(800), true, false, true, keys), (0, 0, false));
        // In automatic nothing shifts.
        assert_eq!(step(&mut s, pad::B, ms(900), true, false, true, keys), (0, 0, false));
        assert_eq!(step(&mut s, 0, ms(950), true, false, true, keys).1, 0);
    }

    #[test]
    fn quick_shift_puts_in_forward_gears_only() {
        // Six forward gears from 1 (0 is reverse).
        let b = |engaged| Box_ { engaged, ..gearbox() };
        let g = gearbox();
        assert!(quick_gear(&b(g.first), g.first + 1));
        assert!(quick_gear(&b(g.first + 2), g.first + 1));
        assert!(!quick_gear(&b(g.first + 1), g.first + 1), "already in");
        if g.first > 0 {
            assert!(!quick_gear(&b(g.first - 1), g.first), "out of reverse the game's own way");
            assert!(!quick_gear(&b(g.first), g.first - 1), "into reverse the game's own way");
        }
        assert!(!quick_gear(&b(g.first), g.gears), "past the top");
    }

    #[test]
    fn automatic_gives_the_buttons_back() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = fresh();
        let keys = (pad::B, pad::X);
        // Held: the title gets it after the switch window.
        assert_eq!(step(&mut s, pad::B, ms(0), true, false, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::B, ms(200), true, false, false, keys), (pad::B, 0, false));
        assert_eq!(step(&mut s, 0, ms(300), true, false, false, keys), (0, 0, false));
        // A quick tap: given to the title right after, briefly.
        assert_eq!(step(&mut s, pad::X, ms(400), true, false, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, 0, ms(450), true, false, false, keys), (pad::X, 0, false));
        assert_eq!(step(&mut s, 0, ms(480), true, false, false, keys), (pad::X, 0, false));
        assert_eq!(step(&mut s, 0, ms(520), true, false, false, keys), (0, 0, false));
    }

    #[test]
    fn both_shift_buttons_together_switch_once_and_are_hidden() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = fresh();
        let keys = (pad::B, pad::X);
        let both = pad::B | pad::X;
        assert_eq!(step(&mut s, pad::B, ms(0), true, false, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, both, ms(60), true, false, false, keys), (0, 0, true));
        assert_eq!(step(&mut s, both, ms(400), true, false, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::X, ms(450), true, true, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, 0, ms(500), true, true, false, keys), (0, 0, false));
        // Too far apart: not the switch (B passes in automatic, X is decided on its own).
        assert_eq!(step(&mut s, pad::B, ms(600), true, false, false, keys), (0, 0, false));
        assert_eq!(step(&mut s, pad::B, ms(800), true, false, false, keys), (pad::B, 0, false));
        assert_eq!(step(&mut s, both, ms(900), true, false, false, keys), (pad::B, 0, false));
        // L3 + R3 are the game's (its special ability): never touched.
        let sticks = pad::LS | pad::RS;
        assert_eq!(step(&mut fresh(), sticks, ms(0), true, false, false, keys), (sticks, 0, false));
    }

    #[test]
    fn a_clutch_let_out_brings_the_engine_down_until_the_wheels_turn_as_fast() {
        let (hold, idle, dt) = (377.0, 83.8, 1.0 / 120.0);
        // From the limiter: down step by step, to idle in under a tenth of a second, and no further.
        let mut revs = 500.0;
        let mut steps = 0;
        while revs > idle {
            let next = slip_revs(revs, idle, dt);
            assert!(next < revs && revs - next <= FALL * dt + 0.001);
            revs = next;
            steps += 1;
        }
        assert_eq!(revs, idle);
        assert!((9..=11).contains(&steps), "{steps} steps");
        assert_eq!(slip_revs(idle, idle, dt), idle);
        assert_eq!(slip_revs(f32::NAN, idle, dt), idle);
        assert_eq!(slip_revs(100.0, f32::NAN, dt), 100.0 - FALL * dt);
        // The wheels have caught up once they turn as fast as the engine does now, wherever that is.
        assert!(!clutch_caught(-210.0, 458.0, hold));
        assert!(!clutch_caught(150.0, 250.0, hold));
        assert!(clutch_caught(240.0, 250.0, hold));
        assert!(clutch_caught(300.0, 250.0, hold));
        // Before the first count there is nothing to catch.
        assert!(!clutch_caught(300.0, 0.0, hold));
    }

    #[test]
    fn a_slipping_clutch_gives_the_wheels_what_the_engine_gives() {
        let inertia = 0.185;
        // Holding its revs: the engine's torque, no more (the gear makes of it what it makes at the wheels).
        assert_eq!(clutch_torque(930.0, inertia, 0.0), 930.0);
        // Coming down from the limiter, it gives up what it had as well; revving up, it would keep some.
        assert!((clutch_torque(400.0, inertia, -FALL) - (400.0 + 925.0)).abs() < 0.1);
        assert!((clutch_torque(930.0, inertia, 900.0) - (930.0 - 166.5)).abs() < 0.1);
        // Never anything backwards.
        assert_eq!(clutch_torque(100.0, inertia, 900.0), 0.0);
        assert_eq!(clutch_torque(-64.0, inertia, 0.0), 0.0);
        assert_eq!(clutch_torque(500.0, inertia, f32::NAN), 500.0);
    }

    #[test]
    fn shifts_stay_in_the_forward_range_and_refuse_over_rev() {
        let b = gearbox();
        let free = |_| Some(0.5);
        assert_eq!(decide(&b, -1, 1, free), (3, 0));
        assert_eq!(decide(&b, 6, 2, free), (6, 0));
        assert_eq!(decide(&b, 1, -3, free), (1, 0));
        // Down from 4 to 3 would land at 1.2 of 3rd's top revs: refused.
        assert_eq!(decide(&b, 4, -1, |g| Some(if g == 3 { 1.2 } else { 0.6 })), (4, 1));
        // Unknown revs: allowed.
        assert_eq!(decide(&b, 4, -1, |_| None), (3, 0));
        // Quick shift asks with no revs: fourth down to first at any speed.
        assert_eq!(decide(&b, 4, -3, |_| None), (1, 0));
        // In reverse (engaged 0), held unknown: starts from first.
        let mut r = b;
        r.engaged = 0;
        assert_eq!(decide(&r, -1, 0, free), (1, 0));
    }

    #[test]
    fn limits_keep_reverse_in_first_and_respect_the_games_own() {
        let b = gearbox();
        assert_eq!(limits(&b, 3), (3, 3));
        assert_eq!(limits(&b, 1), (1, 0));
        let mut capped = b;
        capped.highest = 2; // a mission caps the car at second
        assert_eq!(limits(&capped, 5), (2, 2));
        let mut no_reverse = b;
        no_reverse.reverse = -1;
        assert_eq!(limits(&no_reverse, 1), (1, 1));
    }

    fn finder() -> Finder {
        Finder { candidates: Vec::new(), player: 0 }
    }

    #[test]
    fn the_player_is_the_car_following_a_partly_pressed_trigger() {
        let mut f = finder();
        let mut player = false;
        for i in 0..NEEDED {
            let t = 0.3 + i as f32 * 0.01;
            // Smoothed: a little behind the trigger (seen 0.953 for 0.941, 0.773 for 0.796).
            player = f.see(0x1000, t - 0.03, t, false, false, u64::from(i));
            assert!(!f.see(0x2000, 1.0, t, false, false, u64::from(i)), "an AI car at full throttle");
        }
        assert!(player);
        // The throttle stops following: no longer.
        for i in 0..20 {
            player = f.see(0x1000, 0.9, 0.4, false, false, 200 + i);
        }
        assert!(!player);
    }

    #[test]
    fn floored_and_released_find_the_player_and_a_red_light_keeps_it() {
        let mut f = finder();
        let (me, parked, ai) = (0x1000, 0x2000, 0x3000);
        let mut t = 0;
        let mut tick = |f: &mut Finder, rt: f32, mine: f32, theirs: f32| {
            t += 1;
            let r = (f.see(me, mine, rt, false, false, t), f.see(parked, 0.0, rt, false, false, t), f.see(ai, theirs, rt, false, false, t));
            r
        };
        // Floored, AI also on the gas: the parked car drops out; nobody is sure yet.
        for _ in 0..10 {
            tick(&mut f, 1.0, 1.0, 1.0);
        }
        // Released, AI keeps going: it drops out too.
        for _ in 0..30 {
            tick(&mut f, 0.0, 0.0, 1.0);
        }
        assert_eq!(tick(&mut f, 0.0, 0.0, 1.0), (true, false, false));
        // A red light: everyone at rest, for a long time. Still the player.
        for _ in 0..200 {
            tick(&mut f, 0.0, 0.0, 0.0);
        }
        assert_eq!(tick(&mut f, 1.0, 1.0, 0.0), (true, false, false));
    }

    #[test]
    fn a_shift_or_the_limiter_shutting_the_throttle_keeps_the_player() {
        let mut f = finder();
        for i in 0..NEEDED {
            f.see(0x1000, 0.5, 0.5, false, false, u64::from(i));
        }
        // Floored, but the game holds the throttle shut while it shifts: no loss.
        for i in 0..50 {
            assert!(f.see(0x1000, 0.0, 1.0, true, false, 100 + i));
        }
        // An AI car at full throttle all along never takes over.
        for i in 0..200 {
            assert!(!f.see(0x2000, 1.0, 1.0, false, false, 200 + i));
            assert!(f.see(0x1000, 1.0, 1.0, false, false, 200 + i));
        }
    }

    #[test]
    fn a_driver_on_the_keyboard_is_found_by_the_gas_key() {
        // No trigger at all: the gas key held reads as a full one, the key let go as a released one.
        let mut f = Finder { candidates: Vec::new(), player: 0 };
        let (me, parked, ai) = (0x1000, 0x2000, 0x3000);
        for i in 0..300u64 {
            let held = i % 100 < 60;
            let rt = if held { 1.0 } else { 0.0 };
            // The throttle takes a moment to follow the key: nothing is held against a car in that time.
            let since = if held { i % 100 } else { i % 100 - 60 };
            let mine = if held { (since as f32 * 0.2).min(1.0) } else { (1.0 - since as f32 * 0.2).max(0.0) };
            let unsure = since < 8;
            let r = (f.see(me, mine, rt, false, unsure, i), f.see(parked, 0.0, rt, false, unsure, i), f.see(ai, 0.6, rt, false, unsure, i));
            if i > 80 {
                assert_eq!(r, (true, false, false), "step {i}");
            }
        }
        // Backing up on the brake key (the game makes it the gas): the car is kept.
        for i in 300..400u64 {
            assert!(f.see(me, 0.8, 0.0, false, true, i), "step {i}");
        }
    }
}
