//! The game's own garage tuning menu (the worldshops script, 0x9866af61), opened where the car stands.
//!
//! Experimental. How it goes:
//! - A real garage visit teaches it: worldshops' start arguments (kept alive in a block of our own), the
//!   garage's zone (the "entered" zone event its menu state machine starts with) and its car spot (the
//!   first 0x3c11470 place). Until then the menu row is locked.
//! - Asked from the menu, the main script (0x5b5eeffe) requests worldshops and, once loaded, a copy of it is
//!   started with the kept arguments; that copy's next zone event reads as "entered the garage's zone".
//! - While the garage runs, its "left the zone" reads as "entered" (until its menu is left), the game's own
//!   give-up check (0x4c17ea0 at module offset 0x686951) answers 0, and every place near the garage's spot
//!   in its native calls is moved by (car - spot), so the scene happens where the car stands.
//!
//! Without a visit this game, the garage is made far away (see "Far away" below), for the garage known.
//!
//! Known: the overview camera still shows the real garage; the copy waits for the next zone event (driving a
//! little).
use super::{base, peek};
use super::hook::Regs;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

/// Where the game's code finds its TLS array: larp rewrites the game's `gs:[0x58]` reads into calls to a
/// stub returning `gs:[0x58] + N`, N being the slot the game's image got this run (it changes with what
/// else is loaded, so it is read from the stub: see [`tls_offset`]); block 0's `+0x1478` is the running
/// script object (0 when none).
const CONTEXT: u64 = 0x1478;
/// One of those rewritten reads (in the runner, past its hooked entry).
const TLS_SITE: u64 = 0x3DE_25C7;
/// The read as the game's file has it (`mov rax, gs:[0x58]`), and the stub's start.
const TLS_READ: [u8; 9] = [0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0, 0, 0];
/// [`LARP_TLS`] before it is read, and when it could not be.
const TLS_UNREAD: u64 = u64::MAX;
const TLS_UNKNOWN: u64 = u64::MAX - 1;
/// How many times the read is tried (larp may rewrite the code after we start).
const TLS_TRIES: u64 = 2000;
static LARP_TLS: AtomicU64 = AtomicU64::new(TLS_UNREAD);
static TLS_TRIED: AtomicU64 = AtomicU64::new(0);

/// The game's TLS array's offset from `gs:[0x58]` this run, once known.
pub(crate) fn tls_offset() -> Option<u64> {
    match LARP_TLS.load(Relaxed) {
        TLS_UNKNOWN => return None,
        TLS_UNREAD => {}
        v => return Some(v),
    }
    let b = base();
    if b == 0 { return None; }
    match read_tls_offset(b) {
        Some(v) => {
            if LARP_TLS.swap(v, Relaxed) == TLS_UNREAD {
                tracing::info!(offset = format_args!("{v:#x}"), "garage menu: the game's thread slot");
            }
            Some(v)
        }
        None => {
            if TLS_TRIED.fetch_add(1, Relaxed) == TLS_TRIES {
                LARP_TLS.store(TLS_UNKNOWN, Relaxed);
                let site: [u8; 9] = peek(b + TLS_SITE).unwrap_or_default();
                tracing::warn!(site = format_args!("{site:02x?}"), "garage menu: off: the game's thread slot is not where expected");
            }
            None
        }
    }
}

/// The offset in larp's stub: the site is `call stub`, the stub `mov rax, gs:[0x58]; lea rax, [rax + N]; ret`
/// (N in 4 bytes or 1); a site left as the file has it means no offset.
fn read_tls_offset(b: u64) -> Option<u64> {
    let site = b + TLS_SITE;
    let at: [u8; 9] = peek(site)?;
    if at == TLS_READ { return Some(0); }
    if at[0] != 0xE8 { return None; }
    let rel = i32::from_le_bytes([at[1], at[2], at[3], at[4]]);
    let stub = (site + 5).wrapping_add(rel as i64 as u64);
    let code: [u8; 17] = peek(stub)?;
    if code[..9] != TLS_READ { return None; }
    let n = match code[9..] {
        [0x48, 0x8d, 0x80, a, b, c, d, 0xc3] => u32::from_le_bytes([a, b, c, d]) as u64,
        [0x48, 0x8d, 0x40, a, 0xc3, ..] | [0x48, 0x83, 0xc0, a, 0xc3, ..] if a < 0x80 => a as u64,
        [0x48, 0x05, a, b, c, d, 0xc3, ..] => u32::from_le_bytes([a, b, c, d]) as u64,
        [0xc3, ..] => 0,
        _ => return None,
    };
    (n & 7 == 0 && n < 0x1_0000).then_some(n)
}

pub(crate) const WORLDSHOPS: u32 = 0x9866_AF61;
/// The main script: the request is made as it (it lives as long as the session).
pub(crate) const MAIN: u32 = 0x5B5E_EFFE;

/// The script runner's entry (push r15; push r14; push r13): `rcx` the running object.
const RUNNER: u64 = 0x3DE_2550;
const RUNNER_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// "request script", "script no longer needed" (native handlers) and the start-script function.
const REQUEST: u64 = 0x446_1230;
const REQUEST_HEAD: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x36, 0x48];
const RELEASE: u64 = 0x446_9BB0;
const RELEASE_HEAD: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x27, 0x48];
const START: u64 = 0x29D_E990;
const START_HEAD: [u8; 16] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x4c, 0x8b, 0x05, 0xbc, 0x92, 0x3f, 0x07, 0x48, 0x89, 0xd6, 0x89];
/// The interpreter's native-call step: just before `call r15` (lea rcx, [rsp+0xa8]) and just after it
/// (mov rax, [rsp+0x90]). The code's stack: +0x30 handler RVA, +0xa8 arguments, +0xb0 results,
/// +0xb8 argument count, +0xbc result count.
const NATIVE_PRE: u64 = 0x3DE_7503;
const NATIVE_PRE_HEAD: [u8; 8] = [0x48, 0x8d, 0x8c, 0x24, 0xa8, 0x00, 0x00, 0x00];
const NATIVE_POST: u64 = 0x3DE_752A;
const NATIVE_POST_HEAD: [u8; 8] = [0x48, 0x8b, 0x84, 0x24, 0x90, 0x00, 0x00, 0x00];
/// The byte field store (opcode 99): mov rax, [r13]; movzx edx, byte [rsp+0x30].
const STORE_BYTE: u64 = 0x3DE_72CB;
const STORE_BYTE_HEAD: [u8; 9] = [0x49, 0x8b, 0x45, 0x00, 0x0f, 0xb6, 0x54, 0x24, 0x30];
/// The interpreter's intrinsic call (opcode 138), just after it (neg rdi; shl rdi, 3; add [r13], rdi): `rax`
/// result count, the code's stack `+0x30` the intrinsic's number, `+0xc0` its results; `rsi` is the call's
/// place in the script's code, plus 2.
const INTRINSIC_POST: u64 = 0x3DE_6E73;
const INTRINSIC_POST_HEAD: [u8; 11] = [0x48, 0xf7, 0xdf, 0x48, 0xc1, 0xe7, 0x03, 0x49, 0x01, 0x7d, 0x00];
/// A script thread's init (push rsi; push rdi; push rbp; push rbx; sub rsp, 0x28): `rdx` hash, `r8` arguments.
const INIT: u64 = 0x1C1_8340;
const INIT_HEAD: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
/// The game's allocator, and its registration of a block of references the managed heap must keep.
const ALLOC: u64 = 0x4F9_7130;
const ALLOC_HEAD: [u8; 5] = [0xba, 0x10, 0x00, 0x00, 0x00];
const ROOT: u64 = 0x7_09B0;
const ROOT_HEAD: [u8; 4] = [0x48, 0x83, 0xec, 0x38];
/// The script store: hash buckets, bucket count, entries {hash, index, next}; the store (+0x38 slots,
/// +0x40 slot size, +0x60 in-use bitmap; a slot's first qword is the program, 0 when not in memory).
const STORE_BUCKETS: u64 = 0x9DD_7C58;
const STORE_BUCKET_COUNT: u64 = 0x9DD_7C60;
const STORE_ENTRIES: u64 = 0x9DD_7C48;
const STORE: u64 = 0x9DD_7BC8;

/// Natives: an entity's place (handle, 0 -> x, y | z), the event data read (group, type, buffer, size),
/// the garage's spot, the give-up check.
const PLACE_OF: u32 = 0x3C0_9D00;
const EVENT_DATA: u32 = 0x29C_C370;
const SPOT_CALL: u32 = 0x3C1_1470;
const GIVE_UP: u32 = 0x4C1_7EA0;
const GIVE_UP_AT: u64 = 0x68_6951;
/// The zone event's type (group 0; data {zone, second, flag in its low byte}).
const ZONE_EVENT: u64 = 0xE175_C7F3;
/// worldshops' state setter (module offset of the frame writing a state machine's state byte, +0x28).
const STATE_SETTER: u64 = 0x9_3072;

/// How long a request may wait for the program, and an armed copy for its zone event (ms).
const LOAD_WAIT_MS: u64 = 10_000;
const ARMED_WAIT_MS: u64 = 120_000;

/// 0 not tried, 1 hooked, 2 left alone (the game's code is not as expected).
static HOOKED: AtomicU8 = AtomicU8::new(0);

// What a real visit taught.
static KEPT_W0: AtomicU64 = AtomicU64::new(0);
static KEPT_W1: AtomicU64 = AtomicU64::new(0);
/// Our registered block holding worldshops' argument reference (0 until a real visit).
static KEPT: AtomicU64 = AtomicU64::new(0);
/// The main script's own request: its 3rd argument and the module it was made from.
static SEEN_ARG2: AtomicU64 = AtomicU64::new(0);
static SEEN_MODULE: AtomicU64 = AtomicU64::new(0);
/// The garage's zone (zone | second << 32), the last zone a real copy was told it entered, and the spot.
static ZONE: AtomicU64 = AtomicU64::new(0);
static LAST_ENTERED: AtomicU64 = AtomicU64::new(0);
/// The worldshops thread that last read it.
static LAST_ENTERED_TID: AtomicU64 = AtomicU64::new(0);
/// Our earlier copies (thread ids).
static RETIRED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static SPOT_AT: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static SPOT_LEARNT: AtomicU8 = AtomicU8::new(0);
/// 1 until a visit's zone is taken; 1 again when that visit ends (9 -> 0).
static ZONE_OPEN: AtomicU8 = AtomicU8::new(1);

// The run.
/// 0 idle, 1 asked (waiting for the main script's turn), 2 requested (waiting for the program).
static PHASE: AtomicU8 = AtomicU8::new(0);
static PHASE_AT: AtomicU64 = AtomicU64::new(0);
/// Set while our own calls run, so they are not taken for the game's.
static OURS: AtomicU8 = AtomicU8::new(0);
pub(crate) static OUR_TID: AtomicU64 = AtomicU64::new(0);
/// Our copy's next zone event becomes the garage's (since when, ms; 0 not armed).
static ARMED_AT: AtomicU64 = AtomicU64::new(0);
/// The copies are kept in the garage's zone (until the menu is left).
static HOLD: AtomicU8 = AtomicU8::new(0);
/// From the zone event given until the garage is over (9 -> 0): the scene follows the car.
static MOVING: AtomicU8 = AtomicU8::new(0);
pub(crate) static CAR_AT: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
/// When our copy was given its garage (ms), until it takes the car (its 1 -> 2); 0 otherwise.
static GIVEN_AT: AtomicU64 = AtomicU64::new(0);
/// Since when our copy, given its garage, is being sent away (ms; 0 when it is not), and whether its
/// "left the zone" event is still to be given.
static LEAVING_AT: AtomicU64 = AtomicU64::new(0);
static LEAVE_OWED: AtomicU8 = AtomicU8::new(0);
/// When the garage last would not take the car (ms; 0 once asked again).
static REFUSED_AT: AtomicU64 = AtomicU64::new(0);
/// When the garage last could not be got ready (ms; 0 once asked again), and whether this ask's way was
/// logged.
static FAILED_AT: AtomicU64 = AtomicU64::new(0);
static ROUTE_SAID: AtomicU8 = AtomicU8::new(0);
/// A garage takes the car it is given at once; one it has not taken after this long (ms), it never will
/// (an emergency vehicle, or the player on foot).
const CAR_WAIT_MS: u64 = 1_500;
/// How long a copy sent away is given to go back to waiting (ms).
const LEAVE_MS: u64 = 6_000;
/// How long the menu says the car was not taken (ms).
const REFUSED_SHOWN_MS: u64 = 15_000;
/// Entity places asked by any script: (handle words) -> (times asked, last place); the player's is the most asked.
static PLACES: Mutex<Option<HashMap<(u64, u64), (u64, [f32; 3])>>> = Mutex::new(None);

/// For the menu: 0 locked (the game not ready yet), 1 ready, 2 opening, 3 open, 4 closing, 5 ready after
/// the garage would not take the car, 6 ready after the garage could not be got ready.
pub(crate) fn status() -> u8 {
    if LEAVING_AT.load(Relaxed) != 0 {
        4
    } else if MOVING.load(Relaxed) != 0 {
        3
    } else if PHASE.load(Relaxed) != 0 || ARMED_AT.load(Relaxed) != 0 {
        2
    } else if HOOKED.load(Relaxed) == 1 && LARP_TLS.load(Relaxed) != TLS_UNKNOWN && ZONE.load(Relaxed) != 0
        && SPOT_AT[0].load(Relaxed) != 0
        && (KEPT.load(Relaxed) != 0 && SEEN_MODULE.load(Relaxed) != 0 || far_ready()) {
        let refused = REFUSED_AT.load(Relaxed);
        let failed = FAILED_AT.load(Relaxed);
        if refused != 0 && super::ms().saturating_sub(refused) < REFUSED_SHOWN_MS {
            5
        } else if failed != 0 && super::ms().saturating_sub(failed) < REFUSED_SHOWN_MS {
            6
        } else {
            1
        }
    } else {
        0
    }
}

/// The shop machine on its way to the menu, the one at the menu (0: none), the script thread it belongs
/// to and when that thread last ran (ms).
static MENU_COMING: AtomicU64 = AtomicU64::new(0);
static MENU_MACHINE: AtomicU64 = AtomicU64::new(0);
static MENU_TID: AtomicU64 = AtomicU64::new(0);
static MENU_ALIVE: AtomicU64 = AtomicU64::new(0);
/// How long a garage's menu counts as up after its script last ran (ms): a script that ended without
/// leaving its menu must not hold the buttons for good.
const MENU_ALIVE_MS: u64 = 1_000;

/// Whether a garage's tuning menu is up (a visit to a garage, or the menu opened from the mod's): the pad's
/// buttons are the menu's then, not the gearbox's.
pub(crate) fn menu_up() -> bool {
    MOVING.load(Relaxed) != 0
        || MENU_MACHINE.load(Relaxed) != 0 && super::ms().saturating_sub(MENU_ALIVE.load(Relaxed)) < MENU_ALIVE_MS
}

/// From the menu: opens the garage menu where the car is (when ready).
pub(crate) fn open() {
    if !matches!(status(), 1 | 5 | 6) { return; }
    REFUSED_AT.store(0, Relaxed);
    FAILED_AT.store(0, Relaxed);
    ROUTE_SAID.store(0, Relaxed);
    PHASE_AT.store(super::ms(), Relaxed);
    PHASE.store(1, Relaxed);
    tracing::info!("garage menu: asked");
}

/// From the menu: stops waiting, and lets the scene go back.
pub(crate) fn cancel() {
    PHASE.store(0, Relaxed);
    ARMED_AT.store(0, Relaxed);
    FAR_STEP.store(0, Relaxed);
    // A copy that has its garage is sent away first: left as it is, it would go on with the visit later
    // (once the player sits in a car it takes), with nothing of ours in place any more.
    if MOVING.load(Relaxed) != 0 {
        if LEAVING_AT.load(Relaxed) == 0 {
            leave(super::ms());
            tracing::info!("garage menu: cancelled: the garage is told the car left");
        }
        return;
    }
    HOLD.store(0, Relaxed);
    MAKING_SINCE.store(0, Relaxed);
    SCENE_CAMERA.store(0, Relaxed);
    VOLUMES_DROP.store(1, Relaxed);
    tracing::info!("garage menu: cancelled");
}

/// Our copy, given its garage, is to be told it left the zone; the run stays as it is (the scene's moves
/// skipped, the car stage closed) until the copy is back to waiting, or [`LEAVE_MS`] at most.
fn leave(now: u64) {
    GIVEN_AT.store(0, Relaxed);
    MAKING_SINCE.store(0, Relaxed);
    HOLD.store(0, Relaxed);
    LEAVE_OWED.store(1, Relaxed);
    LEAVING_AT.store(now.max(1), Relaxed);
}

/// The copy sent away is back to waiting (or was given long enough): the run is over.
fn leave_done() {
    if LEAVING_AT.swap(0, Relaxed) == 0 { return; }
    LEAVE_OWED.store(0, Relaxed);
    SCENE_CAMERA.store(0, Relaxed);
    if MOVING.swap(0, Relaxed) != 0 { VOLUMES_DROP.store(1, Relaxed); }
    tracing::info!("garage menu: closed");
}

fn spot() -> [f32; 3] {
    core::array::from_fn(|i| f32::from_bits(SPOT_AT[i].load(Relaxed) as u32))
}

fn zone() -> (u32, u32) {
    let z = ZONE.load(Relaxed);
    (z as u32, (z >> 32) as u32)
}

fn checked(rva: u64, head: &[u8]) -> Option<u64> {
    let b = base();
    (b != 0 && head.iter().enumerate().all(|(i, h)| peek::<u8>(b + rva + i as u64) == Some(*h))).then_some(b + rva)
}


/// Hooks the game's code once (called often from the menu's thread: cheap after).
pub(crate) fn install() {
    let b = base() as usize;
    if b == 0 || HOOKED.load(Relaxed) != 0 { return; }
    // All or nothing: every place checked before any is hooked.
    let all = checked(RUNNER, &RUNNER_HEAD).is_some() && checked(REQUEST, &REQUEST_HEAD).is_some()
        && checked(RELEASE, &RELEASE_HEAD).is_some() && checked(START, &START_HEAD).is_some()
        && checked(NATIVE_PRE, &NATIVE_PRE_HEAD).is_some() && checked(NATIVE_POST, &NATIVE_POST_HEAD).is_some()
        && checked(STORE_BYTE, &STORE_BYTE_HEAD).is_some() && checked(INIT, &INIT_HEAD).is_some()
        && checked(ALLOC, &ALLOC_HEAD).is_some() && checked(ROOT, &ROOT_HEAD).is_some()
        && checked(INTRINSIC_POST, &INTRINSIC_POST_HEAD).is_some();
    if !all {
        HOOKED.store(2, Relaxed);
        tracing::warn!("garage menu: the game's code is not as expected: off");
        return;
    }
    type WithRsi = unsafe extern "C" fn(*mut Regs, u64);
    // SAFETY: the game's mapped code, each place's first bytes checked by the hook; nothing jumps into them
    // (function entries, and steps inside the interpreter's handlers whose rsp is 16-aligned there).
    let r = unsafe {
        use super::hook::{hook_entry, hook_inside, Before};
        let with_rsi = |f: WithRsi| std::mem::transmute::<WithRsi, Before>(f);
        hook_entry(b + RUNNER as usize, &RUNNER_HEAD, with_rsi(on_run))
            .and_then(|_| hook_entry(b + REQUEST as usize, &REQUEST_HEAD[..6], on_request))
            .and_then(|_| hook_entry(b + INIT as usize, &INIT_HEAD, on_init))
            .and_then(|_| hook_inside(b + NATIVE_PRE as usize, &NATIVE_PRE_HEAD, on_native_pre))
            .and_then(|_| hook_inside(b + NATIVE_POST as usize, &NATIVE_POST_HEAD, on_native))
            .and_then(|_| hook_inside(b + STORE_BYTE as usize, &STORE_BYTE_HEAD, with_rsi(on_store_byte)))
            .and_then(|_| hook_inside(b + INTRINSIC_POST as usize, &INTRINSIC_POST_HEAD, with_rsi(on_intrinsic)))
    };
    match r {
        Ok(()) => {
            use_known();
            HOOKED.store(1, Relaxed);
            tracing::info!("garage menu: ready");
        }
        Err(e) => {
            HOOKED.store(2, Relaxed);
            tracing::warn!(error = %e, "garage menu: off");
        }
    }
}

/// This thread's running script: hash, thread id, running object (zeros when none).
pub(crate) fn running() -> (u32, u32, u64) {
    let t: u64;
    // SAFETY: reads this thread's TEB field.
    unsafe { core::arch::asm!("mov {}, gs:[0x58]", out(reg) t, options(nostack, readonly, preserves_flags)) };
    if t == 0 { return (0, 0, 0); }
    let Some(slot) = tls_offset() else { return (0, 0, 0) };
    // SAFETY: the game's TLS array (larp's view of it), its block 0 and the running object the game keeps
    // there while a script runs; each step checked for 0.
    unsafe {
        let block = *((t + slot) as *const u64);
        if block == 0 { return (0, 0, 0); }
        let obj = *((block + CONTEXT) as *const u64);
        if obj == 0 { return (0, 0, 0); }
        let thread = *((obj + 8) as *const u64);
        if thread == 0 { return (0, 0, 0); }
        let program = *((thread + 0x270) as *const u64);
        if program == 0 { return (0, 0, 0); }
        (*((program + 0x10) as *const u32), *((thread + 0x348) as *const u32), obj)
    }
}

/// The module of the function a running object is in (the first frame from `+0x48` back whose `+0x18` is set).
fn module_of(obj: u64) -> u64 {
    let Some(mut frame) = peek::<u64>(obj + 0x48).filter(|f| *f != 0) else { return 0 };
    for _ in 0..256 {
        match peek::<u64>(frame + 0x18) {
            Some(0) => frame -= 0x38,
            Some(_) => return peek::<u64>(frame + 8).unwrap_or(0),
            None => return 0,
        }
    }
    0
}

/// The native call at the interpreter's step: handler RVA, arguments, results, their counts.
fn native_slots(regs: *mut Regs) -> (u32, u64, u64, u32, u32) {
    // SAFETY: the code's stack (the trampoline gives its first word as `ret`) and the step's own slots.
    unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        (*((sp + 0x30) as *const u32), *((sp + 0xa8) as *const u64), *((sp + 0xb0) as *const u64),
         *((sp + 0xb8) as *const u32), *((sp + 0xbc) as *const u32))
    }
}

/// The zone event's data buffer, when this call reads one (group 0 / type in the first argument).
fn zone_event(handler: u32, args: u64, argc: u32) -> Option<*mut [u32; 3]> {
    if handler != EVENT_DATA || args == 0 || argc < 4 { return None; }
    let (a0, a2, a3) = (peek::<u64>(args)?, peek::<u64>(args + 16)?, peek::<u64>(args + 24)?);
    (a0 >> 32 == ZONE_EVENT && a2 > 0x10000 && a3 >= 12).then_some(a2 as *mut [u32; 3])
}

/// Before a native call: while the garage runs for us, places near its spot move to where the car stands.
unsafe extern "C" fn on_native_pre(regs: *mut Regs) {
    {
        let (handler, args, _, argc, _) = native_slots(regs);
        super::susp::native_pre(handler, args, argc);
        super::stickers::native_pre(handler, args, argc);
    }
    inject_pre(regs);
    if MOVING.load(Relaxed) == 0 { return; }
    {
        let (handler, args, _, argc, _) = native_slots(regs);
        making_pre(handler, args, argc);
        view_pre(handler, args, argc);
        fixed_camera_pre(handler, args, argc);
        scene_pre(handler, args, argc);
    }
    if CAR_AT[0].load(Relaxed) == 0 { return; }
    if running().0 != WORLDSHOPS { return; }
    let (_, args, _, argc, _) = native_slots(regs);
    if args == 0 || argc == 0 || argc > 16 { return; }
    let n = argc as usize * 2;
    // SAFETY: the call's argument slots (argc words) on the script's stack, as 32-bit lanes.
    let lanes = unsafe { std::slice::from_raw_parts_mut(args as *mut u32, n) };
    shift_lanes(lanes);
    // The menu camera's natives take their places in blocks passed by address: those too.
    let handler = native_slots(regs).0;
    if RIG_NATIVES.contains(&handler) {
        for i in 0..argc as u64 { shift_block(peek::<u64>(args + 8 * i).unwrap_or(0)); }
    }
}

/// The game's own word on the player sitting in a vehicle: its scripts ask it several times a second.
const PLAYER_PED: u32 = 0x450_4480;
const IN_ANY_VEHICLE: u32 = 0x4BF_5E90;
static PED: AtomicU64 = AtomicU64::new(0);
/// The last answer (1 no, 2 yes) and when.
static SEAT: AtomicU64 = AtomicU64::new(0);
static SEAT_AT: AtomicU64 = AtomicU64::new(0);

fn seat_post(handler: u32, args: u64, ret: u64) {
    if ret == 0 { return; }
    if handler == PLAYER_PED {
        if let Some(p) = peek::<u64>(ret).filter(|p| *p != 0) { PED.store(p, Relaxed); }
    } else if handler == IN_ANY_VEHICLE && args != 0 {
        let ped = PED.load(Relaxed);
        if ped != 0 && peek::<u64>(args) == Some(ped) {
            if let Some(v) = peek::<u64>(ret) {
                SEAT.store(if v as u32 != 0 { 2 } else { 1 }, Relaxed);
                SEAT_AT.store(super::ms(), Relaxed);
            }
        }
    }
}

/// Whether the player sits in a vehicle, by the game's scripts; `None` when they have not said lately.
pub fn seated() -> Option<bool> {
    if super::ms().saturating_sub(SEAT_AT.load(Relaxed)) > 2000 { return None; }
    match SEAT.load(Relaxed) { 2 => Some(true), 1 => Some(false), _ => None }
}

/// After a native call.
unsafe extern "C" fn on_native(regs: *mut Regs) {
    let (handler, args, ret, argc, retc) = native_slots(regs);
    #[cfg(feature = "shop-diag")]
    super::shop_diag::native(handler, args, ret, argc, retc);
    super::susp::native_post(handler, args, ret, argc, retc);
    super::free::native_post(handler, args, ret, argc, retc);
    super::stickers::native_post(handler, args, ret, argc, retc);
    super::livery::native_post(handler, ret, retc);
    // The script whose menu is up is running (it asks each frame whether it is to end).
    if handler == EXIT_ASKED && MENU_MACHINE.load(Relaxed) != 0 && u64::from(running().1) == MENU_TID.load(Relaxed) {
        MENU_ALIVE.store(super::ms(), Relaxed);
    }
    seat_post(handler, args, ret);
    far_native(handler, args, ret, argc, retc);
    inject_post(handler, args, ret, argc, retc);
    anchor_post(handler, args, argc, ret, retc);
    view_post(handler, args, argc, ret, retc);
    scene_post(handler, ret, retc);
    car_stage_post(handler, ret, retc);
    end_post(handler, ret, retc);
    wake_post();
    rig_post(handler, args, argc);
    // Any script asking an entity's place: kept per handle (the player's is the most asked).
    if handler == PLACE_OF && args != 0 && ret != 0 {
        if let (Some(k0), Some(k1), Some(a), Some(b)) = (peek::<u64>(args), peek::<u64>(args + 8), peek::<u64>(ret), peek::<u64>(ret + 8)) {
            let at = [f32::from_bits(a as u32), f32::from_bits((a >> 32) as u32), f32::from_bits(b as u32)];
            if let Ok(mut m) = PLACES.lock() {
                let m = m.get_or_insert_with(HashMap::new);
                if m.len() < 4096 || m.contains_key(&(k0, k1)) {
                    let e = m.entry((k0, k1)).or_insert((0, at));
                    e.0 += 1;
                    e.1 = at;
                }
            }
        }
        return;
    }
    if handler != EVENT_DATA && handler != SPOT_CALL && handler != GIVE_UP { return; }
    let (hash, tid, obj) = running();
    if hash != WORLDSHOPS || tid == 0 { return; }
    let ours = tid as u64 == OUR_TID.load(Relaxed);
    let event = zone_event(handler, args, argc);
    // Our copies once their garage is over (and older ones): they would play a real visit too; their zone
    // events read as nothing.
    // Our copy being sent away: its next zone event is "left the garage's zone".
    if ours && LEAVE_OWED.load(Relaxed) != 0 {
        if let Some(data) = event {
            if LEAVE_OWED.swap(0, Relaxed) != 0 {
                // SAFETY: the call's data buffer (12 bytes) and result slot.
                unsafe {
                    *data = [zone().0, zone().1, 0];
                    if ret != 0 && retc > 0 { *(ret as *mut u64) = 0; }
                }
                tracing::info!(tid, "garage menu: the garage is told the car left");
            }
            return;
        }
    }
    if let Some(data) = event {
        let idle = ARMED_AT.load(Relaxed) == 0 && HOLD.load(Relaxed) == 0
            && (MOVING.load(Relaxed) == 0 || LEAVING_AT.load(Relaxed) != 0);
        if ours && idle || !ours && RETIRED.lock().map(|r| r.contains(&tid)).unwrap_or(false) {
            // SAFETY: the call's data buffer (12 bytes), just filled.
            unsafe { *data = [0, 0, 0]; }
            return;
        }
    }
    // A real visit (not ours, nothing held): the zone it entered, and the garage's spot.
    if !ours && MOVING.load(Relaxed) == 0 && HOLD.load(Relaxed) == 0 {
        if let Some(data) = event {
            // SAFETY: the call's data buffer, just filled.
            let d = unsafe { *data };
            if d[2] & 0xff == 1 { LAST_ENTERED.store(d[0] as u64 | (d[1] as u64) << 32, Relaxed); LAST_ENTERED_TID.store(u64::from(tid), Relaxed); }
        }
    }
    // Our copy's first zone event, when armed: "entered the garage's zone".
    if ours && ARMED_AT.load(Relaxed) != 0 {
        if let Some(data) = event {
            if ARMED_AT.swap(0, Relaxed) != 0 {
                // SAFETY: the call's data buffer (12 bytes) and result slot.
                unsafe {
                    *data = [zone().0, zone().1, 1];
                    if ret != 0 && retc > 0 { *(ret as *mut u64) = 0; }
                }
                HOLD.store(1, Relaxed);
                capture_car();
                MOVING.store(1, Relaxed);
                GIVEN_AT.store(super::ms().max(1), Relaxed);
                making_begins();
                tracing::info!(tid, asked = INJECTED.swap(0, Relaxed), "garage menu: garage given");
                #[cfg(feature = "shop-diag")]
                super::shop_diag::given(spot());
            }
        }
    }
    // While held, the garage's "left the zone" reads as "entered" (the flag is the low byte).
    if HOLD.load(Relaxed) != 0 {
        if let Some(data) = event {
            // SAFETY: as above.
            unsafe {
                if (*data)[0] == zone().0 && (*data)[2] & 0xff == 0 { (*data)[2] = 1; }
            }
        }
        // The game's own copy gives up at its car stage when this answers 1: while held, 0.
        if handler == GIVE_UP && ret != 0 && retc > 0 {
            // SAFETY: the running object's frame stack top (code address, module).
            let at = unsafe {
                let frame = *((obj + 0x48) as *const u64);
                if frame == 0 { 0 } else { (*(frame as *const u64)).wrapping_sub(*((frame + 8) as *const u64)) }
            };
            // SAFETY: the call's result slot, just written.
            if at == GIVE_UP_AT { unsafe { *(ret as *mut u64) = 0 }; }
        }
    }
}

/// The car's place now: the most asked place (the player's), as the scripts last got it.
fn capture_car() {
    let top = PLACES.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.values().max_by_key(|v| v.0).copied()));
    if let Some((_, at)) = top {
        if at.iter().all(|v| v.is_finite()) && at[0].abs() > 10.0 {
            for i in 0..3 { CAR_AT[i].store(at[i].to_bits() as u64, Relaxed); }
            return;
        }
    }
    for c in &CAR_AT { c.store(0, Relaxed); }
}

/// At a byte field store: worldshops' state machines (state byte +0x28, written by its setter).
unsafe extern "C" fn on_store_byte(regs: *mut Regs, _rsi: u64) {
    let (hash, tid, obj) = running();
    if hash != WORLDSHOPS { return; }
    // SAFETY: the code's stack (the field operand), the script's value stack and frames, as the handler is
    // about to use them; the object is the one it writes.
    unsafe {
        if *((std::ptr::addr_of!((*regs).ret) as u64 + 0x30) as *const u8) != 0x20 { return; }
        let frame = *((obj + 0x48) as *const u64);
        if frame == 0 || (*(frame as *const u64)).wrapping_sub(*((frame + 8) as *const u64)) != STATE_SETTER { return; }
        let top = *((obj + 0x90) as *const u64);
        let (value, target) = (*((top - 8) as *const u8), *((top - 16) as *const u64));
        if target == 0 { return; }
        let old = *((target + 0x28) as *const u8);
        let ours = tid != 0 && tid as u64 == OUR_TID.load(Relaxed);
        #[cfg(feature = "shop-diag")]
        super::shop_diag::state(ours, tid, target, old, value);
        // A real visit starting (0 -> 1).
        if !ours && old == 0 && value == 1 && MOVING.load(Relaxed) == 0 && HOLD.load(Relaxed) == 0 {
        }
        // Our copy took the car it was given (1 -> 2).
        if ours && old == 1 && value == 2 { GIVEN_AT.store(0, Relaxed); }
        // Our copy sent away, back to waiting.
        if ours && value == 0 && (old == 1 || old == 9) && LEAVING_AT.load(Relaxed) != 0 { leave_done(); }
        // The menu left (5 -> 7): the drive out waits for the real "left the zone".
        if old == 5 && value == 7 { HOLD.store(0, Relaxed); }
        // A garage's menu up, the game's own visit or ours: the shop's machine, which came by the drive in
        // (2 -> 3), reaches the menu (4 -> 5) and stays there until the menu is left.
        if old == 2 && value == 3 { MENU_COMING.store(target, Relaxed); }
        if old == 4 && value == 5 && MENU_COMING.load(Relaxed) == target {
            MENU_TID.store(u64::from(tid), Relaxed);
            MENU_ALIVE.store(super::ms(), Relaxed);
            MENU_MACHINE.store(target, Relaxed);
            tracing::info!(tid, "garage menu: a garage's menu is up (the pad's buttons are the menu's)");
        } else if MENU_MACHINE.load(Relaxed) == target && value != 5 {
            MENU_MACHINE.store(0, Relaxed);
            tracing::info!(tid, "garage menu: the garage's menu is left");
        }
        // The visit over (9 -> 0).
        if old == 9 && value == 0 {
            ZONE_OPEN.store(1, Relaxed);
            MAKING_SINCE.store(0, Relaxed);
            GIVEN_AT.store(0, Relaxed);
            LEAVE_OWED.store(0, Relaxed);
            LEAVING_AT.store(0, Relaxed);
            if MOVING.swap(0, Relaxed) != 0 { VOLUMES_DROP.store(1, Relaxed); SCENE_CAMERA.store(0, Relaxed); tracing::info!("garage menu: over"); }
        }
    }
}

/// Before a script thread's init: keeps the arguments of the game's own worldshops starts.
unsafe extern "C" fn on_init(regs: *mut Regs) {
    // SAFETY: the trampoline's saved registers.
    let (hash, args) = unsafe { ((*regs).rdx as u32, (*regs).r8) };
    if hash != WORLDSHOPS || args == 0 || OURS.load(Relaxed) != 0 { return; }
    let (w0, w1, data, size) = (
        peek::<u64>(args).unwrap_or(0), peek::<u64>(args + 8).unwrap_or(0),
        peek::<u64>(args + 0x10).unwrap_or(0), peek::<u64>(args + 0x18).unwrap_or(0),
    );
    if data == 0 || size != 1 { return; }
    let reference = peek::<u64>(data).unwrap_or(0);
    #[cfg(feature = "shop-diag")]
    super::shop_diag::init(w0, w1, data, reference);
    if reference == 0 { return; }
    let kept = rooted(reference);
    if kept != 0 {
        KEPT_W0.store(w0, Relaxed);
        KEPT_W1.store(w1, Relaxed);
        KEPT.store(kept, Relaxed);
        // The start our far place brought: the known garage's own (a visit elsewhere replaces only KEPT).
        if FAR_STEP.load(Relaxed) == 1 {
            let far = rooted(reference);
            if far != 0 {
                FAR_W0.store(w0, Relaxed);
                FAR_W1.store(w1, Relaxed);
                FAR_KEPT.store(far, Relaxed);
            }
        }
    }
}

/// A block of the game's own, registered with the managed heap, holding `reference`; 0 when not made.
fn rooted(reference: u64) -> u64 {
    let b = base();
    if checked(ALLOC, &ALLOC_HEAD).is_none() || checked(ROOT, &ROOT_HEAD).is_none() { return 0; }
    // SAFETY: the game's allocator and root registration, their first bytes checked; called on a script
    // thread; the block is written before it is registered.
    unsafe {
        let alloc: extern "C" fn(u64) -> *mut u64 = std::mem::transmute((b + ALLOC) as usize);
        let root: extern "C" fn(*mut u64, u64) = std::mem::transmute((b + ROOT) as usize);
        let block = alloc(8);
        if block.is_null() { return 0; }
        block.write(reference);
        root(block, 8);
        block as u64
    }
}

/// Before the request command: the main script's own requests give the arguments ours copies.
unsafe extern "C" fn on_request(regs: *mut Regs) {
    if OURS.load(Relaxed) != 0 { return; }
    // SAFETY: the trampoline's saved registers; the command's context, as the game passes it.
    let native = unsafe { (*regs).rcx };
    let Some(args) = peek::<u64>(native).filter(|a| *a != 0) else { return };
    let (hash, _, obj) = running();
    if hash != MAIN { return; }
    #[cfg(feature = "shop-diag")]
    super::shop_diag::request(args);
    let module = module_of(obj);
    if module == 0 { return; }
    SEEN_ARG2.store(peek::<u64>(args + 16).unwrap_or(0), Relaxed);
    SEEN_MODULE.store(module, Relaxed);
}

/// A native context as the handlers read it.
#[repr(C)]
struct Native {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    _rest: [u8; 0x2c],
}

/// Calls a native handler as the running script.
fn call(at: u64, args: &mut [u64]) -> u64 {
    let mut ret = 0u64;
    let mut ctx = Native { args: args.as_mut_ptr(), ret: &mut ret, argc: args.len() as i32, _rest: [0; 0x2c] };
    // SAFETY: the game's handler, its bytes checked at install; a context laid out as the game's.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute(at as usize);
        f(&mut ctx);
    }
    ret
}

/// Whether worldshops' program is in memory (None when the store can't be read).
fn loaded(hash: u32) -> Option<bool> {
    let b = base();
    let buckets: u64 = peek(b + STORE_BUCKETS)?;
    let count: u32 = peek(b + STORE_BUCKET_COUNT)?;
    let entries: u64 = peek(b + STORE_ENTRIES)?;
    if buckets == 0 || entries == 0 || count == 0 { return None; }
    let mut i: u32 = peek(buckets + 4 * (hash % count) as u64)?;
    for _ in 0..4096 {
        if i == u32::MAX { return Some(false); }
        let e = entries + 12 * i as u64;
        let (h, idx, next): (u32, u32, u32) = (peek(e)?, peek(e + 4)?, peek(e + 8)?);
        if h == hash {
            let idx = (idx & 0x3f_ffff) as u64;
            if idx == 0x3f_ffff { return Some(false); }
            let slots: u64 = peek(b + STORE + 0x38)?;
            let size: u32 = peek(b + STORE + 0x40)?;
            let bitmap: u64 = peek(b + STORE + 0x60)?;
            let bits: u8 = peek(bitmap + (idx >> 3))?;
            if bits >> (idx & 7) & 1 == 0 { return Some(false); }
            return Some(peek::<u64>(slots + idx * size as u64)? != 0);
        }
        i = next;
    }
    None
}

/// The runner's entry: on the main script's turn (its context in place), the run's steps.
unsafe extern "C" fn on_run(regs: *mut Regs, _rsi: u64) {
    let now = super::ms();
    #[cfg(feature = "shop-diag")]
    {
        // SAFETY: the trampoline's saved registers.
        let obj = unsafe { (*regs).rcx };
        let (hash, _, ctx) = running();
        if hash == MAIN && ctx == obj { super::shop_diag::main_turn(); }
    }
    let armed = ARMED_AT.load(Relaxed);
    if armed != 0 && now.saturating_sub(armed) > ARMED_WAIT_MS {
        ARMED_AT.store(0, Relaxed);
        VOLUMES_DROP.store(1, Relaxed);
        tracing::info!("garage menu: no zone event came: stopped waiting");
    }
    let given = GIVEN_AT.load(Relaxed);
    if given != 0 && now.saturating_sub(given) > CAR_WAIT_MS && GIVEN_AT.swap(0, Relaxed) != 0 && LEAVING_AT.load(Relaxed) == 0 {
        REFUSED_AT.store(now.max(1), Relaxed);
        leave(now);
        tracing::info!("garage menu: the garage does not take this car: stopped");
    }
    let leaving = LEAVING_AT.load(Relaxed);
    if leaving != 0 && now.saturating_sub(leaving) > LEAVE_MS { leave_done(); }
    let phase = PHASE.load(Relaxed);
    if phase == 0 && VOLUMES_DROP.load(Relaxed) == 0 { return; }
    // SAFETY: the trampoline's saved registers.
    let obj = unsafe { (*regs).rcx };
    let (hash, _, ctx) = running();
    if hash != MAIN || ctx != obj { return; }
    if VOLUMES_DROP.swap(0, Relaxed) != 0 { drop_volumes(); }
    if phase == 0 { return; }
    let b = base();
    if phase == 1 {
        if now.saturating_sub(PHASE_AT.load(Relaxed)) > 30_000 {
            PHASE.store(0, Relaxed);
            FAR_STEP.store(0, Relaxed);
            FAILED_AT.store(now.max(1), Relaxed);
            tracing::warn!("garage menu: the main script never came to its place: gave up");
            return;
        }
        // No visit this game: the garage's place is made far away, and the game's own worldshops start
        // (the main script's request for it) teaches what a visit would.
        // Near the garage with no worldshops start seen this game (the game starts it closer still): as
        // from far away, with the game's own place.
        let near = near_garage();
        let far = far_ready() && (!near || KEPT.load(Relaxed) == 0);
        USE_FAR.store(u8::from(far), Relaxed);
        let kept = if far { FAR_KEPT.load(Relaxed) } else { KEPT.load(Relaxed) };
        if ROUTE_SAID.swap(1, Relaxed) == 0 {
            tracing::info!(near, far, known = kept != 0, module = SEEN_MODULE.load(Relaxed) != 0, "garage menu: the way taken");
        }
        if kept == 0 || SEEN_MODULE.load(Relaxed) == 0 {
            if far && FAR_STEP.swap(1, Relaxed) == 0 && !make_place() {
                PHASE.store(0, Relaxed);
                FAR_STEP.store(0, Relaxed);
                FAILED_AT.store(now.max(1), Relaxed);
            }
            return;
        }
        FAR_STEP.store(0, Relaxed);
        if far_ready() && !make_volumes() {
            tracing::warn!("garage menu: far: the garage's volumes could not be made");
        }
        // The request's 3rd argument is a type within the module it was made from.
        if module_of(obj) != SEEN_MODULE.load(Relaxed) { return; }
        OURS.store(1, Relaxed);
        call(b + REQUEST, &mut [WORLDSHOPS as u64, 0, SEEN_ARG2.load(Relaxed)]);
        OURS.store(0, Relaxed);
        PHASE_AT.store(now, Relaxed);
        PHASE.store(2, Relaxed);
        return;
    }
    match loaded(WORLDSHOPS) {
        Some(false) if now.saturating_sub(PHASE_AT.load(Relaxed)) <= LOAD_WAIT_MS => return,
        Some(true) => {
            let far = USE_FAR.load(Relaxed) != 0;
            let reference = peek::<u64>(if far { FAR_KEPT.load(Relaxed) } else { KEPT.load(Relaxed) }).unwrap_or(0);
            let block = if reference != 0 { rooted(reference) } else { 0 };
            if block != 0 {
                let (w0, w1) = if far { (FAR_W0.load(Relaxed), FAR_W1.load(Relaxed)) } else { (KEPT_W0.load(Relaxed), KEPT_W1.load(Relaxed)) };
                let mut args = [w0, w1, block, 1];
                OURS.store(1, Relaxed);
                // SAFETY: the game's start-script function, its bytes checked; arguments as the game's own.
                let tid = unsafe {
                    let f: extern "C" fn(u32, *mut [u64; 4]) -> u32 = std::mem::transmute((b + START) as usize);
                    f(WORLDSHOPS, &mut args)
                };
                OURS.store(0, Relaxed);
                let old = OUR_TID.load(Relaxed) as u32;
                if old != 0 { if let Ok(mut r) = RETIRED.lock() { if r.len() < 64 { r.push(old); } } }
                OUR_TID.store(tid as u64, Relaxed);
                IDLE_SINCE.store(0, Relaxed);
                if tid != 0 { ARMED_AT.store(now.max(1), Relaxed); }
                tracing::info!(tid, "garage menu: started, waiting for a zone event");
                #[cfg(feature = "shop-diag")]
                super::shop_diag::started();
            }
        }
        _ => { VOLUMES_DROP.store(1, Relaxed); tracing::warn!("garage menu: worldshops did not load") }
    }
    PHASE.store(0, Relaxed);
    call(b + RELEASE, &mut [WORLDSHOPS as u64]);
}

/// The car's place now, as the scripts last got it (the most asked place); test logging only.
#[cfg(feature = "shop-diag")]
pub(crate) fn car_now() -> Option<[f32; 3]> {
    PLACES.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.values().max_by_key(|v| v.0).map(|v| v.1)))
}

#[cfg(feature = "shop-diag")]
pub(crate) fn spot_now() -> [f32; 3] {
    spot()
}

// ---- Far away: the garage made without a visit ----
//
// The game makes a garage's location and its zone volumes only near it. From far away:
// - the location is made from its guid (0x4a965a0, as the scripts make far places), the scripts are told
//   it was made (the location manager's "made" event), and the main script's event handler is kept from
//   tearing it down (its type-2 "far" event for it reads as "not valid"); the main script then requests
//   worldshops and the game starts it, which teaches the start arguments as a visit would;
// - the garage's two volumes (worldshops asks one by number for its name, the zone by name for its number)
//   are made where the car stands, as a script makes volumes (0x3c18bb0), with the numbers the streamed ones
//   have; they are removed when the garage is over or cancelled.

/// The second garage (the one known): its location guid and its volumes (number, name).
const KNOWN_ZONE: u64 = 0x138C_62F9_8706_7994;
const KNOWN_GUID: [u64; 2] = [0x4901_11EB_86E7_4883, 0x26A7_952F_ABD1_A19E];
const KNOWN_VOLUMES: [(u32, u32); 2] = [(0x4AF2_946E, 0x81BD_5C83), (0xABEF_C500, 0x8706_7994)];
const KNOWN_SPOT: [f32; 3] = [-1604.8757, 388.27832, 2.347638];

/// The garage opened is always this one (Vice Auto Customs): its zone, spot, place and volumes. Other
/// garages are not learnt: a visit to one gave a zone whose place was never known, and the menu then
/// opened nowhere.
fn use_known() {
    ZONE.store(KNOWN_ZONE, Relaxed);
    for i in 0..3 { SPOT_AT[i].store(u64::from(KNOWN_SPOT[i].to_bits()), Relaxed); }
    SPOT_LEARNT.store(1, Relaxed);
    GUID[0].store(KNOWN_GUID[0], Relaxed);
    GUID[1].store(KNOWN_GUID[1], Relaxed);
    for (i, (n, name)) in KNOWN_VOLUMES.iter().enumerate() {
        VOLUMES[i].store(u64::from(*n) | u64::from(*name) << 32, Relaxed);
    }
}

/// Natives and functions used (first bytes checked before each use).
const MAKE_PLACE: u64 = 0x4A9_65A0;
const MAKE_PLACE_HEAD: [u8; 8] = [0x56, 0x48, 0x83, 0xec, 0x40, 0x83, 0x79, 0x10];
/// The location a guid has (guid, out handle), 1 when there is one: near the garage the game's own stands
/// and none is made (0x4a965a0 answers 0 then).
const FIND_PLACE: u64 = 0x4A9_6840;
const FIND_PLACE_HEAD: [u8; 8] = [0x56, 0x48, 0x83, 0xec, 0x30, 0x83, 0x79, 0x10];
const PLACE_VALID: u32 = 0x4A8_8F70;
/// The main script's place event handler: its "valid" question (code offset in its code part).
const PLACE_VALID_AT: u64 = 0x2E_70F0;
const POST: u64 = 0x1FC_5C10;
const POST_HEAD: [u8; 8] = [0x55, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81];
const PLAYER_INFO: u64 = 0x4F6_1F30;
const PLAYER_INFO_HEAD: [u8; 8] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x85, 0xc9, 0x75];
const SCOPE_IN: u64 = 0x64_4B10;
const SCOPE_IN_HEAD: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
const SCOPE_OUT: u64 = 0x64_4920;
const SCOPE_OUT_HEAD: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57];
const POST_SCOPE: u64 = 0xA92_2DBC;
const POST_TYPE: u64 = 0xA92_2DB8;
const POST_PLAYER: u64 = 0xA92_2DC0;
const MAKE_VOLUME: u64 = 0x3C1_8BB0;
const MAKE_VOLUME_HEAD: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79];
const DROP_VOLUME: u64 = 0x3C1_8C10;
const DROP_VOLUME_HEAD: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79];
const VOLUME_BY_NAME: u64 = 0x4F1_F810;
const VOLUME_BY_NAME_HEAD: [u8; 8] = [0x85, 0xc9, 0x0f, 0x84, 0xa5, 0x00, 0x00, 0x00];
const VOLUME_IDS_CAP: u64 = 0xAB5_D238;
const VOLUME_IDS: u64 = 0xAB5_D240;
const SPHERE: u32 = 0xD6B1_6E1E;
const VOLUME_RADIUS: f32 = 40.0;

static GUID: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// The garage's volumes: number | name << 32 (0 unknown).
static VOLUMES: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Our place's handle (its type-2 events are dropped), 0 none.
static GUARDED: AtomicU64 = AtomicU64::new(0);
/// 0 nothing, 1 place made (waiting for the game's worldshops start).
static FAR_STEP: AtomicU8 = AtomicU8::new(0);
/// Our volumes stand (to be removed), and their removal asked.
static VOLUMES_MADE: AtomicU8 = AtomicU8::new(0);
static VOLUMES_DROP: AtomicU8 = AtomicU8::new(0);


/// Everything a far opening needs is known.
fn far_ready() -> bool {
    GUID[0].load(Relaxed) != 0 && VOLUMES.iter().all(|v| v.load(Relaxed) != 0)
}

fn head_ok(rva: u64, head: &[u8; 8]) -> bool {
    let b = base();
    b != 0 && peek::<[u8; 8]>(b + rva).as_ref() == Some(head)
}

/// Calls a native handler with its own result slots (the game's natives check the count at +0x10).
pub(crate) fn call_with(at: u64, args: &mut [u64]) -> [u64; 4] {
    let mut ret = [0u64; 4];
    let mut ctx = Native { args: args.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: args.len() as i32, _rest: [0; 0x2c] };
    // SAFETY: the game's handler, its first bytes checked by the caller; a context laid out as the game's.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute(at as usize);
        f(&mut ctx);
    }
    ret
}

/// The garage's location made far away, and the scripts told (on the main script's turn).
fn make_place() -> bool {
    let b = base();
    let heads = [(MAKE_PLACE, MAKE_PLACE_HEAD), (POST, POST_HEAD), (PLAYER_INFO, PLAYER_INFO_HEAD), (SCOPE_IN, SCOPE_IN_HEAD), (SCOPE_OUT, SCOPE_OUT_HEAD)];
    if heads.iter().any(|(at, h)| !head_ok(*at, h)) {
        tracing::warn!("garage menu: far: the game's code is not as expected");
        return false;
    }
    let guid = [GUID[0].load(Relaxed), GUID[1].load(Relaxed)];
    let mut out = [0u64; 4];
    let ret = call_with(b + MAKE_PLACE, &mut [guid[0], guid[1], out.as_mut_ptr() as u64, 0, 0, 0]);
    let mut handle = out[0] & 0xffff_ffff;
    let mut found = false;
    // The game's own stands (the player is near the garage): that one, told again.
    if ret[0] as u32 == 0 && head_ok(FIND_PLACE, &FIND_PLACE_HEAD) {
        let mut own = [0u64; 4];
        let has = call_with(b + FIND_PLACE, &mut [guid[0], guid[1], own.as_mut_ptr() as u64]);
        handle = own[0] & 0xffff_ffff;
        found = has[0] & 0xff == 1 && handle != 0 && handle != 0xffff_ffff;
    }
    if !found && (ret[0] as u32 != 8 || handle == 0) {
        tracing::warn!(answer = ret[0] as u32, "garage menu: far: the garage's place was not made");
        return false;
    }
    GUARDED.store(handle, Relaxed);
    #[repr(C, align(16))]
    struct Made { guid: [u64; 2], answer: u32, handle: u32 }
    #[repr(C, align(16))]
    struct Room([u8; 0x100]);
    let data = Made { guid, answer: 8, handle: handle as u32 };
    let (scope, kind, player) = (peek::<u32>(b + POST_SCOPE).unwrap_or(0), peek::<u32>(b + POST_TYPE).unwrap_or(0), peek::<u32>(b + POST_PLAYER).unwrap_or(0));
    let (mut keep, mut callback) = (Room([0; 0x100]), Room([0; 0x100]));
    // SAFETY: the game's own calls (heads checked) in the order the location manager makes them after making
    // a place, on the game thread, with zeroed rooms larger than the game's.
    let info = unsafe {
        let scope_in: extern "C" fn(*mut Room, u32) = std::mem::transmute((b + SCOPE_IN) as usize);
        let scope_out: extern "C" fn(*mut Room) = std::mem::transmute((b + SCOPE_OUT) as usize);
        let player_info: extern "C" fn(u32) -> u64 = std::mem::transmute((b + PLAYER_INFO) as usize);
        let post: extern "C" fn(u64, u32, *mut Room, *const Made) = std::mem::transmute((b + POST) as usize);
        scope_in(&mut keep, scope);
        let info = player_info(player);
        if info != 0 { post(info, kind, &mut callback, &data); }
        scope_out(&mut keep);
        info
    };
    tracing::info!(handle = format_args!("{handle:x}"), told = info != 0, found, "garage menu: far: garage place made");
    info != 0
}

/// The volume named `name`, 0 when none.
fn volume(name: u32) -> u64 {
    if !head_ok(VOLUME_BY_NAME, &VOLUME_BY_NAME_HEAD) { return 0; }
    // SAFETY: the game's lookup by name (first bytes checked), on the game thread.
    unsafe {
        let f: extern "C" fn(u32) -> u64 = std::mem::transmute((base() + VOLUME_BY_NAME) as usize);
        f(name)
    }
}

/// A sphere volume named `name` around `at`, as a script makes one; its shape description is kept for the game.
fn make_volume(name: u32, at: [f32; 3]) -> bool {
    #[repr(C, align(16))]
    struct Shape { _pad: u64, kind: u64, centre: [f32; 4], radius: f32, _rest: [f32; 7] }
    #[repr(C, align(16))]
    struct Kind([u32; 16]);
    let kind: &'static mut Kind = Box::leak(Box::new(Kind([0; 16])));
    kind.0[6] = SPHERE;
    let shape: &'static mut Shape = Box::leak(Box::new(Shape { _pad: 0, kind: kind as *mut Kind as u64, centre: [at[0], at[1], at[2], 0.0], radius: VOLUME_RADIUS, _rest: [0.0; 7] }));
    call_with(base() + MAKE_VOLUME, &mut [u64::from(name), &mut shape.kind as *mut u64 as u64])[0] as u32 == name
}

/// The volume named `name` takes number `number`: its own number and the numbers' table entry for it (made
/// by a volume named `number`).
fn renumber(name: u32, number: u32) -> bool {
    let obj = volume(name);
    let cap = u64::from(peek::<u32>(base() + VOLUME_IDS_CAP).unwrap_or(0));
    let table = peek::<u64>(base() + VOLUME_IDS).unwrap_or(0);
    if obj == 0 || cap == 0 || cap & (cap - 1) != 0 || table == 0 { return false; }
    let mut i = u64::from(number) & (cap - 1);
    for _ in 0..cap {
        match peek::<u32>(table + 16 * i) {
            Some(0) | None => return false,
            Some(k) if k == number => {
                // SAFETY: the game's volume object (just found) and the numbers' table entry for `number`.
                unsafe {
                    *((obj + 0x10) as *mut u32) = number;
                    *((table + 16 * i + 8) as *mut u64) = obj;
                }
                return true;
            }
            _ => i = (i + 1) & (cap - 1),
        }
    }
    false
}

/// The garage's volumes where the car stands (when the game has not got its own); true when they stand.
fn make_volumes() -> bool {
    if VOLUMES_MADE.load(Relaxed) != 0 { return true; }
    if !head_ok(MAKE_VOLUME, &MAKE_VOLUME_HEAD) || !head_ok(VOLUME_BY_NAME, &VOLUME_BY_NAME_HEAD) { return false; }
    let pairs = VOLUMES.each_ref().map(|v| { let v = v.load(Relaxed); (v as u32, (v >> 32) as u32) });
    // Near the garage the game's own stand: nothing to make.
    if pairs.iter().all(|(_, name)| volume(*name) != 0) { return true; }
    let Some(at) = car_place() else { return false };
    let mut ok = true;
    for (number, name) in pairs {
        ok &= (volume(number) != 0 || make_volume(number, at)) && make_volume(name, at) && renumber(name, number);
    }
    VOLUMES_MADE.store(1, Relaxed);
    tracing::info!(ok, "garage menu: far: garage volumes made");
    ok
}

/// Our volumes removed (the named ones first: they hold the numbers' entries).
fn drop_volumes() {
    if VOLUMES_MADE.swap(0, Relaxed) == 0 || !head_ok(DROP_VOLUME, &DROP_VOLUME_HEAD) { return; }
    let pairs = VOLUMES.each_ref().map(|v| { let v = v.load(Relaxed); (v as u32, (v >> 32) as u32) });
    for (_, name) in pairs { call_with(base() + DROP_VOLUME, &mut [u64::from(name), 1]); }
    for (number, _) in pairs { call_with(base() + DROP_VOLUME, &mut [u64::from(number), 1]); }
    tracing::info!("garage menu: far: garage volumes removed");
}

/// The car's place, as the scripts last got it (the most asked place).
fn car_place() -> Option<[f32; 3]> {
    let top = PLACES.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.values().max_by_key(|v| v.0).map(|v| v.1)))?;
    (top.iter().all(|v| v.is_finite()) && top[0].abs() > 10.0).then_some(top)
}

/// The code offset of the running object's current call.
pub(crate) fn code_at(obj: u64) -> u64 {
    let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
    if frame == 0 { return 0; }
    peek::<u64>(frame).unwrap_or(0).wrapping_sub(peek::<u64>(frame + 8).unwrap_or(0))
}

/// After a native call, before the rest: our place kept, and what a real visit shows of the volumes.
fn far_native(handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    if handler == PLACE_VALID {
        let g = GUARDED.load(Relaxed);
        if g == 0 || ret == 0 || retc == 0 || argc == 0 { return; }
        let a = peek::<u64>(args).unwrap_or(0);
        if a & 0xffff_ffff != g || (a >> 32) & 0xff != 2 { return; }
        let (hash, _, obj) = running();
        // SAFETY: the call's result slot, just written.
        if hash == MAIN && code_at(obj) == PLACE_VALID_AT { unsafe { *(ret as *mut u64) = 0 }; }
        return;
    }
}

// ---- No driving: the zone event handed to our copy at once ----
//
// worldshops' event pump asks the events of group 0 from a cursor (0x29cc290: group, &cursor, {types, room});
// it then reads each one's data (0x29cc370). While our copy waits for its zone event, one more "zone" type
// is added after what the game gave, so its read (answered as the garage's, as for a real one) comes at once.
const EVENT_TYPES: u32 = 0x29C_C290;
/// Our copy's cursor before its call (thread id << 32 | cursor), 0 none.
static CURSOR_BEFORE: AtomicU64 = AtomicU64::new(0);

fn waiting_copy() -> Option<u32> {
    if ARMED_AT.load(Relaxed) == 0 && LEAVE_OWED.load(Relaxed) == 0 { return None; }
    let (hash, tid, _) = running();
    (hash == WORLDSHOPS && tid != 0 && u64::from(tid) == OUR_TID.load(Relaxed)).then_some(tid)
}

fn inject_pre(regs: *mut Regs) {
    let (handler, args, _, argc, _) = native_slots(regs);
    if handler != EVENT_TYPES || args == 0 || argc < 4 { return; }
    let Some(tid) = waiting_copy() else { return };
    let (group, cursor) = (peek::<u64>(args).unwrap_or(1) as u32, peek::<u64>(args + 8).unwrap_or(0));
    if group != 0 || cursor < 0x10000 { return; }
    let Some(from) = peek::<u32>(cursor) else { return };
    CURSOR_BEFORE.store(u64::from(tid) << 32 | u64::from(from), Relaxed);
}

fn inject_post(handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    if handler != EVENT_TYPES || args == 0 || argc < 4 { return; }
    let before = CURSOR_BEFORE.swap(0, Relaxed);
    let Some(tid) = waiting_copy() else { return };
    if before == 0 || before >> 32 != u64::from(tid) { return; }
    let (cursor, types, room) = (peek::<u64>(args + 8).unwrap_or(0), peek::<u64>(args + 16).unwrap_or(0), peek::<u64>(args + 24).unwrap_or(0) as u32);
    let Some(after) = peek::<u32>(cursor) else { return };
    let given = after.wrapping_sub(before as u32);
    if types < 0x10000 || given >= room || room > 0x100 { return; }
    // SAFETY: the call's cursor and its types room (`room` entries of 4 bytes), as the native fills them.
    unsafe {
        *((types + 4 * u64::from(given)) as *mut u32) = ZONE_EVENT as u32;
        *(cursor as *mut u32) = after + 1;
        // "More to come": none (what the game had is all given).
        if ret != 0 && retc > 0 { *(ret as *mut u64) = 0; }
    }
    INJECTED.fetch_add(1, Relaxed);
}
// ---- The waiting copy woken ----
//
// The game runs a script's event pump only on a frame whose event queue holds an event of a type that
// script's thread has asked for (its dispatcher, around image offset 0x546c14f, asks each group "any of
// these?" with the thread's list, and only then calls the pump). A copy of worldshops waiting for its zone
// has asked for few types: far away our own volumes bring it one within a second, but near the garage (its
// own volumes standing, the car outside them) nothing comes, and the zone event we hand it waited for a
// chance one: seconds, up to a minute. So while our copy waits (for its zone, or to be told the car left),
// its thread also asks for two types that come several times a second (each carries one entity). worldshops
// never asks for them itself and has no handler for them: its pump skips them. They leave the list as soon
// as the wait is over.

/// In a thread's info: its asked event types, 16 bytes a group (room u32, count u32, the types' ids).
const THREAD_EVENTS: u64 = 0x4B8;
/// The game's own "this thread asks for this type" (the list, the group, the type's name): it grows the list.
const ASK_EVENT: u64 = 0x124_C9C0;
const ASK_EVENT_HEAD: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
/// The first group's types' names: a type's id is its place here (0x2bd of them).
const EVENT_NAMES: u64 = 0x630_7790;
const EVENT_NAMES_COUNT: u64 = 0x2BD;
/// Where the zone event's name stands there (the table is as we know it).
const ZONE_EVENT_ID: u64 = 0x17D;
/// Types that come all the time and say nothing to worldshops, the most frequent first.
const WAKE_TYPES: [u32; 2] = [0x2BDD_985F, 0x90F4_8BEB];
/// The thread whose list holds our types (0 none), and which of them are ours there (a bit each).
static WAKE_TID: AtomicU64 = AtomicU64::new(0);
static WAKE_OURS: AtomicU8 = AtomicU8::new(0);
static WAKE_TRIED_AT: AtomicU64 = AtomicU64::new(0);

fn event_id(name: u32) -> Option<u32> {
    let table = base() + EVENT_NAMES;
    (1..EVENT_NAMES_COUNT).find(|i| peek::<u32>(table + 4 * i) == Some(name)).map(|i| i as u32)
}

/// A thread's first group list (its address, count, types), when it looks right.
fn thread_events(tid: u32) -> Option<(u64, u32, u64)> {
    let b = base();
    if !head_ok(PLAYER_INFO, &PLAYER_INFO_HEAD) || !head_ok(ASK_EVENT, &ASK_EVENT_HEAD) { return None; }
    if peek::<u32>(b + EVENT_NAMES + 4 * ZONE_EVENT_ID) != Some(ZONE_EVENT as u32) { return None; }
    // SAFETY: the game's thread lookup by id (first bytes checked), on the game thread.
    let info = unsafe {
        let f: extern "C" fn(u32) -> u64 = std::mem::transmute((b + PLAYER_INFO) as usize);
        f(tid)
    };
    if info == 0 { return None; }
    let list = info + THREAD_EVENTS;
    let (room, count, types) = (peek::<u32>(list)?, peek::<u32>(list + 4)?, peek::<u64>(list + 8)?);
    // A copy waiting for its zone has asked for that event at least.
    let asked = (0..u64::from(count)).any(|i| peek::<u32>(types + 4 * i) == Some(ZONE_EVENT_ID as u32));
    (types > 0x10000 && count != 0 && count <= room && room < 0x400 && asked).then_some((list, count, types))
}

/// After any native call: our copy's thread asks for the frequent types while it waits, and no more after.
fn wake_post() {
    let woken = WAKE_TID.load(Relaxed);
    let waiting = ARMED_AT.load(Relaxed) != 0 || LEAVE_OWED.load(Relaxed) != 0;
    if woken == 0 && !waiting { return; }
    let (hash, tid, _) = running();
    if hash != WORLDSHOPS || tid == 0 || u64::from(tid) != OUR_TID.load(Relaxed) { return; }
    if waiting && woken == u64::from(tid) { return; }
    if !waiting && woken != u64::from(tid) { WAKE_TID.store(0, Relaxed); return; }
    // Not at every call: until the copy has asked for its zone event the list is looked at now and then.
    let now = super::ms();
    if waiting && now < WAKE_TRIED_AT.load(Relaxed) + 50 { return; }
    WAKE_TRIED_AT.store(now, Relaxed);
    let Some((list, before, _)) = thread_events(tid) else {
        // Not as we know it (or not yet): left alone.
        if !waiting { WAKE_TID.store(0, Relaxed); }
        return;
    };
    let has = |id: u32, count: u32, types: u64| (0..u64::from(count)).find(|i| peek::<u32>(types + 4 * i) == Some(id));
    let mut ours = if waiting { 0 } else { WAKE_OURS.load(Relaxed) };
    for (bit, name) in WAKE_TYPES.into_iter().enumerate() {
        let Some(id) = event_id(name) else { continue };
        let (Some(count), Some(types)) = (peek::<u32>(list + 4), peek::<u64>(list + 8)) else { break };
        match (waiting, has(id, count, types)) {
            (true, None) => {
                // SAFETY: the game's own asking (first bytes checked), for the running thread, on its turn.
                unsafe {
                    let ask: extern "C" fn(u64, i32, u32) = std::mem::transmute((base() + ASK_EVENT) as usize);
                    ask(list, 0, name);
                }
                ours |= 1 << bit;
            }
            // Only what we added leaves: the last one takes its place.
            (false, Some(i)) if ours & 1 << bit != 0 && count > 1 => {
                let last = peek::<u32>(types + 4 * u64::from(count - 1)).unwrap_or(id);
                // SAFETY: the running thread's own list (read just above), changed on its own turn.
                unsafe {
                    *((types + 4 * i) as *mut u32) = last;
                    *((list + 4) as *mut u32) = count - 1;
                }
                ours &= !(1 << bit);
            }
            _ => {}
        }
    }
    WAKE_OURS.store(ours, Relaxed);
    WAKE_TID.store(if waiting { u64::from(tid) } else { 0 }, Relaxed);
    tracing::info!(tid, waiting, before, count = peek::<u32>(list + 4).unwrap_or(0), "garage menu: the waiting copy's wake-up types");
}

/// How many times the waiting copy was handed the zone event before it took it (for the log).
static INJECTED: AtomicU64 = AtomicU64::new(0);

// ---- The overview camera: placed from the garage's anchor object ----
//
// worldshops finds its garage's anchor map object by name (0x3cd3160; first in its own scan at 0x419c3,
// retried each frame while not found) and places its cameras around it; far away that object is not there.
// While our garage runs, that name's lookups that find nothing are answered with the player (the game's
// own handle for them, as worldshops itself asks it: in the car, so the car's place and heading).
const FIND_BY_NAME: u32 = 0x3CD_3160;
/// The shop's own anchor scan: the name it asks there is the anchor's.
const ANCHOR_SCAN: u64 = 0x4_19C3;
const PLAYER: u64 = 0x450_4480;
const PLAYER_HEAD: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x83];
static ANCHOR_NAME: AtomicU64 = AtomicU64::new(0);
static ANCHOR_LINES: AtomicU64 = AtomicU64::new(0);

fn anchor_post(handler: u32, args: u64, argc: u32, ret: u64, retc: u32) {
    if handler != FIND_BY_NAME || ret == 0 || retc == 0 || args == 0 || argc == 0 || MOVING.load(Relaxed) == 0 { return; }
    let (hash, tid, obj) = running();
    if hash != WORLDSHOPS || u64::from(tid) != OUR_TID.load(Relaxed) { return; }
    let Some(name) = peek::<u32>(args).filter(|n| *n != 0) else { return };
    let at = code_at(obj);
    if at == ANCHOR_SCAN { ANCHOR_NAME.store(u64::from(name), Relaxed); }
    if u64::from(name) != ANCHOR_NAME.load(Relaxed) { return; }
    let was = [peek::<u64>(ret).unwrap_or(0), peek::<u64>(ret + 8).unwrap_or(0)];
    if was[0] != 0 || !head_ok(PLAYER, &PLAYER_HEAD) { return; }
    let player = call_with(base() + PLAYER, &mut []);
    if player[0] == 0 { return; }
    // SAFETY: the call's result slots (an entity handle, 16 bytes), just written.
    unsafe {
        *(ret as *mut u64) = player[0];
        *((ret + 8) as *mut u64) = player[1];
    }
    if ANCHOR_LINES.fetch_add(1, Relaxed) < 12 {
        tracing::info!(at = format_args!("{at:x}"), name = format_args!("{name:x}"), player = format_args!("{:x},{:x}", player[0], player[1]), "garage menu: camera anchor is the player");
    }
}

// ---- The menu's view: the drive-in scene's camera kept ----
//
// When its menu opens, worldshops' menu code stops showing script cameras (0x3cd5ee0 with 0, at 0x3a9c2d
// and 0x63c02 of the shared part), and what shows is the garage's own fixed camera: at the real garage.
// The drive-in scene's camera (made at 0x47ab4, dropped when the garage is left) still looks at the car
// then. While our garage runs, those calls at the menu's opening (the first of them and the ones right
// after) make it the active camera and read "show"; from the first move in the menu on they are left as
// they are, so each row's own camera shows.
const MAKE_CAMERA: u32 = 0x3CC_FE80;
const SCENE_CAMERA_AT: u64 = 0x4_7AB4;
const DROP_CAMERA: u32 = 0x3CD_00E0;
const SHOW_CAMERAS: u32 = 0x3CD_5EE0;
const MENU_HIDES_AT: [u64; 2] = [0x3A_9C2D, 0x6_3C02];
const CAMERA_ON: u64 = 0x3CD_64A0;
const CAMERA_ON_HEAD: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79];
/// How long after the first such call the opening lasts (ms).
const OPENING_MS: u64 = 400;
static SCENE_CAMERA: AtomicU64 = AtomicU64::new(0);
/// When this run's opening began (ms; 0 before).
static OPENED_AT: AtomicU64 = AtomicU64::new(0);
static VIEW_LINES: AtomicU64 = AtomicU64::new(0);

// ---- The garage's own fixed camera: left off ----
//
// Given its garage, worldshops switches the garage's placed camera on (0x3cd6d50 with the camera of each
// name of the garage's list, at 0x41d4b; off again when the garage is left). It stands at the real garage,
// and is what shows whenever the menu shows no camera of its own: at the menu's opening and in the rows
// that look at the whole car (Full Kits). For our garage, far from the real one, it is left off.
const FIXED_CAMERA: u32 = 0x3CD_6D50;
const FIXED_CAMERA_AT: u64 = 0x4_1D4B;
/// 0: the fixed camera as the game has it, the scene's camera kept at the opening; 1: the fixed camera left
/// off; 2: left off, and the scene's camera kept at the opening.
pub(crate) static VIEW_MODE: AtomicU8 = AtomicU8::new(1);
static FIXED_LINES: AtomicU64 = AtomicU64::new(0);

fn fixed_camera_pre(handler: u32, args: u64, argc: u32) {
    if handler != FIXED_CAMERA || args == 0 || argc < 3 || VIEW_MODE.load(Relaxed) == 0 { return; }
    let Some(obj) = ours_moving() else { return };
    if code_at(obj) != FIXED_CAMERA_AT || peek::<u32>(args + 16) == Some(0) { return; }
    // SAFETY: the call's third argument slot (on / off) on the script's stack.
    unsafe { *((args + 16) as *mut u64) = 0; }
    if FIXED_LINES.fetch_add(1, Relaxed) < 8 {
        tracing::info!(camera = format_args!("{:x}", peek::<u64>(args).unwrap_or(0)), "garage menu: the garage's fixed camera is left off");
    }
}

/// Whether this native call is our garage's, while it runs: its running object.
fn ours_moving() -> Option<u64> {
    if MOVING.load(Relaxed) == 0 { return None; }
    let (hash, tid, obj) = running();
    (hash == WORLDSHOPS && u64::from(tid) == OUR_TID.load(Relaxed)).then_some(obj)
}

/// Before a native call: the menu's "stop showing script cameras" shows the scene's camera instead.
fn view_pre(handler: u32, args: u64, argc: u32) {
    if handler != SHOW_CAMERAS || args == 0 || argc == 0 || VIEW_MODE.load(Relaxed) == 1 { return; }
    let camera = SCENE_CAMERA.load(Relaxed);
    if camera == 0 { return; }
    let Some(obj) = ours_moving() else { return };
    let at = code_at(obj);
    if !MENU_HIDES_AT.contains(&at) || peek::<u32>(args) != Some(0) || !head_ok(CAMERA_ON, &CAMERA_ON_HEAD) { return; }
    let now = super::ms().max(1);
    let opened = match OPENED_AT.compare_exchange(0, now, Relaxed, Relaxed) { Ok(_) => now, Err(at) => at };
    if now.saturating_sub(opened) > OPENING_MS { return; }
    call_with(base() + CAMERA_ON, &mut [camera, 1]);
    // SAFETY: the call's first argument slot on the script's stack.
    unsafe { *(args as *mut u64) = 1; }
    if VIEW_LINES.fetch_add(1, Relaxed) < 8 {
        tracing::info!(at = format_args!("{at:x}"), camera, "garage menu: the menu keeps the scene's camera");
    }
}

/// After a native call: the scene's camera, from its making to its dropping.
fn view_post(handler: u32, args: u64, argc: u32, ret: u64, retc: u32) {
    if handler == MAKE_CAMERA && ret != 0 && retc != 0 {
        let Some(obj) = ours_moving() else { return };
        if code_at(obj) == SCENE_CAMERA_AT {
            SCENE_CAMERA.store(u64::from(peek::<u32>(ret).unwrap_or(0)), Relaxed);
            OPENED_AT.store(0, Relaxed);
        }
    } else if handler == DROP_CAMERA && args != 0 && argc != 0 {
        let camera = SCENE_CAMERA.load(Relaxed);
        if camera != 0 && peek::<u32>(args).map(u64::from) == Some(camera) && ours_moving().is_some() { SCENE_CAMERA.store(0, Relaxed); }
    }
}

// ---- The car stage: closed to copies that are not running ----
//
// A copy given its garage waits (state 1, function 0x6c39a) until the player sits in a car the garage
// takes, then goes on with the visit. One of ours whose run was stopped there (cancelled, or the car not
// taken), and our older ones, must never go on: their "is the player in the car?" (0x4bf62c0 at 0x6c581)
// reads as no.
const IN_CAR: u32 = 0x4BF_62C0;
const IN_CAR_AT: u64 = 0x6_C581;

// ---- A copy whose run is over: ended ----
//
// worldshops asks each frame whether it was told to end (0x4460600 at its library's 0x1ffec) and, told so,
// cleans up and ends. A copy of ours that is done (its visit over, cancelled, or the car not taken) used to
// stay for good, with every older one: each still read the car's parts whenever the player's car changed,
// and kept what it read; a few menus later the game ran out of room, or drew a part one of them had let go.
// So a copy is told to end once its run is over (older ones at once).
const EXIT_ASKED: u32 = 0x446_0600;
/// How long our copy is idle before it is told to end (ms): its last steps of the visit first.
const END_AFTER_MS: u64 = 1_000;
static IDLE_SINCE: AtomicU64 = AtomicU64::new(0);
static ENDED_TID: AtomicU64 = AtomicU64::new(0);

fn end_post(handler: u32, ret: u64, retc: u32) {
    if handler != EXIT_ASKED || ret == 0 || retc == 0 { return; }
    let (hash, tid, _) = running();
    if hash != WORLDSHOPS || tid == 0 { return; }
    let end = if u64::from(tid) == OUR_TID.load(Relaxed) {
        let idle = PHASE.load(Relaxed) == 0 && ARMED_AT.load(Relaxed) == 0 && HOLD.load(Relaxed) == 0
            && MOVING.load(Relaxed) == 0 && LEAVING_AT.load(Relaxed) == 0;
        if !idle {
            IDLE_SINCE.store(0, Relaxed);
            false
        } else {
            let now = super::ms().max(1);
            let since = IDLE_SINCE.load(Relaxed);
            if since == 0 { IDLE_SINCE.store(now, Relaxed); }
            since != 0 && now.saturating_sub(since) >= END_AFTER_MS
        }
    } else {
        RETIRED.lock().map(|r| r.contains(&tid)).unwrap_or(false)
    };
    if !end { return; }
    // SAFETY: the call's result slot, just written.
    unsafe { *(ret as *mut u64) = 1; }
    if ENDED_TID.swap(u64::from(tid), Relaxed) != u64::from(tid) { tracing::info!(tid, "garage menu: the copy is told to end"); }
}

fn car_stage_post(handler: u32, ret: u64, retc: u32) {
    if handler != IN_CAR || ret == 0 || retc == 0 { return; }
    let (hash, tid, obj) = running();
    if hash != WORLDSHOPS || tid == 0 || code_at(obj) != IN_CAR_AT { return; }
    let stopped = if u64::from(tid) == OUR_TID.load(Relaxed) {
        LEAVING_AT.load(Relaxed) != 0 || ARMED_AT.load(Relaxed) == 0 && HOLD.load(Relaxed) == 0 && MOVING.load(Relaxed) == 0
    } else {
        RETIRED.lock().map(|r| r.contains(&tid)).unwrap_or(false)
    };
    // SAFETY: the call's result slot, just written.
    if stopped { unsafe { *(ret as *mut u64) = 0; } }
}

// ---- The menu's making: not spread over frames ----
//
// Given its garage, worldshops makes the menu's content (every part the car can take, each checked against
// what the player has) in its shared library, a little each frame: a loop there adds a cost for each step
// and, at 350, awaits the script's "next frame" object (0x99f19d); another awaits it every 10 items
// (0x5aa5a3); 41 places in all. That is some 190 frames, 6 seconds, which the game hides behind the
// drive-in scene we skip. While our garage's menu is being made, "is that await done?" (intrinsic 0x2e00
// right after the load of the "next frame" object) reads as yes, so the work goes on in the same frame; once
// a frame's work has lasted [`TURN_US`], the answer is left as it is and the script waits a frame as it
// would, so the game keeps drawing.
const IS_DONE: u16 = 0x2E00;
/// The script code of "is it done?" and, 19 or 20 bytes before it, of the load of the "next frame" object.
const IS_DONE_CODE: [u8; 4] = [0xe2, 0x48, 0x85, 0xb2];
const NEXT_FRAME_CODE: [u8; 7] = [0xb3, 0xa2, 0xaa, 0x94, 0x88, 0xb6, 0xc1];
const NEXT_FRAME_BACK: [u64; 2] = [19, 20];
/// How long one frame's share of the making may last (microseconds).
const TURN_US: u64 = 40_000;
/// The making never lasts longer than this (ms): after it, nothing is changed any more.
const MAKING_MS: u64 = 20_000;
/// Since when the menu is being made (ms; 0 when it is not).
static MAKING_SINCE: AtomicU64 = AtomicU64::new(0);
/// When this frame's share began (microseconds; 0: with the next await).
static TURN_AT: AtomicU64 = AtomicU64::new(0);
static MAKING_SKIPS: AtomicU64 = AtomicU64::new(0);
static MAKING_TURNS: AtomicU64 = AtomicU64::new(0);

fn making_begins() {
    TURN_AT.store(0, Relaxed);
    MAKING_SKIPS.store(0, Relaxed);
    MAKING_TURNS.store(0, Relaxed);
    MAKING_SINCE.store(super::ms().max(1), Relaxed);
}

/// Before a native call: the menu's first "stop showing script cameras" is the end of its making.
fn making_pre(handler: u32, args: u64, argc: u32) {
    if handler == TAB_VIEW {
        if args != 0 && argc != 0 && ours_moving().is_some_and(|obj| code_at(obj) == TAB_VIEW_AT) { TABS.fetch_add(1, Relaxed); }
        return;
    }
    if handler != SHOW_CAMERAS || args == 0 || argc == 0 { return; }
    let Some(obj) = ours_moving() else { return };
    let at = code_at(obj);
    if !MENU_HIDES_AT.contains(&at) { return; }
    if at == MENU_HIDES_AT[0] { VIEWS.fetch_add(1, Relaxed); }
    let since = MAKING_SINCE.swap(0, Relaxed);
    if since == 0 { return; }
    tracing::info!(ms = super::ms().saturating_sub(since), waits_skipped = MAKING_SKIPS.load(Relaxed), frames = MAKING_TURNS.load(Relaxed),
        "garage menu: the menu is made");
    frame_the_car();
}

/// A tab entered names its view to the menu's camera (the native, and where the script calls it), and the
/// camera's manager then changes its view ([`MENU_HIDES_AT`]'s first): both counted, for [`frame_the_car`].
const TAB_VIEW: u32 = 0x4BF_9490;
const TAB_VIEW_AT: u64 = 0x93_8100;
static TABS: AtomicU32 = AtomicU32::new(0);
static VIEWS: AtomicU32 = AtomicU32::new(0);

/// The pad's buttons for the tab before and the tab after (XInput's), how long one is held (ms), how long
/// the menu is left alone first, and how long a tab and a view are waited for.
const TAB_BEFORE: u16 = 0x0100;
const TAB_AFTER: u16 = 0x0200;
const TAP_MS: u64 = 80;
const TAP_AFTER_MS: u64 = 150;
const TAB_WAIT_MS: u64 = 600;
const VIEW_WAIT_MS: u64 = 2_500;
static TAP: AtomicU32 = AtomicU32::new(0);
static TAP_UNTIL: AtomicU64 = AtomicU64::new(0);

/// The pad buttons (XInput's) the game is given as held just now: the mod's own presses in the garage menu.
pub(crate) fn pad_tap() -> u16 {
    if TAP_UNTIL.load(Relaxed) != 0 && super::ms() < TAP_UNTIL.load(Relaxed) { TAP.load(Relaxed) as u16 } else { 0 }
}

/// The menu's camera frames the car (around it, turned by the stick) only when its view changes: at the
/// opening it has no frame, and away from the garage it showed the garage itself until the player went to
/// another tab's view and back. So that is done for them as the menu opens: the tab before (the last one,
/// with a view of its own), and once the camera has changed its view, the tab after (the first again).
fn frame_the_car() {
    std::thread::spawn(|| {
        let nap = |ms: u64| std::thread::sleep(std::time::Duration::from_millis(ms));
        let began = super::ms();
        nap(TAP_AFTER_MS);
        for (i, button) in [TAB_BEFORE, TAB_AFTER].into_iter().enumerate() {
            let (tabs, views) = (TABS.load(Relaxed), VIEWS.load(Relaxed));
            let went = || TABS.load(Relaxed) != tabs || VIEWS.load(Relaxed) != views;
            // By the pad (whichever is read), and when the menu did not take that, by the keyboard's key.
            for by_key in [false, true, false, true] {
                if MOVING.load(Relaxed) == 0 { return; }
                if by_key {
                    if !super::keys::tap_tab(i == 1) { continue; }
                } else {
                    TAP.store(u32::from(button), Relaxed);
                    TAP_UNTIL.store(super::ms() + TAP_MS, Relaxed);
                }
                for _ in 0..TAB_WAIT_MS / 10 {
                    if went() { break; }
                    nap(10);
                }
                if went() { break; }
            }
            if !went() {
                tracing::warn!(step = i, "garage menu: the menu did not take the tab button (its camera is left as it is)");
                return;
            }
            // The camera's manager must have seen the other tab's view before the first one is asked again.
            for _ in 0..VIEW_WAIT_MS / 10 {
                if VIEWS.load(Relaxed) != views || MOVING.load(Relaxed) == 0 { break; }
                nap(10);
            }
            nap(TAP_MS + 40);
        }
        tracing::info!(ms = super::ms().saturating_sub(began), "garage menu: the menu's camera is brought to the car");
    });
}

/// After an intrinsic call: while our menu is being made, its awaits of the next frame read as done.
unsafe extern "C" fn on_intrinsic(regs: *mut Regs, rsi: u64) {
    let since = MAKING_SINCE.load(Relaxed);
    if since == 0 { return; }
    // SAFETY: the code's stack (the trampoline gives its first word as `ret`): the handler's operand and
    // its result slot; the script code the interpreter is at, a call's length and its function's start
    // before it.
    unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        if *((sp + 0x30) as *const u16) != IS_DONE || (*regs).rax != 1 { return; }
        let done = (sp + 0xc0) as *mut u64;
        if *(done as *const u8) != 0 { return; }
        if ours_moving().is_none() { return; }
        let at = rsi.wrapping_sub(2);
        if *(at as *const [u8; 4]) != IS_DONE_CODE { return; }
        if !NEXT_FRAME_BACK.iter().any(|back| *((at - back) as *const [u8; 7]) == NEXT_FRAME_CODE) { return; }
        if super::ms().saturating_sub(since) > MAKING_MS {
            MAKING_SINCE.store(0, Relaxed);
            tracing::warn!("garage menu: the menu's making took too long: left to the game");
            return;
        }
        let now = super::START.elapsed().as_micros() as u64;
        let began = TURN_AT.load(Relaxed);
        if began == 0 {
            TURN_AT.store(now.max(1), Relaxed);
            MAKING_TURNS.fetch_add(1, Relaxed);
        } else if now.saturating_sub(began) > TURN_US {
            TURN_AT.store(0, Relaxed);
            return;
        }
        *done = 1;
        MAKING_SKIPS.fetch_add(1, Relaxed);
    }
}

// ---- The drive-in scene: skipped ----
//
// Given its garage, worldshops plays a drive-in scene (0x478e9): the car is put at the scene's start
// (0x3c135b0 at 0x47a8d), the player is given a drive task (0x4a95de0 at 0x47c32), each frame the car's
// speed is set (0x4a96f40 at 0x4775d), and the scene is over (0x47c8e) once its camera stopped moving
// (0x3cd3b40 at 0x47cc0) and that task ended. While our garage runs, those three calls are made for no
// one (their entity handle emptied) and the camera reads as "stopped": the car stays as it stands and the
// menu opens at once.
const CAMERA_MOVING: u32 = 0x3CD_3B40;
const SCENE_WAITS_AT: u64 = 0x4_7CC0;
/// (native, where in worldshops, slots): calls whose first slots are emptied. The entities take 2 slots each;
/// the drive task names the player and the car (with only the player emptied it is still given). The last is
/// the scene showing its camera (0x3cd5ee0 at 0x47bcc): told "do not show", so the view stays the player's
/// until the menu opens (which then shows that camera, see `view_pre`).
const SCENE_MOVES: [(u32, u64, u64); 4] =
    [(0x3C1_35B0, 0x4_7A8D, 2), (0x4A9_5DE0, 0x4_7C32, 4), (0x4A9_6F40, 0x4_775D, 2), (SHOW_CAMERAS, 0x4_7BCC, 1)];
static SCENE_LINES: AtomicU64 = AtomicU64::new(0);

fn scene_pre(handler: u32, args: u64, argc: u32) {
    if args == 0 || !SCENE_MOVES.iter().any(|(h, _, _)| *h == handler) { return; }
    let Some(obj) = ours_moving() else { return };
    let at = code_at(obj);
    let Some(&(_, _, slots)) = SCENE_MOVES.iter().find(|(h, a, _)| *h == handler && *a == at) else { return };
    if u64::from(argc) < slots { return; }
    // SAFETY: the call's first argument slots on the script's stack (argc of them, at least `slots`).
    unsafe { for i in 0..slots { *((args + 8 * i) as *mut u64) = 0; } }
    if SCENE_LINES.fetch_add(1, Relaxed) < 6 { tracing::info!(at = format_args!("{at:x}"), "garage menu: the scene's move is skipped"); }
}

fn scene_post(handler: u32, ret: u64, retc: u32) {
    if handler != CAMERA_MOVING || ret == 0 || retc == 0 { return; }
    let Some(obj) = ours_moving() else { return };
    if code_at(obj) != SCENE_WAITS_AT || peek::<u32>(ret) == Some(0) { return; }
    // SAFETY: the call's result slot, just written.
    unsafe { *(ret as *mut u64) = 0; }
}

/// The far place's worldshops start (its arguments, kept as KEPT is), and whether this run uses it.
static FAR_W0: AtomicU64 = AtomicU64::new(0);
static FAR_W1: AtomicU64 = AtomicU64::new(0);
static FAR_KEPT: AtomicU64 = AtomicU64::new(0);
static USE_FAR: AtomicU8 = AtomicU8::new(0);

/// The game's own volumes of the garage stand (the player is near it).
fn near_garage() -> bool {
    if VOLUMES_MADE.load(Relaxed) != 0 { return false; }
    VOLUMES.iter().all(|v| { let v = v.load(Relaxed); v != 0 && volume((v >> 32) as u32) != 0 })
}

/// The camera rig natives (by name 0x5a54414d and a part hash; a block by address).
const RIG_NATIVES: std::ops::Range<u32> = 0x3CD_4B00..0x3CD_5400;
const RIG_BLOCK: usize = 16;

/// Places near the garage's spot among these lanes (x, y, then z next) move by (car - spot).
fn shift_lanes(lanes: &mut [u32]) {
    let (car, s) = (core::array::from_fn::<f32, 3, _>(|i| f32::from_bits(CAR_AT[i].load(Relaxed) as u32)), spot());
    if car[0] == 0.0 || s[0] == 0.0 { return; }
    let d = [car[0] - s[0], car[1] - s[1], car[2] - s[2]];
    let n = lanes.len();
    let near = |v: u32, c: f32, r: f32| { let f = f32::from_bits(v); f.is_finite() && (f - c).abs() < r };
    let mut i = 0;
    while i + 1 < n {
        if near(lanes[i], s[0], 100.0) && near(lanes[i + 1], s[1], 100.0) {
            lanes[i] = (f32::from_bits(lanes[i]) + d[0]).to_bits();
            lanes[i + 1] = (f32::from_bits(lanes[i + 1]) + d[1]).to_bits();
            // z: the next lane, or the next word's low lane.
            for z in [i + 2, (i + 3) & !1] {
                if z < n && near(lanes[z], s[2], 40.0) { lanes[z] = (f32::from_bits(lanes[z]) + d[2]).to_bits(); break; }
            }
            i += 2;
        } else {
            i += 1;
        }
    }
}

/// A block a camera rig native reads or fills (when `at` is a readable address): its places moved.
fn shift_block(at: u64) {
    if at < 0x1_0000 || at > 0x7fff_ffff_0000 || at & 3 != 0 { return; }
    let Some(mut lanes) = peek::<[u32; RIG_BLOCK]>(at) else { return };
    let was = lanes;
    shift_lanes(&mut lanes);
    if lanes != was {
        // SAFETY: the block just read whole at this address (the native's argument), written back the same size.
        unsafe { *(at as *mut [u32; RIG_BLOCK]) = lanes; }
    }
}

/// After a camera rig native, while our garage runs: what it filled, moved too.
fn rig_post(handler: u32, args: u64, argc: u32) {
    if !RIG_NATIVES.contains(&handler) || MOVING.load(Relaxed) == 0 || args == 0 || argc > 16 { return; }
    if running().0 != WORLDSHOPS { return; }
    for i in 0..argc as u64 { shift_block(peek::<u64>(args + 8 * i).unwrap_or(0)); }
}
