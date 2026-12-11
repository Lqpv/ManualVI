//! Test only (the `garage-test` feature, never in a release): finding a place where the game's own
//! "request script" command can run. That command reads a per-thread context (the thread's TLS block 0,
//! `+0x1478`) that the game only sets on its own threads; on a thread without it the command faults.
//! This step only reads: it logs whether the thread that runs the drivetrain update has that context.
//!
//! The test proper: the context is not the script thread but the object the runner works on (its `+8`
//! is the thread), set only while a script runs. So the runner's entry is hooked, and on the main
//! script's turn, with the game's own context in place, "request script" is called for worldshops; once
//! its program is in memory it is started and the request dropped. It starts only when
//! `logs\manual6-garage-go.txt` appears (the file is removed when taken), so nothing happens until asked.
use super::{base, peek};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

/// The per-thread script context's offset in TLS block 0 (read by 0x141acdb6f).
const CONTEXT: u64 = 0x1478;
/// How often the check logs (ms).
const EVERY_MS: u64 = 5000;
static LOGGED_AT: AtomicU64 = AtomicU64::new(0);


/// This thread's TLS array as the game's code sees it.
fn tls_array() -> u64 {
    tls_pointer().wrapping_add(super::shop::tls_offset().unwrap_or(0))
}

/// This thread's `gs:[0x58]`.
fn tls_pointer() -> u64 {
    let v: u64;
    // The game's array is at an offset from it that larp chooses each run: none without it.
    if super::shop::tls_offset().is_none() { return 0; }
    // SAFETY: reads this thread's TEB field; no memory access beyond the segment read.
    unsafe { core::arch::asm!("mov {}, gs:[0x58]", out(reg) v, options(nostack, readonly, preserves_flags)) };
    v
}

/// The per-thread script context this thread has (0 when it has none), each step read without faulting.
pub(crate) fn context() -> u64 {
    if tls_pointer() == 0 { return 0; }
    let array = tls_array();
    let Some(block) = peek::<u64>(array) else { return 0 };
    if block == 0 { return 0; }
    peek::<u64>(block + CONTEXT).unwrap_or(0)
}

/// The player's vehicle, as the controls step last gave it (the drivetrain module sets it).
pub(crate) static PLAYER_VEHICLE: AtomicU64 = AtomicU64::new(0);

/// Called from the drivetrain update: logs every few seconds the player's vehicle.
pub(crate) fn probe(now_ms: u64) {
    let last = LOGGED_AT.load(Relaxed);
    if last != 0 && now_ms.saturating_sub(last) < EVERY_MS { return; }
    LOGGED_AT.store(now_ms.max(1), Relaxed);
    let vehicle = PLAYER_VEHICLE.load(Relaxed);
    tracing::info!(vehicle = format_args!("{vehicle:#x}"), kept = format_args!("{:#x}", KEPT.load(Relaxed)), "garage test: player vehicle");
    log_calls();
    log_branches();
    if true { return; }
    let array = if tls_pointer() != 0 { tls_array() } else { 0 };
    let block = if array != 0 { peek::<u64>(array).unwrap_or(0) } else { 0 };
    let ctx = context();
    let vtable = if ctx != 0 { peek::<u64>(ctx).unwrap_or(0) } else { 0 };
    let b = base();
    let vt_rva = if vtable > b && b != 0 { vtable - b } else { 0 };
    // SAFETY: no arguments.
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    tracing::info!(
        thread, tls_array = format_args!("{array:#x}"), block = format_args!("{block:#x}"),
        context = format_args!("{ctx:#x}"), context_vtable_rva = format_args!("{vt_rva:#x}"),
        "garage test: script context on the drivetrain thread"
    );
}

/// The game's script runner (the interpreter): the code that runs a script's turn calls it with the
/// running object in `rcx`, after putting that object in the thread's script context (0x143de2048); the
/// object's `+8` is the script thread. Its first bytes (push r15; push r14; push r13) move to the
/// trampoline, so our steps run on the script's turn with the game's own context in place.
const RUNNER: usize = 0x3DE_2550;
const RUNNER_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The main script: the requests are made as it (it lives as long as the session).
const MAIN: u32 = 0x5B5E_EFFE;
/// 0 not looked at, 1 hooked, 2 left alone.
static HOOK: AtomicU8 = AtomicU8::new(0);
static CHECKED_CONTEXT: AtomicU8 = AtomicU8::new(0);
static CHECKED_AT: AtomicU64 = AtomicU64::new(0);

/// Hooks the runner's entry once (the menu's thread, often: cheap after).
pub(crate) fn install() {
    let b = base() as usize;
    if b == 0 || HOOK.load(Relaxed) != 0 { return; }
    // SAFETY: the game's mapped code, its first bytes checked by hook_entry; nothing jumps into them.
    let r = unsafe { super::hook::hook_entry(b + RUNNER, &RUNNER_HEAD, std::mem::transmute::<unsafe extern "C" fn(*mut super::hook::Regs, u64), super::hook::Before>(on_run)) };
    HOOK.store(if r.is_ok() { 1 } else { 2 }, Relaxed);
    match r {
        Ok(()) => tracing::info!("garage test: script runner hooked"),
        Err(e) => tracing::warn!(error = %e, "garage test: script runner left alone"),
    }
    // SAFETY: as above; the handler's first bytes (push rsi; push rdi; sub rsp, 0x28) are checked.
    let r = unsafe { super::hook::hook_entry(b + REQUEST as usize, &REQUEST_HEAD[..6], on_request) };
    if r.is_ok() { WATCHED.store(1, Relaxed); }
    // SAFETY: as above; the interpreter's native-call step, inside its body (movzx r14d, byte [rsp+0x34]).
    match unsafe { super::hook::hook_inside(b + NATIVE_STEP as usize, &NATIVE_STEP_HEAD, on_native) } {
        Ok(()) => tracing::info!("garage test: native calls watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: native calls not watched"),
    }
    // SAFETY: as above; the native-call step just before `call r15` (lea rcx, [rsp+0xa8]): the arguments
    // are on the script's stack, the slots at rsp+0xa8.. already written.
    match unsafe { super::hook::hook_inside(b + 0x3DE_7503, &[0x48, 0x8d, 0x8c, 0x24, 0xa8, 0, 0, 0], on_native_pre) } {
        Ok(()) => tracing::info!("garage test: native arguments watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: native arguments not watched"),
    }
    // SAFETY: as above; the interpreter's compare-and-branch handlers, each starting
    // `mov r?x, [r13]; lea r?x, [r?x-8|-0x10]` (no jump lands inside those 8 bytes).
    let mut branches = 0;
    for &(at, head) in BRANCHES.iter() {
        let before: super::hook::Before = unsafe { std::mem::transmute(on_branch as unsafe extern "C" fn(*mut super::hook::Regs, u64)) };
        match unsafe { super::hook::hook_inside(b + at as usize, &head, before) } {
            Ok(()) => branches += 1,
            Err(e) => tracing::warn!(at = format_args!("{at:#x}"), error = %e, "garage test: branch not watched"),
        }
    }
    tracing::info!(branches, "garage test: branches watched");
    // SAFETY: as above; inside the event-data lookup (0x1409d42c0), the found event in rax:
    // mov r9, [rax]; mov rcx, rax (its rsp 0 mod 16, as hook_inside wants).
    let before: super::hook::Before = unsafe { std::mem::transmute(on_event as unsafe extern "C" fn(*mut super::hook::Regs, u64)) };
    match unsafe { super::hook::hook_inside(b + 0x9D_431D, &[0x4c, 0x8b, 0x08, 0x48, 0x89, 0xc1], before) } {
        Ok(()) => tracing::info!("garage test: events watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: events not watched"),
    }
    // SAFETY: as above; the byte field store (opcode 99): mov rax, [r13]; movzx edx, byte [rsp+0x30].
    let before: super::hook::Before = unsafe { std::mem::transmute(on_store_byte as unsafe extern "C" fn(*mut super::hook::Regs, u64)) };
    match unsafe { super::hook::hook_inside(b + 0x3DE_72CB, &[0x49, 0x8b, 0x45, 0x00, 0x0f, 0xb6, 0x54, 0x24, 0x30], before) } {
        Ok(()) => tracing::info!("garage test: byte stores watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: byte stores not watched"),
    }
    // SAFETY: as above; the script thread's init (push rsi; push rdi; push rbp; push rbx; sub rsp, 0x28).
    match unsafe { super::hook::hook_entry(b + INIT as usize, &INIT_HEAD, on_init) } {
        Ok(()) => tracing::info!("garage test: script starts watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: script starts not watched"),
    }
    match r {
        Ok(()) => tracing::info!("garage test: request command watched"),
        Err(e) => tracing::warn!(error = %e, "garage test: request command not watched"),
    }
}

/// What a script of the game's own passed with its last request (its 2nd and 3rd arguments; the 3rd is
/// the type of the object the command returns, which the game builds from it).
static SEEN_ARG1: AtomicU64 = AtomicU64::new(0);
static SEEN_ARG2: AtomicU64 = AtomicU64::new(0);
static SEEN: AtomicU8 = AtomicU8::new(0);
/// Set while our own call runs, so it is not taken for the game's.
static OURS: AtomicU8 = AtomicU8::new(0);
/// The request command's entry is hooked (its first bytes are a jump now; it was checked before).
static WATCHED: AtomicU8 = AtomicU8::new(0);

/// The module of the function a running object is in, as the game finds it (vtable slot 4, 0x1403dd2e0):
/// from the frame at `+0x48` back, 0x38 bytes a frame, the first frame whose `+0x18` is set gives `+8`.
/// The request's 3rd argument is a type number within that module.
fn module_of(running: u64) -> u64 {
    let Some(mut frame) = peek::<u64>(running + 0x48).filter(|f| *f != 0) else { return 0 };
    for _ in 0..256 {
        match peek::<u64>(frame + 0x18) {
            Some(0) => frame -= 0x38,
            Some(_) => return peek::<u64>(frame + 8).unwrap_or(0),
            None => return 0,
        }
    }
    0
}
static SEEN_MODULE: AtomicU64 = AtomicU64::new(0);
/// The go file was taken and the request waits for the main script to be in the right module.
static PENDING: AtomicU8 = AtomicU8::new(0);
static PENDING_AT: AtomicU64 = AtomicU64::new(0);
static MISMATCH_LOGGED_AT: AtomicU64 = AtomicU64::new(0);

/// The interpreter's native-call step (0x143de7411): the handler's RVA is the dword at the code's
/// `[rsp+0x30]` (it adds the image base to it, 0x143de745c, and calls it).
/// Just after the call returned (0x143de752a, mov rax, [rsp+0x90]): the call's context is still at the
/// code's `[rsp+0xa8]` (arguments), `+0xb0` (results), `+0xb8` (argument count), `+0xbc` (result count).
const NATIVE_STEP: u64 = 0x3DE_752A;
const NATIVE_STEP_HEAD: [u8; 8] = [0x48, 0x8b, 0x84, 0x24, 0x90, 0x00, 0x00, 0x00];
/// A call as last seen: how often, its arguments and its results.
#[derive(Default, Clone)]
struct Seen { n: u64, args: Vec<u64>, ret: Vec<u64>, pc: u64, module: u64 }
/// Which handlers worldshops calls: (ours, handler RVA) to what was seen.
/// Event native calls logged so far.
static EVENT_LINES: AtomicU64 = AtomicU64::new(0);
static STACKS_LOGGED: AtomicU64 = AtomicU64::new(0);
/// Set by logs/manual6-garage-event.txt: the next zone event our copy reads becomes the garage's.
static EVENT_ARMED: AtomicU64 = AtomicU64::new(0);
/// Our copy is held in the garage's zone (its leaving events read as entering).
static EVENT_HOLD: AtomicU64 = AtomicU64::new(0);
/// The spoof goes to the game's own copy instead of ours.
static EVENT_GAME: AtomicU64 = AtomicU64::new(0);
static CODE_DUMPED: AtomicU8 = AtomicU8::new(0);
static CALLS: std::sync::Mutex<Option<std::collections::HashMap<(bool, u32), Seen>>> = std::sync::Mutex::new(None);

/// The running script's hash on this thread, read the way the game reads it (0 when none).
fn running_hash() -> (u32, u32) {
    let (h, t, _) = running_full();
    (h, t)
}

/// The running script's hash, thread id and running object on this thread (zeros when none).
fn running_full() -> (u32, u32, u64) {
    let t = tls_pointer();
    if t == 0 { return (0, 0, 0); }
    // SAFETY: the game's TLS array (larp's view of it), its block 0 and the running object the game keeps
    // there while a script runs; each step checked for 0.
    unsafe {
        let block = *((t + super::shop::tls_offset().unwrap_or(0)) as *const u64);
        if block == 0 { return (0, 0, 0); }
        let running = *((block + CONTEXT) as *const u64);
        if running == 0 { return (0, 0, 0); }
        let thread = *((running + 8) as *const u64);
        if thread == 0 { return (0, 0, 0); }
        let program = *((thread + 0x270) as *const u64);
        if program == 0 { return (0, 0, 0); }
        (*((program + 0x10) as *const u32), *((thread + 0x348) as *const u32), running)
    }
}

/// The garage's car spot (where its scene, camera and the car's drive in are placed).
/// Learnt from the last real garage entry (its first 0x3c11470 call); the first garage tried until then.
static SPOT_AT: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
fn spot() -> [f32; 3] {
    if SPOT_AT[0].load(Relaxed) == 0 { return [-6301.49, 4231.96, 22.79]; }
    core::array::from_fn(|i| f32::from_bits(SPOT_AT[i].load(Relaxed) as u32))
}
/// The garage's zone (zone id | second word << 32), learnt from the last real entry; the first garage's until then.
static ZONE: AtomicU64 = AtomicU64::new(0);
/// The last zone a real (not ours, not held) worldshops was told it entered.
static LAST_ENTERED: AtomicU64 = AtomicU64::new(0);
/// The spot is taken once per entry (re-armed when its menu starts).
static SPOT_LEARNT: AtomicU64 = AtomicU64::new(0);
/// 1 until an entry's zone is taken; again 1 when that garage visit ends (9 -> 0).
static ZONE_OPEN: AtomicU64 = AtomicU64::new(1);
fn zone() -> (u32, u32) {
    let z = ZONE.load(Relaxed);
    if z == 0 { (0xBA6C_5E9F, 0x138C_62F9) } else { (z as u32, (z >> 32) as u32) }
}
/// Where the scene goes (the car's place, from logs/manual6-garage-car.txt "x y z"), as f32 bits; 0 = none.
static CAR_AT: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static MOVED_LINES: AtomicU64 = AtomicU64::new(0);
/// Entity places asked by any script: handle -> (times asked, last place).
static PLACES: std::sync::Mutex<Option<std::collections::HashMap<(u64, u64), (u64, [f32; 3])>>> = std::sync::Mutex::new(None);
/// From the spoof until the menu's state machine is back at 0 (9 -> 0).
static MOVING: AtomicU64 = AtomicU64::new(0);

/// Before a worldshops native call, while held: any place near the garage's spot in its arguments moves
/// by (car - spot), so the scene, its camera and the car's drive in happen where the car stands.
unsafe extern "C" fn on_native_pre(regs: *mut super::hook::Regs) {
    if MOVING.load(Relaxed) == 0 || CAR_AT[0].load(Relaxed) == 0 { return; }
    let (hash, tid, _) = running_full();
    if hash != WORLDSHOPS { return; }
    let car: [f32; 3] = core::array::from_fn(|i| f32::from_bits(CAR_AT[i].load(Relaxed) as u32));
    let d = [car[0] - spot()[0], car[1] - spot()[1], car[2] - spot()[2]];
    // SAFETY: the step's own slots on the code's stack (handler RVA, argument pointer and count).
    let (handler, args, argc) = unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        (*((sp + 0x30) as *const u32), *((sp + 0xa8) as *const u64), *((sp + 0xb8) as *const u32))
    };
    if args == 0 || argc == 0 || argc > 16 { return; }
    let n = argc as usize * 2;
    // SAFETY: the call's argument slots (argc words) on the script's stack, read and written as 32-bit lanes.
    let lanes = unsafe { std::slice::from_raw_parts_mut(args as *mut u32, n) };
    let near = |v: u32, c: f32, r: f32| { let f = f32::from_bits(v); f.is_finite() && (f - c).abs() < r };
    let before: Vec<u32> = lanes.to_vec();
    let mut i = 0;
    let mut moved = false;
    while i + 1 < n {
        if near(lanes[i], spot()[0], 100.0) && near(lanes[i + 1], spot()[1], 100.0) {
            lanes[i] = (f32::from_bits(lanes[i]) + d[0]).to_bits();
            lanes[i + 1] = (f32::from_bits(lanes[i + 1]) + d[1]).to_bits();
            // z: the next lane, or the next word's low lane.
            for z in [i + 2, (i + 2 + 1) & !1] {
                if z < n && near(lanes[z], spot()[2], 40.0) { lanes[z] = (f32::from_bits(lanes[z]) + d[2]).to_bits(); break; }
            }
            moved = true;
            i += 2;
        } else { i += 1; }
    }
    if moved && MOVED_LINES.fetch_add(1, Relaxed) < 300 {
        let show = |l: &[u32]| l.iter().map(|v| format!("{:.1}", f32::from_bits(*v))).collect::<Vec<_>>().join(",");
        tracing::info!(tid, handler = format_args!("{handler:x}"), before = %show(&before), after = %show(lanes), "garage test: scene moved in a call");
    }
}

/// The script that starts the world's shops (worldshops among them) when the player enters their zones.
const LAUNCHER: u32 = 0x5B5E_EFFE;
/// The spoof goes to the launcher (it starts the game's own worldshops, with its real arguments).
static EVENT_LAUNCHER: AtomicU64 = AtomicU64::new(0);
static LAUNCHER_LINES: AtomicU64 = AtomicU64::new(0);
static LAUNCH_LOG_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The launcher's last calls: handler, code offset, argc, 4 arguments, 2 results.
static RING: std::sync::Mutex<Option<std::collections::VecDeque<[u64; 9]>>> = std::sync::Mutex::new(None);
static RING_DUMPS: AtomicU64 = AtomicU64::new(0);
/// Until then, the launcher's entity-place answers (0x3c09d00) are the garage's spot.
static FAKE_POS_UNTIL: AtomicU64 = AtomicU64::new(0);
static FAKE_POS_LINES: AtomicU64 = AtomicU64::new(0);
static LAUNCH_CALL_LINES: AtomicU64 = AtomicU64::new(0);

/// The car's place now: the place most asked about (the player's), as the scripts last got it.
fn capture_car() {
    let top = PLACES.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.values().max_by_key(|v| v.0).copied()));
    if let Some((_, at)) = top {
        if at.iter().all(|v| v.is_finite()) && at[0].abs() > 10.0 {
            for i in 0..3 { CAR_AT[i].store(at[i].to_bits() as u64, Relaxed); }
            tracing::info!(x = at[0], y = at[1], z = at[2], "garage test: scene goes to the car (now)");
        }
    }
}

/// After the launcher's event reads: logged; when armed, its first zone event becomes the garage's
/// "entered"; while held, the garage's "left" reads as "entered".
fn on_launcher_native(regs: *mut super::hook::Regs, tid: u32) {
    // SAFETY: the step's own slots on the code's stack.
    let (handler, args, argc) = unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        (*((sp + 0x30) as *const u32), *((sp + 0xa8) as *const u64), *((sp + 0xb8) as *const u32))
    };
    // Every launcher call into a ring (the last 4000): written out when it asks for worldshops.
    // SAFETY: the running object's frame top and the call's slots, as on_native reads them.
    unsafe {
        let (_, _, running) = running_full();
        let frame = *((running + 0x48) as *const u64);
        let at = if frame == 0 { 0 } else { (*(frame as *const u64)).wrapping_sub(*((frame + 8) as *const u64)) };
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        let (ret, retc) = (*((sp + 0xb0) as *const u64), *((sp + 0xbc) as *const u32));
        let arg = |i: u64| if args != 0 && (i as u32) < argc { *((args + 8 * i) as *const u64) } else { 0 };
        let r = |i: u64| if ret != 0 && (i as u32) < retc { *((ret + 8 * i) as *const u64) } else { 0 };
        let e = [handler as u64, at, argc as u64, arg(0), arg(1), arg(2), arg(3), r(0), r(1)];
        if let Ok(mut q) = RING.lock() {
            let q = q.get_or_insert_with(std::collections::VecDeque::new);
            if q.len() >= 4000 { q.pop_front(); }
            q.push_back(e);
        }
    }
    // For a while after the garage's zone event (real or given): every native the launcher calls.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    if now < LAUNCH_LOG_UNTIL.load(Relaxed) && LAUNCH_CALL_LINES.fetch_add(1, Relaxed) < 3000 {
        // SAFETY: the running object's frame top (code address, module) and the call's slots, as on_native reads them.
        unsafe {
            let (_, _, running) = running_full();
            let frame = *((running + 0x48) as *const u64);
            let (pc, module) = if frame == 0 { (0, 0) } else { (*(frame as *const u64), *((frame + 8) as *const u64)) };
            let sp = std::ptr::addr_of!((*regs).ret) as u64;
            let (ret, retc) = (*((sp + 0xb0) as *const u64), *((sp + 0xbc) as *const u32));
            let av: Vec<String> = (0..argc.min(6) as u64).map(|i| if args != 0 { format!("{:x}", *((args + 8 * i) as *const u64)) } else { String::new() }).collect();
            let rv: Vec<String> = (0..retc.min(3) as u64).map(|i| if ret != 0 { format!("{:x}", *((ret + 8 * i) as *const u64)) } else { String::new() }).collect();
            tracing::info!(tid, handler = format_args!("{handler:x}"), at = format_args!("{:x}", pc.wrapping_sub(module)), args = %av.join(","), ret = %rv.join(","), "garage test: launcher call");
        }
    }
    if handler == 0x3C0_9D00 && now < FAKE_POS_UNTIL.load(Relaxed) {
        // SAFETY: the call's result slots (x, y | _, z) on the script's stack, just written by the native.
        unsafe {
            let sp = std::ptr::addr_of!((*regs).ret) as u64;
            let (ret, retc) = (*((sp + 0xb0) as *const u64), *((sp + 0xbc) as *const u32));
            if ret != 0 && retc >= 2 {
                *(ret as *mut u64) = (spot()[0].to_bits() as u64) | ((spot()[1].to_bits() as u64) << 32);
                let hi = *((ret + 8) as *const u64) & !0xffff_ffff;
                *((ret + 8) as *mut u64) = hi | spot()[2].to_bits() as u64;
                if FAKE_POS_LINES.fetch_add(1, Relaxed) < 20 { tracing::info!(tid, "garage test: launcher told the player is at the garage"); }
            }
        }
    }
    if handler != 0x29C_C370 || args == 0 || argc < 4 { return; }
    // SAFETY: the call's argument slots; its data buffer (a[2], a[3] bytes) on the script's stack.
    unsafe {
        let a: Vec<u64> = (0..4).map(|i| *((args + 8 * i) as *const u64)).collect();
        if a[2] < 0x10000 { return; }
        let words: Vec<String> = (0..(a[3].min(0x20) as u64 + 3) / 4).map(|i| format!("{:08x}", *((a[2] + 4 * i) as *const u32))).collect();
        if a[0] >> 32 != 0x90F4_8BEB && LAUNCHER_LINES.fetch_add(1, Relaxed) < 400 {
            tracing::info!(tid, kind = format_args!("{:x}", a[0] >> 32), group = a[0] as u32, index = a[1] as u32, data = %words.join(" "), "garage test: launcher event");
        }
        if a[0] >> 32 != 0xE175_C7F3 || a[3] < 12 { return; }
        let data = &mut *(a[2] as *mut [u32; 3]);
        if data[0] == zone().0 && data[2] & 0xff == 1 {
            LAUNCH_LOG_UNTIL.store(now + 4000, Relaxed);
            tracing::info!("garage test: launcher got the garage's zone (entered)");
        }
        if EVENT_LAUNCHER.load(Relaxed) != 0 && EVENT_ARMED.swap(0, Relaxed) != 0 {
            let before = *data;
            *data = [zone().0, zone().1, 1];
            LAUNCH_LOG_UNTIL.store(now + 4000, Relaxed);
            capture_car();
            EVENT_HOLD.store(1, Relaxed);
            MOVING.store(1, Relaxed);
            // The worldshops it starts reads its own zone event next: that one is given the garage too.
            EVENT_LAUNCHER.store(0, Relaxed);
            EVENT_GAME.store(1, Relaxed);
            EVENT_ARMED.store(1, Relaxed);
            tracing::info!(before = ?before, "garage test: zone event given to the launcher");
        } else if EVENT_HOLD.load(Relaxed) != 0 && data[0] == zone().0 && data[2] & 0xff == 0 {
            data[2] = 1;
            tracing::info!("garage test: launcher kept in the garage zone");
        }
    }
}

/// Before a script's native call: counts worldshops' calls.
unsafe extern "C" fn on_native(regs: *mut super::hook::Regs) {
    let (hash, tid, running) = running_full();
    // Any script asking an entity's place (0x3c09d00: handle, 0 -> x, y | _, z): kept per handle, so the
    // player's (the most asked) can be picked.
    // SAFETY: the step's own slots, as below.
    unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        if *((sp + 0x30) as *const u32) == 0x3C0_9D00 {
            let (args, ret) = (*((sp + 0xa8) as *const u64), *((sp + 0xb0) as *const u64));
            if args != 0 && ret != 0 {
                let key = (*(args as *const u64), *((args + 8) as *const u64));
                let (a, b) = (*(ret as *const u64), *((ret + 8) as *const u64));
                let at = [f32::from_bits(a as u32), f32::from_bits((a >> 32) as u32), f32::from_bits(b as u32)];
                if let Ok(mut m) = PLACES.lock() {
                    let m = m.get_or_insert_with(std::collections::HashMap::new);
                    if m.len() < 4096 || m.contains_key(&key) {
                        let e = m.entry(key).or_insert((0, at));
                        e.0 += 1; e.1 = at;
                    }
                }
            }
        }
    }
    if hash == LAUNCHER { on_launcher_native(regs, tid); return; }
    if hash != WORLDSHOPS { return; }
    // SAFETY: the running object's frame stack top, where the interpreter put the call's code address
    // (0x143de74b9) and the frame's module, before the call.
    let (pc, module) = unsafe {
        let frame = *((running + 0x48) as *const u64);
        if frame == 0 { (0, 0) } else { (*(frame as *const u64), *((frame + 8) as *const u64)) }
    };
    // SAFETY: the code's stack, whose first word the trampoline gives as `ret`; the step's own slots.
    let (handler, args, ret, argc, retc) = unsafe {
        let sp = std::ptr::addr_of!((*regs).ret) as u64;
        (*((sp + 0x30) as *const u32), *((sp + 0xa8) as *const u64), *((sp + 0xb0) as *const u64),
         *((sp + 0xb8) as *const u32), *((sp + 0xbc) as *const u32))
    };
    // SAFETY: the call's argument and result slots on the script's stack, as the call just used them.
    let read = |at: u64, n: u32| -> Vec<u64> { (0..n.min(6) as u64).map(|i| if at != 0 { unsafe { *((at + 8 * i) as *const u64) } } else { 0 }).collect() };
    let ours = tid != 0 && tid as u64 == OUR_TID.load(Relaxed);
    // The event natives, one by one (a few hundred lines at most): what each copy asks and gets.
    const EVENT_NATIVES: [u32; 8] = [0x29C_C170, 0x29C_C220, 0x29C_C290, 0x29C_C370, 0x29C_C570, 0x29C_C5D0, 0x29C_C620, 0x29C_C670];
    // Our copy reads a zone event (group 0, type 0xe175c7f3, 12 bytes): when armed, it becomes "entered the
    // garage's zone" ({zone 0xba6c5e9f, 0x138c62f9, 1}), as the game's copy got on driving in.
    // Which copy gets it: ours, or ("game" in the file) the game's own copy that stays after leaving.
    // Learning the garage from a real entry (not ours, nothing held): the zone it is told it entered, and
    // its spot (0x3c11470's place).
    if !ours && MOVING.load(Relaxed) == 0 && EVENT_HOLD.load(Relaxed) == 0 {
        let a = read(args, argc);
        if handler == 0x29C_C370 && a.len() >= 4 && a[0] >> 32 == 0xE175_C7F3 && a[2] > 0x10000 && a[3] >= 12 {
            // SAFETY: the call's data buffer, just filled.
            let d = unsafe { *(a[2] as *const [u32; 3]) };
            if d[2] & 0xff == 1 { LAST_ENTERED.store(d[0] as u64 | (d[1] as u64) << 32, Relaxed); }
        }
        if handler == 0x3C1_1470 && a.len() >= 2 && SPOT_LEARNT.swap(1, Relaxed) == 0 {
            let at = [f32::from_bits(a[0] as u32), f32::from_bits((a[0] >> 32) as u32), f32::from_bits(a[1] as u32)];
            if at.iter().all(|v| v.is_finite()) && at[0].abs() > 10.0 {
                for i in 0..3 { SPOT_AT[i].store(at[i].to_bits() as u64, Relaxed); }
                tracing::info!(x = at[0], y = at[1], z = at[2], "garage test: garage spot learnt");
            } else { SPOT_LEARNT.store(0, Relaxed); }
        }
    }
    let target = if EVENT_GAME.load(Relaxed) != 0 { tid != 0 && !ours } else { ours };
    if target && handler == 0x29C_C370 && EVENT_ARMED.load(Relaxed) != 0 {
        let a = read(args, argc);
        if a.len() >= 4 && a[0] >> 32 == 0xE175_C7F3 && a[2] > 0x10000 && EVENT_ARMED.swap(0, Relaxed) != 0 {
            // SAFETY: the call's data buffer (12 bytes asked for) and result slot on the script's stack.
            unsafe {
                let before = *(a[2] as *const [u32; 3]);
                *(a[2] as *mut [u32; 3]) = [zone().0, zone().1, 1];
                if ret != 0 && retc > 0 { *(ret as *mut u64) = 0; }
                EVENT_HOLD.store(tid as u64, Relaxed);
                MOVING.store(1, Relaxed);
                capture_car();
                tracing::info!(before = ?before, tid, "garage test: zone event given");
            }
        }
    }
    // Our copy, once given the garage: the game's own "left the garage's zone" (same zone, 0) would close the
    // menu at once, so it reads as "entered" again (ignored by the open menu).
    if tid != 0 && handler == 0x29C_C370 && EVENT_HOLD.load(Relaxed) != 0 {
        let a = read(args, argc);
        if a.len() >= 4 && a[0] >> 32 == 0xE175_C7F3 && a[2] > 0x10000 {
            // SAFETY: as above.
            unsafe {
                let data = &mut *(a[2] as *mut [u32; 3]);
                // The flag is the low byte (the rest of the word is left over).
                if data[0] == zone().0 && data[2] & 0xff == 0 {
                    data[2] = 1;
                    tracing::info!(tid, ours, "garage test: copy kept in the garage zone");
                }
            }
        }
    }
    // The game's copy, started for the held garage, gives up (its car stage 2 -> 4, menu 5 -> 7) when
    // 0x4c17ea0(0x66103a94, 1) at module offset 0x686951 answers 1: while held, it answers 0.
    if handler == 0x4C1_7EA0 && EVENT_HOLD.load(Relaxed) != 0 && pc.wrapping_sub(module) == 0x68_6951 && ret != 0 && retc > 0 {
        // SAFETY: the call's result slot on the script's stack, just written by the native.
        unsafe {
            let was = *(ret as *const u64);
            *(ret as *mut u64) = 0;
            tracing::info!(tid, ours, was, "garage test: give-up check answered 0");
        }
    }
    // Who runs a script's event handling: the game code on the stack (return addresses after calls).
    if handler == 0x29C_C170 && STACKS_LOGGED.fetch_add(1, Relaxed) < 6 {
        let b = base() as u64;
        let sp = unsafe { std::ptr::addr_of!((*regs).ret) as u64 };
        let mut found = Vec::new();
        for i in 0..0x1000u64 {
            let Some(v) = peek::<u64>(sp + 8 * i) else { break };
            if v <= b + 0x1000 || v >= b + 0x5F4_1000 { continue; }
            // A return address: a call just before it (E8 rel32, FF /2 with 2-, 3- or 6-byte forms).
            let call = peek::<u8>(v - 5) == Some(0xE8)
                || peek::<u8>(v - 2) == Some(0xFF) && peek::<u8>(v - 1).is_some_and(|m| m & 0x38 == 0x10)
                || peek::<u8>(v - 3) == Some(0xFF) && peek::<u8>(v - 2).is_some_and(|m| m & 0x38 == 0x10)
                || peek::<u8>(v - 6) == Some(0xFF) && peek::<u8>(v - 5).is_some_and(|m| m & 0x38 == 0x10);
            if call { found.push(format!("+{:x}:{:x}", i * 8, v - b)); }
            if found.len() >= 40 { break; }
        }
        tracing::info!(ours, tid, stack = %found.join(" "), "garage test: event handling stack");
    }
    if EVENT_NATIVES.contains(&handler) && EVENT_LINES.fetch_add(1, Relaxed) < 600 {
        let a = read(args, argc);
        let buffer = a.get(2).copied().filter(|&p| p > 0x10000 && p < 0x7fff_0000_0000).map(|p| {
            (0..4u64).map(|i| format!("{:016x}", peek::<u64>(p + 8 * i).unwrap_or(0xdead))).collect::<Vec<_>>().join(" ")
        }).unwrap_or_default();
        tracing::info!(ours, tid, handler = format_args!("{handler:x}"), pc = format_args!("{pc:x}"),
            args = ?a.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>(), ret = ?read(ret, retc).iter().map(|x| format!("{x:x}")).collect::<Vec<_>>(),
            buffer = %buffer, "garage test: event native");
    }
    if let Ok(mut m) = CALLS.lock() {
        let e = m.get_or_insert_with(Default::default).entry((ours, handler)).or_default();
        e.n += 1;
        e.pc = pc;
        e.module = module;
        if e.n <= 64 || e.n % 64 == 0 {
            e.args = read(args, argc);
            e.ret = read(ret, retc);
        }
    }
}

/// Logs and clears the counts.
/// The interpreter's compare-and-branch handlers (opcodes 159-196): entry and its first 8 bytes.
const BRANCHES: [(u64, [u8; 8]); 37] = [
    (0x3de3570, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de35cd, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de3613, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de3db5, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de3dce, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de3eab, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de402c, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de43ea, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de453e, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de4678, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de469f, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de4732, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de4818, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de486b, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de49af, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de4b57, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de4bec, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de509b, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de540e, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de546a, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de5e53, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de62d5, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de644b, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de659c, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de65e2, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de6624, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de6a18, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de6d60, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de6ee9, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de7011, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de702c, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de71a2, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de71cb, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
    (0x3de78b5, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de7a08, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf8]),
    (0x3de7e0a, [0x49, 0x8b, 0x45, 0x00, 0x48, 0x8d, 0x48, 0xf0]),
    (0x3de8248, [0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8d, 0x41, 0xf0]),
];
/// Branches worldshops took: (ours, code address, opcode) to (count, the two values on top of its stack).
static BRANCHED: std::sync::Mutex<Option<std::collections::HashMap<(bool, u64, u16), (u64, u64, u64)>>> = std::sync::Mutex::new(None);

/// At a compare-and-branch handler: `rsi` is the instruction's address + 2, its stack top at running+0x90.
unsafe extern "C" fn on_branch(_regs: *mut super::hook::Regs, rsi: u64) {
    let (hash, tid, running) = running_full();
    if hash != WORLDSHOPS { return; }
    let ours = tid != 0 && tid as u64 == OUR_TID.load(Relaxed);
    // SAFETY: the running object's value stack and the instruction, as the handler is about to use them.
    let (op, a, b2) = unsafe {
        let top = *((running + 0x90) as *const u64);
        let w = *((rsi - 2) as *const u16);
        ((w as u32).wrapping_mul(0x3315) as u16, *((top - 8) as *const u64), *((top - 16) as *const u64))
    };
    // At worldshops' check of its state byte (this+0x28: 0 outside, 3 entering, 5 in the menu), our copy
    // may be given a state to try (logs/manual6-garage-state.txt).
    let exact = STATE_PC.load(Relaxed);
    if op == 169 && (rsi - 2 == exact || exact == 0 && unsafe { (rsi - 2).wrapping_sub(*((*((running + 0x48) as *const u64) + 8) as *const u64)) } == STATE_CHECK) {
        // SAFETY: the frame's first argument (`this`), a live managed object the script is reading.
        unsafe {
            let frame = *((running + 0x48) as *const u64);
            let this = if frame != 0 { *(*((frame + 0x10) as *const u64) as *const u64) } else { 0 };
            if this != 0 {
                let at = (this + 0x28) as *mut u8;
                let state = *at;
                // Each copy's object, whenever its state changes (rare): what else goes with the state.
                if let Ok(mut m) = STATES.lock() {
                    let last = m.get_or_insert_with(Default::default).insert(this, state);
                    if last != Some(state) {
                        let words: Vec<String> = (0..0x20u64).map(|i| format!("{:x}", *((this + 8 * i) as *const u64))).collect();
                        tracing::info!(ours, tid, this = format_args!("{this:#x}"), state, from = ?last, object = %words.join(" "), "garage test: worldshops state changed");
                    }
                }
                if ours {
                    STATE_SEEN.store(this << 8 | state as u64, Relaxed);
                    let want = STATE_WANT.swap(0, Relaxed);
                    if want != 0 { *at = (want & 0xff) as u8; }
                }
            }
        }
    }
    if ours && op == 169 && MODULE_LOGGED.swap(1, Relaxed) == 0 {
        // SAFETY: as above.
        let module = unsafe { *((*((running + 0x48) as *const u64) + 8) as *const u64) };
        tracing::info!(pc = format_args!("{:#x}", rsi - 2), module = format_args!("{module:#x}"), "garage test: our branch module");
    }
    if let Ok(mut m) = BRANCHED.lock() {
        let e = m.get_or_insert_with(Default::default).entry((ours, rsi - 2, op)).or_default();
        *e = (e.0 + 1, a, b2);
    }
}

/// worldshops' `if (this.state != 0xff)`: its offset in the frame's module (the module moves between boots).
const STATE_CHECK: u64 = 0x9_2F9E;
/// The state to write into our copy at its next check (0 for none; +0x100 so 0 can be asked for).
static STATE_WANT: AtomicU64 = AtomicU64::new(0);
/// Our copy's `this` and state byte, as last seen: `this << 8 | state`.
/// The state check's exact address, when given (0: by module offset).
static STATE_PC: AtomicU64 = AtomicU64::new(0);
/// Each worldshops object's state as last seen.
static STATES: std::sync::Mutex<Option<std::collections::HashMap<u64, u8>>> = std::sync::Mutex::new(None);
static MODULE_LOGGED: AtomicU8 = AtomicU8::new(0);
static STATE_SEEN: AtomicU64 = AtomicU64::new(0);

/// At a byte field store (`obj.field = value`, opcode 99): who sets a state machine's state (+0x28).
unsafe extern "C" fn on_store_byte(regs: *mut super::hook::Regs, rsi: u64) {
    let (hash, tid, running) = running_full();
    if hash != WORLDSHOPS { return; }
    // SAFETY: the code's stack (operand) and the script's value stack, as the handler is about to use them.
    unsafe {
        let k = *((std::ptr::addr_of!((*regs).ret) as u64 + 0x30) as *const u8);
        if k != 0x20 { return; }
        let top = *((running + 0x90) as *const u64);
        let value = *((top - 8) as *const u8);
        let obj = *((top - 16) as *const u64);
        if obj == 0 { return; }
        // Only state machines (the class every worldshops state object had).
        let known = STATES.lock().ok().and_then(|m| m.as_ref().map(|m| m.contains_key(&obj))).unwrap_or(false);
        if !known { return; }
        let ours = tid != 0 && tid as u64 == OUR_TID.load(Relaxed);
        // A real entry starting (0 -> 1, nothing held): the zone it entered is the garage's; its spot next.
        if !ours && value == 1 && *((obj + 0x28) as *const u8) == 0 && MOVING.load(Relaxed) == 0 && EVENT_HOLD.load(Relaxed) == 0 {
            let z = LAST_ENTERED.load(Relaxed);
            // Only the entry's first start (its menu's state machine; the car's follows with another zone).
            if z != 0 && ZONE_OPEN.swap(0, Relaxed) != 0 && ZONE.swap(z, Relaxed) != z {
                SPOT_LEARNT.store(0, Relaxed);
                tracing::info!(zone = format_args!("{:x}", z as u32), second = format_args!("{:x}", z >> 32), "garage test: garage zone learnt");
            }
        }
        // Leaving the menu (5 -> 7): the drive out waits for the real "left the zone", so the hold ends.
        if value == 7 && *((obj + 0x28) as *const u8) == 5 && EVENT_HOLD.swap(0, Relaxed) != 0 {
            tracing::info!(tid, ours, "garage test: menu left, hold released");
        }
        if value == 0 && *((obj + 0x28) as *const u8) == 9 { ZONE_OPEN.store(1, Relaxed); }
        if value == 0 && *((obj + 0x28) as *const u8) == 9 && MOVING.swap(0, Relaxed) != 0 {
            tracing::info!(tid, ours, "garage test: garage over, scene back");
        }
        // The frames, innermost first: code address and module.
        let mut frames = Vec::new();
        let mut f = *((running + 0x48) as *const u64);
        for _ in 0..10 {
            if f == 0 { break; }
            let pc = *(f as *const u64);
            let module = *((f + 8) as *const u64);
            if pc == 0 && module == 0 { break; }
            frames.push(format!("{pc:x}/{:x}", pc.wrapping_sub(module)));
            f -= 0x38;
        }
        let words: Vec<String> = (0..0x10u64).map(|i| format!("{:x}", *((obj + 8 * i) as *const u64))).collect();
        tracing::info!(ours, tid, at = format_args!("{:#x}", rsi - 2), obj = format_args!("{obj:#x}"), value,
            old = *((obj + 0x28) as *const u8), frames = %frames.join(" "), object = %words.join(" "),
            "garage test: state written");
    }
}

/// Events a script read (group, event): the event's class and contents, when they change.
static EVENTS: std::sync::Mutex<Option<std::collections::HashMap<(u32, u64), Vec<u64>>>> = std::sync::Mutex::new(None);

/// A script reads an event's data: `rax` the event, `rsi` its group.
unsafe extern "C" fn on_event(regs: *mut super::hook::Regs, rsi: u64) {
    let (hash, tid, _) = running_full();
    if hash != WORLDSHOPS { return; }
    // SAFETY: the event the game just found, a live object.
    unsafe {
        let event = (*regs).rax;
        if event == 0 { return; }
        let words: Vec<u64> = (0..0x18u64).map(|i| *((event + 8 * i) as *const u64)).collect();
        let class = words[0].wrapping_sub(base() as u64);
        let mut changed = false;
        if let Ok(mut m) = EVENTS.lock() {
            let e = m.get_or_insert_with(Default::default).entry((hash, event)).or_default();
            if *e != words { *e = words.clone(); changed = true; }
        }
        if changed {
            let text: Vec<String> = words.iter().map(|w| format!("{w:x}")).collect();
            tracing::info!(script = format_args!("{hash:#x}"), tid, group = rsi as u32, event = format_args!("{event:#x}"),
                class = format_args!("{class:#x}"), words = %text.join(" "), "garage test: event read");
        }
    }
}

fn log_branches() {
    let car = crate::root().join("logs").join("manual6-garage-car.txt");
    if let Ok(t) = std::fs::read_to_string(&car) {
        let _ = std::fs::remove_file(&car);
        if t.contains("auto") {
            let mut top: Vec<((u64, u64), (u64, [f32; 3]))> = PLACES.lock().ok().and_then(|m| m.as_ref().map(|m| m.iter().map(|(k, v)| (*k, *v)).collect())).unwrap_or_default();
            top.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
            for (k, (n, at)) in top.iter().take(12) {
                tracing::info!(handle = format_args!("{:x},{:x}", k.0, k.1), n, x = at[0], y = at[1], z = at[2], "garage test: entity place");
            }
        }
        let v: Vec<f32> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 {
            for i in 0..3 { CAR_AT[i].store(v[i].to_bits() as u64, Relaxed); }
            tracing::info!(x = v[0], y = v[1], z = v[2], "garage test: scene goes to the car");
        }
    }
    let armed = crate::root().join("logs").join("manual6-garage-event.txt");
    if armed.exists() {
        let text = std::fs::read_to_string(&armed).unwrap_or_default();
        let game = text.contains("game");
        let _ = std::fs::remove_file(&armed);
        EVENT_GAME.store(game as u64, Relaxed);
        // "launcher": for 15 s the launcher is told the player stands at the garage (so it starts the
        // garage's worldshops with its real arguments); that worldshops' first zone event is the garage's.
        if text.contains("launcher") {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
            FAKE_POS_UNTIL.store(now + 15_000, Relaxed);
            EVENT_GAME.store(1, Relaxed);
        }
        EVENT_LAUNCHER.store(0, Relaxed);
        EVENT_ARMED.store(1, Relaxed);
        tracing::info!(game, "garage test: zone event armed");
    }
    let seen = STATE_SEEN.load(Relaxed);
    if seen != 0 { tracing::info!(this = format_args!("{:#x}", seen >> 8), state = seen & 0xff, "garage test: our worldshops state"); }
    let file = crate::root().join("logs").join("manual6-garage-state.txt");
    if let Ok(t) = std::fs::read_to_string(&file) {
        let _ = std::fs::remove_file(&file);
        let mut words = t.split_whitespace();
        let value = words.next().and_then(|w| w.parse::<u64>().ok());
        if let Some(pc) = words.next().and_then(|w| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok()) {
            STATE_PC.store(pc, Relaxed);
            tracing::info!(pc = format_args!("{pc:#x}"), "garage test: state check address given");
        }
        if let Some(v) = value {
            STATE_WANT.store(0x100 | v.min(0xff), Relaxed);
            tracing::info!(state = v, "garage test: state asked for");
        }
    }
    let Some(m) = BRANCHED.lock().ok().and_then(|mut m| m.take()) else { return };
    for ours in [false, true] {
        let mut v: Vec<_> = m.iter().filter(|((o, _, _), _)| *o == ours).map(|((_, pc, op), e)| (*pc, *op, *e)).collect();
        if v.is_empty() { continue; }
        v.sort_by_key(|e| e.0);
        let list: String = v.iter().map(|(pc, op, (n, a, b))| format!("{pc:x}/{op}:{n}({a:x},{b:x})")).collect::<Vec<_>>().join(" ");
        tracing::info!(ours, count = v.len(), branches = %list, "garage test: worldshops branches");
    }
}

fn log_calls() {
    let Some(m) = CALLS.lock().ok().and_then(|mut m| m.take()) else { return };
    for ours in [false, true] {
        let mut v: Vec<_> = m.iter().filter(|((o, _), _)| *o == ours).map(|((_, h), n)| (*h, n.clone())).collect();
        if v.is_empty() { continue; }
        v.sort_by_key(|(h, _)| *h);
        let hex = |w: &[u64]| w.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(",");
        let list: String = v.iter().map(|(h, s)| format!("{h:x}:{}({})={}@{:x}", s.n, hex(&s.args), hex(&s.ret), s.pc)).collect::<Vec<_>>().join(" ");
        if ours && CODE_DUMPED.swap(1, Relaxed) == 0 {
            // Small windows around each call site, read off the game's thread (a wide range hung the game).
            let sites: Vec<(u32, u64, u64)> = v.iter().filter(|(_, s)| s.pc != 0).map(|(h, s)| (*h, s.pc, s.module)).collect();
            std::thread::spawn(move || {
                let mut text = String::new();
                for (h, pc, module) in &sites {
                    let from = pc.saturating_sub(0x180) & !31;
                    text += &format!("== handler {h:x} pc {pc:x} module {module:x}\n");
                    for a in (from..from + 0x300).step_by(32) {
                        text += &format!("{a:x}:");
                        for i in 0..4 { text += &format!(" {:016x}", peek::<u64>(a + 8 * i).unwrap_or(0).swap_bytes()); }
                        text += "\n";
                    }
                }
                let _ = std::fs::write(crate::root().join("logs").join("manual6-worldshops-code.txt"), text);
                tracing::info!(sites = sites.len(), "garage test: worldshops code dumped");
            });
        }
        tracing::info!(ours, count = v.len(), calls = %list, "garage test: worldshops native calls");
    }
}

/// The script thread's init (its vtable's slot 1): `(thread, script hash, start arguments)`. The arguments
/// are `{kind u32, _, type u32, _, data, size}`: a program that takes arguments checks their type and size
/// (0x143debbd0), and the thread takes the data (it is freed with the thread).
const INIT: u64 = 0x1C1_8340;
const INIT_HEAD: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28];
/// The game's allocator (what the thread frees the data with).
const ALLOC: u64 = 0x4F9_7130;
const REPLAY: bool = false;
const ALLOC_HEAD: [u8; 5] = [0xba, 0x10, 0x00, 0x00, 0x00];
/// Registers a block (address, bytes) whose words are references the managed heap must keep: how the
/// game keeps a start's arguments alive (the thread unregisters and frees them when it ends, 0x143de1770).
const ROOT: u64 = 0x7_09B0;
const ROOT_HEAD: [u8; 4] = [0x48, 0x83, 0xec, 0x38];
/// worldshops' last arguments from the game: its two words, and our own registered block holding the
/// reference, which keeps the object alive after the game lets its own go.
static KEPT_W0: AtomicU64 = AtomicU64::new(0);
static KEPT_W1: AtomicU64 = AtomicU64::new(0);
static KEPT: AtomicU64 = AtomicU64::new(0);

/// A block of the game's own, registered with the managed heap, holding `reference`; 0 when not made.
fn rooted(reference: u64) -> u64 {
    let b = base();
    if b == 0 || peek::<[u8; 5]>(b + ALLOC).as_ref() != Some(&ALLOC_HEAD) || peek::<[u8; 4]>(b + ROOT).as_ref() != Some(&ROOT_HEAD) {
        return 0;
    }
    // SAFETY: the game's allocator and root registration, their first bytes checked; called on a script
    // thread (the heap is the thread's); the block is written before it is registered.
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
/// worldshops' start arguments as the game last gave them: the two words, and the data.
static START_ARGS: std::sync::Mutex<Option<(u64, u64, Vec<u8>)>> = std::sync::Mutex::new(None);

/// Before a script thread's init: logs what the game starts, and keeps worldshops' arguments.
unsafe extern "C" fn on_init(regs: *mut super::hook::Regs) {
    // SAFETY: the trampoline's saved registers.
    let (hash, args) = unsafe { ((*regs).rdx as u32, (*regs).r8) };
    if args == 0 { return; }
    let (w0, w1, data, size) = (
        peek::<u64>(args).unwrap_or(0), peek::<u64>(args + 8).unwrap_or(0),
        peek::<u64>(args + 0x10).unwrap_or(0), peek::<u64>(args + 0x18).unwrap_or(0),
    );
    let ours = OURS.load(Relaxed) != 0;
    let mut bytes = Vec::new();
    if data != 0 && size != 0 && size <= 0x4000 {
        for i in 0..size.div_ceil(8) {
            bytes.extend_from_slice(&peek::<u64>(data + 8 * i).unwrap_or(0).to_le_bytes());
        }
        bytes.truncate(size as usize);
    }
    let shown: String = bytes.iter().take(0x200).map(|b| format!("{b:02x}")).collect();
    tracing::info!(
        ours, hash = format_args!("{hash:#010x}"), w0 = format_args!("{w0:#x}"), w1 = format_args!("{w1:#x}"),
        data = format_args!("{data:#x}"), size, bytes = %shown,
        "garage test: script starting"
    );
    if hash == WORLDSHOPS && data != 0 {
        // The data is an object of the game's managed heap: its words around it, and what its pointers reach.
        let b = base();
        let show = |at: u64, n: u64| -> String {
            (0..n).map(|i| {
                let v = peek::<u64>(at + 8 * i).unwrap_or(0xdead);
                if b != 0 && v > b && v < b + 0xb10_0000 { format!("{:+x}:r{:x}", 8 * i as i64, v - b) } else { format!("{:+x}:{v:x}", 8 * i as i64) }
            }).collect::<Vec<_>>().join(" ")
        };
        tracing::info!(around = %show(data - 0x20, 0x30), "garage test: worldshops arguments object");
        for i in 0..0x20u64 {
            let v = peek::<u64>(data + 8 * i).unwrap_or(0);
            if v > 0x1_0000_0000 && v < 0x7ff0_0000_0000 && v & 7 == 0 && peek::<u64>(v).is_some() {
                tracing::info!(field = format_args!("{:#x}", 8 * i), at = format_args!("{v:#x}"), words = %show(v - 0x10, 0x20), "garage test: worldshops arguments field");
            }
        }
    }
    if hash == WORLDSHOPS && !ours && data != 0 && size == 1 {
        let reference = peek::<u64>(data).unwrap_or(0);
        if reference != 0 {
            let kept = rooted(reference);
            if kept != 0 {
                KEPT_W0.store(w0, Relaxed);
                KEPT_W1.store(w1, Relaxed);
                KEPT.store(kept, Relaxed);
            }
            tracing::info!(reference = format_args!("{reference:#x}"), kept = format_args!("{kept:#x}"), "garage test: worldshops arguments kept");
        }
    }
    // Not kept: the data is a managed object (see above), not bytes to copy.
    if REPLAY && hash == WORLDSHOPS && !ours && bytes.len() as u64 == size {
        if let Ok(mut saved) = START_ARGS.lock() { *saved = Some((w0, w1, bytes)); }
    }
}

/// Before the request command: logs a script's own call and keeps its arguments.
unsafe extern "C" fn on_request(regs: *mut super::hook::Regs) {
    // SAFETY: the trampoline's saved registers; the command's context, as the game passes it.
    let native = unsafe { (*regs).rcx };
    let Some(args) = peek::<u64>(native).filter(|a| *a != 0) else { return };
    let argc: i32 = peek(native + 0x10).unwrap_or(-1);
    let (a0, a1, a2) = (peek::<u64>(args).unwrap_or(0), peek::<u64>(args + 8).unwrap_or(0), peek::<u64>(args + 16).unwrap_or(0));
    let ours = OURS.load(Relaxed) != 0;
    let ctx = context();
    let thread = if ctx != 0 { peek::<u64>(ctx + 8).unwrap_or(0) } else { 0 };
    let by = if thread != 0 { peek::<u64>(thread + 0x270).filter(|p| *p != 0).and_then(|p| peek::<u32>(p + 0x10)).unwrap_or(0) } else { 0 };
    let module = if ctx != 0 { module_of(ctx) } else { 0 };
    tracing::info!(
        ours, by = format_args!("{by:#010x}"), module = format_args!("{module:#x}"), argc, hash = format_args!("{:#010x}", a0 as u32),
        arg1 = format_args!("{a1:#x}"), arg2 = format_args!("{a2:#x}"),
        "garage test: request command called"
    );
    if a0 as u32 == WORLDSHOPS && RING_DUMPS.fetch_add(1, Relaxed) < 3 {
        let copy: Vec<[u64; 9]> = RING.lock().ok().and_then(|q| q.as_ref().map(|q| q.iter().copied().collect())).unwrap_or_default();
        let n = RING_DUMPS.load(Relaxed);
        std::thread::spawn(move || {
            let text: String = copy.iter().map(|e| format!("{:x} @{:x} n{} {:x},{:x},{:x},{:x} = {:x},{:x}\n", e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])).collect();
            let _ = std::fs::write(crate::root().join("logs").join(format!("manual6-launcher-ring{n}.txt")), text);
        });
        tracing::info!("garage test: launcher ring written");
    }
    if !ours && by == MAIN {
        SEEN_ARG1.store(a1, Relaxed);
        SEEN_ARG2.store(a2, Relaxed);
        SEEN_MODULE.store(module, Relaxed);
        SEEN.store(if module != 0 { 1 } else { 0 }, Relaxed);
    }
}

/// Before the runner: `rcx` is the running object.
unsafe extern "C" fn on_run(regs: *mut super::hook::Regs, rsi: u64) {
    // SAFETY: the trampoline's saved registers.
    let running = unsafe { (*regs).rcx };
    // SAFETY: the runner's object, whose `+8` thread and the thread's `+0x270` program the game reads
    // right here too (0x143de1f1e); the program may be missing.
    let hash = unsafe {
        let thread = *((running + 8) as *const u64);
        let program = if thread != 0 { *((thread + 0x270) as *const u64) } else { 0 };
        if program == 0 { return; }
        *((program + 0x10) as *const u32)
    };
    if hash != MAIN { return; }
    let thread = peek::<u64>(running + 8).unwrap_or(0);
    let array = if tls_pointer() != 0 { tls_array() } else { 0 };
    // SAFETY: this thread's TLS array and block 0, which the game's own code read just before this call.
    let (block, raw) = unsafe {
        let block = if array != 0 { *(array as *const u64) } else { 0 };
        (block, if block != 0 { *((block + CONTEXT) as *const u64) } else { 0 })
    };
    let ctx = raw;
    let now = super::ms();
    let n = CHECKED_CONTEXT.load(Relaxed);
    if n < 6 && now.saturating_sub(CHECKED_AT.load(Relaxed)) >= 2000 {
        CHECKED_CONTEXT.store(n + 1, Relaxed);
        CHECKED_AT.store(now, Relaxed);
        // SAFETY: no arguments.
        let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        tracing::info!(
            id, running = format_args!("{running:#x}"), thread = format_args!("{thread:#x}"),
            rsi = format_args!("{rsi:#x}"), array = format_args!("{array:#x}"), block = format_args!("{block:#x}"),
            raw = format_args!("{raw:#x}"), peeked = format_args!("{:#x}", context()), same = ctx == running,
            "garage test: main script runs"
        );
    }
    if ctx != running { return; }
    step(running, now);
}

const WORLDSHOPS: u32 = 0x9866_AF61;
/// The native handlers for "request script" and "script no longer needed", and the start-script function.
const REQUEST: u64 = 0x446_1230;
const REQUEST_HEAD: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x36, 0x48];
const RELEASE: u64 = 0x446_9BB0;
const RELEASE_HEAD: [u8; 16] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x27, 0x48];
const START: u64 = 0x29D_E990;
const START_HEAD: [u8; 16] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x4c, 0x8b, 0x05, 0xbc, 0x92, 0x3f, 0x07, 0x48, 0x89, 0xd6, 0x89];
/// The script store: hash buckets, bucket count, entries {hash, index, next}; the store (+0x38 slots,
/// +0x40 slot size, +0x60 in-use bitmap; a slot's first qword is the program, 0 when not in memory).
const STORE_BUCKETS: u64 = 0x9DD_7C58;
const STORE_BUCKET_COUNT: u64 = 0x9DD_7C60;
const STORE_ENTRIES: u64 = 0x9DD_7C48;
const STORE: u64 = 0x9DD_7BC8;
const WAIT_MS: u64 = 10_000;
const LOOK_EVERY_MS: u64 = 1000;

/// 0 idle, 1 requested and waiting for the program.
static PHASE: AtomicU8 = AtomicU8::new(0);
static ASKED_AT: AtomicU64 = AtomicU64::new(0);
static LOOKED_AT: AtomicU64 = AtomicU64::new(0);
/// The started copy's thread id, and when its updates were last logged.
static STARTED: AtomicU64 = AtomicU64::new(0);
/// Our copy's thread id, kept (STARTED is cleared after a while).
static OUR_TID: AtomicU64 = AtomicU64::new(0);
static SEEN_AT: AtomicU64 = AtomicU64::new(0);

/// A native call as the handlers read it: arguments, return slot, argument count.
#[repr(C)]
struct Native {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    _rest: [u8; 0x2c],
}

fn go_file() -> std::path::PathBuf {
    crate::root().join("logs").join("manual6-garage-go.txt")
}

fn script_hash(thread: u64) -> u32 {
    peek::<u64>(thread + 0x270).filter(|p| *p != 0).and_then(|p| peek::<u32>(p + 0x10)).unwrap_or(0)
}

fn checked(rva: u64, head: &[u8; 16]) -> Option<u64> {
    let b = base();
    (b != 0 && peek::<[u8; 16]>(b + rva).as_ref() == Some(head)).then_some(b + rva)
}

/// Whether the script's program is in memory (None when the store can't be read).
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
            let program: u64 = peek(slots + idx * size as u64)?;
            return Some(program != 0);
        }
        i = next;
    }
    None
}

/// Calls a native handler as the running script, whose context the game has set.
fn call(at: u64, args: &mut [u64]) -> u64 {
    let mut ret = 0u64;
    let mut ctx = Native { args: args.as_mut_ptr(), ret: &mut ret, argc: args.len() as i32, _rest: [0; 0x2c] };
    // SAFETY: the game's handler, its bytes checked by the caller; a context laid out as the game's.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute(at as usize);
        f(&mut ctx);
    }
    ret
}

fn release() {
    match checked(RELEASE, &RELEASE_HEAD) {
        Some(at) => {
            call(at, &mut [WORLDSHOPS as u64]);
            tracing::info!("garage test: worldshops request dropped");
        }
        None => tracing::warn!("garage test: release code not as expected: request kept"),
    }
}

/// On the main script's turn: the test's steps.
fn step(running: u64, now: u64) {
    let pending = PHASE.load(Relaxed) == 0 && PENDING.load(Relaxed) != 0;
    if !pending && now.saturating_sub(LOOKED_AT.load(Relaxed)) < LOOK_EVERY_MS / 4 { return; }
    LOOKED_AT.store(now, Relaxed);
    let started = STARTED.load(Relaxed);
    if started != 0 && now.saturating_sub(SEEN_AT.load(Relaxed)) >= 1000 {
        SEEN_AT.store(now.max(1), Relaxed);
        tracing::info!(tid = started, loaded = ?loaded(WORLDSHOPS), "garage test: after start");
        if now.saturating_sub(ASKED_AT.load(Relaxed)) > 20_000 { STARTED.store(0, Relaxed); }
    }
    match PHASE.load(Relaxed) {
        0 => {
            if !pending {
                let go = go_file();
                if !go.exists() { return; }
                let _ = std::fs::remove_file(&go);
                PENDING.store(1, Relaxed);
                PENDING_AT.store(now, Relaxed);
                tracing::info!("garage test: asked; waiting for the main script's module");
            }
            if now.saturating_sub(PENDING_AT.load(Relaxed)) > 30_000 {
                PENDING.store(0, Relaxed);
                tracing::warn!("garage test: the main script never came to its module in 30 s: gave up");
                return;
            }
            if SEEN.load(Relaxed) != 0 {
                let (want, here) = (SEEN_MODULE.load(Relaxed), module_of(running));
                if here != want {
                    if now.saturating_sub(MISMATCH_LOGGED_AT.load(Relaxed)) >= 2000 {
                        MISMATCH_LOGGED_AT.store(now, Relaxed);
                        tracing::info!(want = format_args!("{want:#x}"), here = format_args!("{here:#x}"), "garage test: main script is in another module now: waiting");
                    }
                    return;
                }
            }
            PENDING.store(0, Relaxed);
            let watched = (WATCHED.load(Relaxed) != 0).then(|| base() + REQUEST);
            let (Some(req), Some(_), Some(_)) = (watched.or_else(|| checked(REQUEST, &REQUEST_HEAD)), checked(RELEASE, &RELEASE_HEAD), checked(START, &START_HEAD)) else {
                tracing::warn!("garage test: game code not as expected: nothing done");
                return;
            };
            if SEEN.load(Relaxed) == 0 {
                tracing::warn!("garage test: the main script has made no request yet (its arguments are needed): nothing done");
                return;
            }
            // The 2nd argument is a script object of the caller's, gone soon after; the game takes 0 there
            // (0x14192d902). The 3rd is the type the main script's own calls use.
            let (a1, a2) = (0, SEEN_ARG2.load(Relaxed));
            let before = loaded(WORLDSHOPS);
            tracing::info!(?before, arg1 = format_args!("{a1:#x}"), arg2 = format_args!("{a2:#x}"), "garage test: requesting worldshops as the main script");
            OURS.store(1, Relaxed);
            let ret = call(req, &mut [WORLDSHOPS as u64, a1, a2]);
            OURS.store(0, Relaxed);
            tracing::info!(ret, after = ?loaded(WORLDSHOPS), "garage test: worldshops requested");
            ASKED_AT.store(now, Relaxed);
            PHASE.store(1, Relaxed);
        }
        _ => {
            let waited = now.saturating_sub(ASKED_AT.load(Relaxed));
            match loaded(WORLDSHOPS) {
                Some(true) => {
                    PHASE.store(0, Relaxed);
                    let Some(at) = checked(START, &START_HEAD) else { return release() };
                    let saved = START_ARGS.lock().ok().and_then(|s| s.clone());
                    let mut args = [0u64; 4];
                    let kept = KEPT.load(Relaxed);
                    if kept != 0 {
                        let reference = peek::<u64>(kept).unwrap_or(0);
                        let block = if reference != 0 { rooted(reference) } else { 0 };
                        tracing::info!(reference = format_args!("{reference:#x}"), block = format_args!("{block:#x}"), "garage test: arguments from the kept ones");
                        if block == 0 { return release(); }
                        args = [KEPT_W0.load(Relaxed), KEPT_W1.load(Relaxed), block, 1];
                    } else {
                        tracing::warn!("garage test: no worldshops arguments kept (enter a garage first): nothing started");
                        return release();
                    }
                    if let (false, Some((w0, w1, bytes))) = (kept != 0, &saved) {
                        // SAFETY: the game's allocator (the thread frees the data with the game's free); the
                        // copy fills it.
                        let data = unsafe {
                            let alloc: extern "C" fn(u64) -> *mut u8 = std::mem::transmute((base() + ALLOC) as usize);
                            let d = alloc(bytes.len() as u64);
                            if !d.is_null() { std::ptr::copy_nonoverlapping(bytes.as_ptr(), d, bytes.len()); }
                            d as u64
                        };
                        if data == 0 { tracing::warn!("garage test: no memory for the arguments"); return release(); }
                        args = [*w0, *w1, data, bytes.len() as u64];
                    }
                    // SAFETY: the game's start-script function, its bytes checked; arguments laid out as the
                    // game's own (worldshops' as the game gave them last, or none).
                    OURS.store(1, Relaxed);
                    let tid = unsafe {
                        let f: extern "C" fn(u32, *mut [u64; 4]) -> u32 = std::mem::transmute(at as usize);
                        f(WORLDSHOPS, &mut args)
                    };
                    OURS.store(0, Relaxed);
                    STARTED.store(tid as u64, Relaxed);
                    OUR_TID.store(tid as u64, Relaxed);
                    tracing::info!(waited, tid, "garage test: worldshops loaded, started");
                    release();
                }
                None => {
                    PHASE.store(0, Relaxed);
                    tracing::warn!("garage test: script store unreadable");
                    release();
                }
                Some(false) if waited > WAIT_MS => {
                    PHASE.store(0, Relaxed);
                    tracing::warn!(waited, "garage test: worldshops did not load");
                    release();
                }
                Some(false) => {}
            }
        }
    }
}
