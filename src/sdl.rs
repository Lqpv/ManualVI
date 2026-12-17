//! Pads the runner reads through SDL3.
//!
//! The runners of this family load `SDL3.dll` at run time and ask Windows for its functions by name
//! (`GetProcAddress`); when SDL starts, every pad comes through it and the runner never calls XInput, so the
//! filter on `XInputGetState` sees nothing. Each pass the runner calls `SDL_UpdateGamepads`, then
//! `SDL_GetGamepadButton` and `SDL_GetGamepadAxis` for every button and axis of every pad.
//!
//! The runner's `GetProcAddress` import is pointed here: for those three names it gets our functions. On the
//! first question about a pad after an update, the pad's whole state is read from SDL, put through the same
//! filter as an XInput reading ([`super::filter`]) and kept; the runner's questions are answered from it.
//! Nothing in it knows which runner this is. `MANUAL6_SDL=0` leaves SDL alone (the mod's pad buttons then
//! work only for pads the runner reads through XInput or as PlayStation HID reports).
//!
//! A runner may read a PlayStation pad twice, through SDL and from its HID reports, and use one of the two.
//! The filter must see a pad once (a pad seen twice shifts twice), so while the HID reports of a PlayStation
//! pad are being filtered, SDL's copy of a PlayStation pad gets the same answer and no filtering of its own.

use std::ffi::{c_int, c_void};
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize};
use std::time::Instant;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

type GetProc = unsafe extern "system" fn(*mut c_void, *const u8) -> usize;
type GetButton = unsafe extern "C" fn(*mut c_void, c_int) -> u8;
type GetAxis = unsafe extern "C" fn(*mut c_void, c_int) -> i16;
type Update = unsafe extern "C" fn();

/// What the runner's `GetProcAddress` import held before it pointed here.
pub(super) static GET_PROC: AtomicUsize = AtomicUsize::new(0);
static BUTTON: AtomicUsize = AtomicUsize::new(0);
static AXIS: AtomicUsize = AtomicUsize::new(0);
static UPDATE: AtomicUsize = AtomicUsize::new(0);
/// Counts the runner's updates: a pad's kept state is good for one.
static TICK: AtomicU32 = AtomicU32::new(0);
static SAID: AtomicBool = AtomicBool::new(false);
/// When a pad was last read here, in milliseconds since the first reading, plus one (0: never).
static READ_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FIRST: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Whether the runner is reading its pads through SDL now (one was read here in the last half second). Its
/// XInput reads are then only questions on the side (is a pad there, its battery), and the same pad must not
/// go through the filter a second time by them.
pub(super) fn active() -> bool {
    let at = READ_AT.load(Relaxed);
    at != 0 && FIRST.get().is_some_and(|first| (first.elapsed().as_millis() as u64 + 1).saturating_sub(at) < 500)
}

/// SDL3.dll, as the runner named it when it asked for the functions.
static MODULE: AtomicUsize = AtomicUsize::new(0);

/// SDL's buttons (`SDL_GamepadButton`, by position: south is Xbox A and PlayStation cross) and the gearbox's
/// bits (the runner's GameInput ones, as in [`super::BUTTONS`]). The guide button (5) is not the game's.
const BUTTONS: [(c_int, u32); 14] = [
    (0, 0x4),     // south: A
    (1, 0x8),     // east: B
    (2, 0x10),    // west: X
    (3, 0x20),    // north: Y
    (4, 0x2),     // back: VIEW
    (6, 0x1),     // start: MENU
    (7, 0x1000),  // left stick
    (8, 0x2000),  // right stick
    (9, 0x400),   // left shoulder
    (10, 0x800),  // right shoulder
    (11, 0x40),   // up
    (12, 0x80),   // down
    (13, 0x100),  // left
    (14, 0x200),  // right
];
const LEFT_X: usize = 0;
const LEFT_TRIGGER: usize = 4;
const RIGHT_TRIGGER: usize = 5;
const AXES: usize = 6;
/// SDL's axes go to this (triggers from 0, sticks from its negative).
const FULL: f32 = 32767.0;

/// One pad's state for the runner's current pass: the buttons as the gearbox's bits, after the filter.
#[derive(Clone, Copy)]
struct Pad {
    handle: usize,
    tick: u32,
    read: Instant,
    /// A DualShock or DualSense (SDL's kinds 4 to 6).
    sony: bool,
    bits: u32,
    axes: [i16; AXES],
}

const PADS: usize = 8;
static KEPT: Mutex<[Option<Pad>; PADS]> = Mutex::new([None; PADS]);

/// Points the runner's `GetProcAddress` import here (before its input starts and loads SDL).
pub(super) unsafe fn hook() {
    if std::env::var("MANUAL6_SDL").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        tracing::info!("manual6: SDL's pads left alone (MANUAL6_SDL=0)");
        return;
    }
    // SAFETY: our function has GetProcAddress's signature.
    let original = unsafe { super::hook_import("kernel32", b"GetProcAddress", get_proc as *const () as usize, &GET_PROC) };
    // A runner that imports SDL3.dll in the ordinary way instead: the same three, in its import table.
    // SAFETY: each of ours has the signature of the function it replaces.
    let direct = unsafe {
        let b = super::hook_import("sdl3", b"SDL_GetGamepadButton", button as *const () as usize, &BUTTON);
        let a = super::hook_import("sdl3", b"SDL_GetGamepadAxis", axis as *const () as usize, &AXIS);
        super::hook_import("sdl3", b"SDL_UpdateGamepads", update as *const () as usize, &UPDATE);
        b != 0 && a != 0
    };
    if direct && !SAID.swap(true, Relaxed) {
        tracing::info!("manual6: pad input hooked (SDL: the runner's pads come through it)");
    }
    if original == 0 && !direct {
        tracing::info!("manual6: the runner asks for no functions by name: pads through SDL are not filtered");
    }
}

/// Whether SDL calls the pad a PlayStation one (`SDL_GetGamepadType`: 4 PS3, 5 PS4, 6 PS5).
fn playstation(pad: usize) -> bool {
    static KIND: AtomicUsize = AtomicUsize::new(0);
    let mut kind = KIND.load(Relaxed);
    if kind == 0 {
        let mut module = MODULE.load(Relaxed) as *mut c_void;
        if module.is_null() {
            // SAFETY: a NUL-terminated name ("SDL3.dll").
            module = unsafe { GetModuleHandleW([83u16, 68, 76, 51, 46, 100, 108, 108, 0].as_ptr()) };
        }
        // SAFETY: Windows' own GetProcAddress (this DLL's import, not the runner's) on SDL's module.
        kind = unsafe { GetProcAddress(module, c"SDL_GetGamepadType".as_ptr().cast()) }.map_or(1, |f| f as usize);
        KIND.store(kind, Relaxed);
    }
    if kind == 1 {
        return false;
    }
    // SAFETY: SDL's function with an open pad of the runner's.
    let kind: unsafe extern "C" fn(*mut c_void) -> c_int = unsafe { std::mem::transmute(kind) };
    matches!(unsafe { kind(pad as *mut c_void) }, 4..=6)
}

/// The runner's `GetProcAddress`: SDL's three reading functions are answered with ours.
unsafe extern "system" fn get_proc(module: *mut c_void, name: *const u8) -> usize {
    // SAFETY: the original GetProcAddress, kept before the import pointed here; the runner's own arguments.
    let original: GetProc = unsafe { std::mem::transmute(GET_PROC.load(Relaxed)) };
    let real = unsafe { original(module, name) };
    // (A name below 0x10000 is an ordinal, not text.)
    if real == 0 || (name as usize) < 0x1_0000 {
        return real;
    }
    // SAFETY: the name is NUL-terminated text, by GetProcAddress's contract: read one byte at a time.
    let starts = unsafe { (0..4).all(|i| *name.add(i) == b"SDL_"[i]) };
    if !starts {
        return real;
    }
    // SAFETY: as above.
    let text = unsafe { std::ffi::CStr::from_ptr(name.cast()) }.to_bytes();
    let ours = match text {
        b"SDL_GetGamepadButton" => {
            BUTTON.store(real, Relaxed);
            button as *const () as usize
        }
        b"SDL_GetGamepadAxis" => {
            AXIS.store(real, Relaxed);
            axis as *const () as usize
        }
        b"SDL_UpdateGamepads" => {
            UPDATE.store(real, Relaxed);
            update as *const () as usize
        }
        _ => return real,
    };
    MODULE.store(module as usize, Relaxed);
    if BUTTON.load(Relaxed) != 0 && AXIS.load(Relaxed) != 0 && !SAID.swap(true, Relaxed) {
        tracing::info!("manual6: pad input hooked (SDL: the runner's pads come through it)");
    }
    ours
}

unsafe extern "C" fn update() {
    TICK.fetch_add(1, Relaxed);
    // SAFETY: SDL's own function, kept when the runner asked for it.
    let real: Update = unsafe { std::mem::transmute(UPDATE.load(Relaxed)) };
    unsafe { real() };
    #[cfg(feature = "shop-diag")]
    test_pad();
}

unsafe extern "C" fn button(pad: *mut c_void, which: c_int) -> bool {
    if let Some(bit) = BUTTONS.iter().find(|(b, _)| *b == which).map(|(_, bit)| *bit)
        && let Some(state) = state(pad as usize)
    {
        return state.bits & bit != 0;
    }
    // SAFETY: SDL's own function with the runner's arguments.
    let real: GetButton = unsafe { std::mem::transmute(BUTTON.load(Relaxed)) };
    unsafe { real(pad, which) != 0 }
}

unsafe extern "C" fn axis(pad: *mut c_void, which: c_int) -> i16 {
    if (0..AXES as c_int).contains(&which)
        && let Some(state) = state(pad as usize)
    {
        return state.axes[which as usize];
    }
    // SAFETY: SDL's own function with the runner's arguments.
    let real: GetAxis = unsafe { std::mem::transmute(AXIS.load(Relaxed)) };
    unsafe { real(pad, which) }
}

/// The pad's state for this pass: read and filtered once, then kept until the runner's next update (or for
/// 2 ms, with a runner that does not call the update).
fn state(handle: usize) -> Option<Pad> {
    let (get_button, get_axis) = (BUTTON.load(Relaxed), AXIS.load(Relaxed));
    if handle == 0 || get_button == 0 || get_axis == 0 {
        return None;
    }
    let mut kept = KEPT.lock().ok()?;
    let tick = TICK.load(Relaxed);
    let now = Instant::now();
    let by_update = UPDATE.load(Relaxed) != 0;
    let fresh = |p: &Pad| if by_update { p.tick == tick } else { now.duration_since(p.read).as_micros() < 2000 };
    // The pad's place: its own, else a free one, else the one read longest ago.
    let index = kept.iter().position(|p| p.is_some_and(|p| p.handle == handle)).or_else(|| kept.iter().position(Option::is_none)).unwrap_or_else(|| {
        kept.iter().enumerate().min_by_key(|(_, p)| p.map(|p| p.read)).map_or(0, |(i, _)| i)
    });
    let known = kept[index].filter(|p| p.handle == handle);
    if let Some(p) = known.filter(fresh) {
        return Some(p);
    }
    let sony = known.map_or_else(|| playstation(handle), |p| p.sony);
    // SAFETY: SDL's own functions, kept when the runner asked for them; the runner's pad.
    let (get_button, get_axis): (GetButton, GetAxis) = unsafe { (std::mem::transmute(get_button), std::mem::transmute(get_axis)) };
    let pad = handle as *mut c_void;
    let mut bits = BUTTONS.iter().filter(|(b, _)| unsafe { get_button(pad, *b) } != 0).fold(0, |a, (_, bit)| a | bit);
    let mut axes = [0i16; AXES];
    for (i, a) in axes.iter_mut().enumerate() {
        // SAFETY: as above.
        *a = unsafe { get_axis(pad, i as c_int) };
    }
    READ_AT.store(now.saturating_duration_since(*FIRST.get_or_init(|| now)).as_millis() as u64 + 1, Relaxed);
    let first = index == 0;
    // Test builds: buttons pressed from a file, on the first pad.
    #[cfg(feature = "shop-diag")]
    if first {
        // (The buttons first: reading them is what takes the file.)
        bits |= super::to_bits(super::manual_gearbox::shop_diag::press());
        let (lt, rt) = super::manual_gearbox::shop_diag::press_triggers();
        let stick = super::manual_gearbox::shop_diag::press_stick();
        axes[LEFT_TRIGGER] = axes[LEFT_TRIGGER].max((f32::from(lt) / 255.0 * FULL) as i16);
        axes[RIGHT_TRIGGER] = axes[RIGHT_TRIGGER].max((f32::from(rt) / 255.0 * FULL) as i16);
        if stick != 0 {
            axes[LEFT_X] = stick;
        }
    }
    if super::INSTALLED.load(Relaxed) {
        // The mod's own presses in the garage menu, on the first pad.
        if first {
            bits |= super::to_bits(super::manual_gearbox::shop::pad_tap());
        }
        let share = |a: i16| (f32::from(a) / FULL).clamp(0.0, 1.0);
        let (lt, rt) = (share(axes[LEFT_TRIGGER]), share(axes[RIGHT_TRIGGER]));
        let lx = (f32::from(axes[LEFT_X]) / FULL).clamp(-1.0, 1.0);
        // A PlayStation pad whose HID reports are being filtered: the same answer, not a second filtering.
        let answer = match Some(()).filter(|()| sony).and_then(|()| super::sony::last(now)) {
            Some((seen, out, lt_out, rt_out)) => Some(((bits & !(seen & !out)) | (out & !seen), lt_out.min(lt), rt_out.min(rt))),
            None => super::filter(SOURCE + index as i32, bits, lt, rt, lx),
        };
        if let Some((out, lt_out, rt_out)) = answer {
            bits = out;
            if rt_out < rt {
                axes[RIGHT_TRIGGER] = (rt_out * FULL).round() as i16;
            }
            if lt_out < lt {
                axes[LEFT_TRIGGER] = (lt_out * FULL).round() as i16;
            }
        }
    }
    let p = Pad { handle, tick, read: now, sony, bits, axes };
    kept[index] = Some(p);
    Some(p)
}

/// The filter's name for an SDL pad: this plus its place here (XInput's slots are 0 to 3, PlayStation pads
/// read as HID reports 100 and up).
pub(super) const SOURCE: i32 = 200;

/// Test builds, with `MANUAL6_TEST_PAD=1`: a pad that is not there is made in the runner's SDL once it runs
/// (SDL's virtual joystick), so the buttons pressed from a file reach the game on a PC with no pad.
#[cfg(feature = "shop-diag")]
fn test_pad() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if TICK.load(Relaxed) < 120 || DONE.swap(true, Relaxed) {
        return;
    }
    if !std::env::var("MANUAL6_TEST_PAD").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    // SAFETY: the original GetProcAddress and SDL's module, both kept above.
    let attach = unsafe {
        let original: GetProc = std::mem::transmute(GET_PROC.load(Relaxed));
        original(MODULE.load(Relaxed) as *mut c_void, c"SDL_AttachVirtualJoystick".as_ptr().cast())
    };
    if attach == 0 {
        tracing::warn!("manual6: test pad: this SDL has no virtual joystick");
        return;
    }
    // SDL_VirtualJoystickDesc: its size first (any size from the real one up is taken), then the type (1: a
    // gamepad) at 4, the counts of axes at 12 and of buttons at 14, the name at 40; the rest zero.
    #[repr(C, align(8))]
    struct Desc([u8; 256]);
    let desc: &'static mut Desc = Box::leak(Box::new(Desc([0; 256])));
    desc.0[0..4].copy_from_slice(&256u32.to_le_bytes());
    desc.0[4..6].copy_from_slice(&1u16.to_le_bytes());
    desc.0[12..14].copy_from_slice(&6u16.to_le_bytes());
    desc.0[14..16].copy_from_slice(&21u16.to_le_bytes());
    desc.0[40..48].copy_from_slice(&(c"manual6 test pad".as_ptr() as u64).to_le_bytes());
    // SAFETY: SDL's function with a description laid out as its header says.
    let id = unsafe {
        let attach: unsafe extern "C" fn(*const Desc) -> u32 = std::mem::transmute(attach);
        attach(desc)
    };
    tracing::info!(id, "manual6: test pad made in SDL");
}
