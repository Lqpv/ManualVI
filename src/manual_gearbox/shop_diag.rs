//! Test only (the `shop-diag` feature, never in a release): what the garage menu needs to open without a
//! garage visit.
//!
//! On a real visit, the main script requests worldshops with a per-garage object (the request's 2nd
//! argument) and starts it with a reference into that object. Here:
//! - the main script's last native calls before that request go to `logs\manual6-shopdiag-ring{n}.txt`
//!   (where the object came from);
//! - the object and the reference are dumped, and every place in memory holding either is listed in
//!   `logs\manual6-shopdiag-scan{n}.txt` (where the game keeps it, so it can be found after a fresh start);
//! - worldshops' state changes and the car's distance from the garage are logged.
use super::peek;
use super::shop::{running, CAR_AT, MAIN, OUR_TID, WORLDSHOPS};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The main script's last native calls: handler, code offset, argc, 4 arguments, 2 results.
static RING: Mutex<Option<VecDeque<[u64; 9]>>> = Mutex::new(None);
/// The per-garage object of the last worldshops request.
static OBJECT: AtomicU64 = AtomicU64::new(0);
static DUMPS: AtomicU64 = AtomicU64::new(0);
static SCANS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn logs() -> std::path::PathBuf {
    crate::root().join("logs")
}

/// A word as shown: image addresses as `r` + offset.
fn shown(v: u64) -> String {
    let b = super::base();
    if b != 0 && v >= b && v < b + 0xb10_0000 { format!("r{:x}", v - b) } else { format!("{v:x}") }
}

/// `n` words from `at`, with their offsets.
fn words(at: u64, from: i64, n: u64) -> String {
    (0..n).map(|i| {
        let off = from + 8 * i as i64;
        let v = peek::<u64>(at.wrapping_add_signed(off));
        format!("{off:+x}:{}", v.map_or("??".into(), shown))
    }).collect::<Vec<_>>().join(" ")
}

/// Our worldshops copy's native calls after it was given its garage, a line per burst (calls less than 5 ms
/// apart: one turn) in `logs\manual6-shopdiag-trace.txt`: when, how long, how many, the script's call stack
/// at its first call and at its first catalog item, and each calling place with its count and last result.
struct Burst { t0: u64, last: u64, n: u64, items: u64, first: String, item: String, sites: Vec<(u64, u64, u64, u64, u64)> }
static CALLS: Mutex<Option<Burst>> = Mutex::new(None);
static CALLS_UNTIL: AtomicU64 = AtomicU64::new(0);
const ITEM_AT: u64 = 0xfcb0;

fn stack(obj: u64) -> String {
    let (top, floor) = (peek::<u64>(obj + 0x48).unwrap_or(0), peek::<u64>(obj + 0x50).unwrap_or(0));
    let mut out = String::new();
    let mut f = top;
    for _ in 0..48 {
        if f == 0 || f < floor { break; }
        let code = peek::<u64>(f + 8).unwrap_or(0);
        let at = peek::<u64>(f).unwrap_or(0).wrapping_sub(code);
        let _ = write!(out, "{:x}:{:x} ", code >> 20, at);
        f -= 0x38;
    }
    out
}

fn put(text: &str) {
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs().join("manual6-shopdiag-trace.txt")) {
        let _ = f.write_all(text.as_bytes());
    }
}

fn flush(b: &mut Burst) {
    if b.n == 0 { return; }
    let mut text = format!("burst t0={} dur={} n={} items={} first=[{}] item=[{}] sites=", b.t0, b.last - b.t0, b.n, b.items, b.first.trim_end(), b.item.trim_end());
    for (h, at, code, count, res) in &b.sites { let _ = write!(text, "{h:x}@{:x}:{at:x}*{count}={res:x} ", code >> 20); }
    text.push('\n');
    put(&text);
    *b = Burst { t0: 0, last: 0, n: 0, items: 0, first: String::new(), item: String::new(), sites: Vec::new() };
}

fn trace(obj: u64, handler: u32, _args: u64, ret: u64, _argc: u32, retc: u32) {
    let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
    if frame == 0 { return; }
    let code = peek::<u64>(frame + 8).unwrap_or(0);
    let at = peek::<u64>(frame).unwrap_or(0).wrapping_sub(code);
    let res = if ret != 0 && retc > 0 { peek::<u64>(ret).unwrap_or(0) } else { 0 };
    let now = super::ms();
    let Ok(mut guard) = CALLS.lock() else { return };
    let Some(b) = guard.as_mut() else { return };
    if b.n != 0 && now.saturating_sub(b.last) > 5 { flush(b); }
    if b.n == 0 { b.t0 = now; b.first = stack(obj); }
    b.last = now;
    b.n += 1;
    if at == ITEM_AT {
        if b.items == 0 { b.item = stack(obj); }
        b.items += 1;
    }
    match b.sites.iter_mut().find(|s| s.0 == handler as u64 && s.1 == at && s.2 == code) {
        Some(s) => { s.3 += 1; s.4 = res; }
        None => if b.sites.len() < 160 { b.sites.push((handler as u64, at, code, 1, res)); }
    }
}

fn trace_out(target: u64, old: u8, value: u8) {
    if let Ok(mut guard) = CALLS.lock() { if let Some(b) = guard.as_mut() { flush(b); } }
    put(&format!("== machine {target:#x} {old} -> {value} at {}\n", super::ms()));
}

/// After any native call: the main script's go to the ring.
pub(crate) fn native(handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    if handler == 0x3C0_9D00 && args != 0 {
        if let (Some(a0), Some(a1)) = (peek::<u64>(args), peek::<u64>(args + 8)) { super::kits::test_with(a0, a1); super::kits::stress_with(a0, a1); }
    }
    let (hash, tid, obj) = running();
    if hash == WORLDSHOPS { super::susp::test::native(obj, handler, args, ret, argc, retc); }
    if hash == WORLDSHOPS {
        if tid != 0 && tid as u64 == OUR_TID.load(Relaxed) && super::ms() < CALLS_UNTIL.load(Relaxed) { trace(obj, handler, args, ret, argc, retc); }
        if handler == 0x3E8_C660 && SEAT.load(Relaxed) != 0 && ret != 0 && retc > 0 {
            let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
            let at = if frame != 0 { peek::<u64>(frame).unwrap_or(0).wrapping_sub(peek::<u64>(frame + 8).unwrap_or(0)) } else { 0 };
            if (at == 0x3_CF90 || at == 0x3_D10D) && peek::<u64>(ret) == Some(0) {
                // SAFETY: the native's answer slot, the interpreter's, right after the call.
                unsafe { *(ret as *mut u64) = 1; }
                if SEAT_LINES.fetch_add(1, Relaxed) < 5 { tracing::info!(at = format_args!("{at:x}"), "shop diag: worldshops told the player is in a car"); }
            }
        }
        // Every change of a vehicle's parts, by any script, written at once (so a crash loses none).
        if matches!(handler, 0x4A7_E390 | 0x4A8_CF40 | 0x4A8_C600 | 0x4A8_4430 | 0x4A7_E950 | 0x4A9_3DF0) {
            use std::io::Write as _;
            let a: [u64; 4] = core::array::from_fn(|i| if args != 0 && (i as u32) < argc { peek::<u64>(args + 8 * i as u64).unwrap_or(0) } else { 0 });
            let what = match handler { 0x4A7_E390 => "add", 0x4A8_CF40 => "remove", 0x4A8_C600 => "preload", 0x4A8_4430 => "list", 0x4A7_E950 => "preset", _ => "modkit" };
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs().join("manual6-modcalls.txt")) {
                let _ = writeln!(f, "{} {tid} {what} {:x} {:x} {:x} {:x}", super::ms(), a[0], a[1], a[2], a[3]);
            }
        }
        if tid != 0 && tid as u64 == OUR_TID.load(Relaxed) && CALLLOG.load(Relaxed) != 0 { calllog(obj, handler, args, ret, argc, retc); }
        // Our copy's event pump: who calls it (the frames back from the call).
        if handler == 0x29C_C170 && tid != 0 && tid as u64 == OUR_TID.load(Relaxed) && PUMP_LINES.fetch_add(1, Relaxed) < 6 {
            let top = peek::<u64>(obj + 0x48).unwrap_or(0);
            let chain: Vec<String> = (0..14u64).filter_map(|i| {
                let f = top.checked_sub(0x38 * i)?;
                let (pc, code) = (peek::<u64>(f)?, peek::<u64>(f + 8)?);
                Some(format!("{:x}:{:x}/{:x}", code >> 20, pc.wrapping_sub(code), peek::<u64>(f + 0x18).unwrap_or(0) & 0xffff))
            }).collect();
            tracing::info!(chain = %chain.join(" "), natives = %machine_callers(), "shop diag: pump called from");
        }
        // Our copy at its car stage (just given its garage): every call, for a moment.
        if tid != 0 && tid as u64 == OUR_TID.load(Relaxed) && super::ms() < STAGE_UNTIL.load(Relaxed) && STAGE_LINES.fetch_add(1, Relaxed) < 500 {
            let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
            let (at, code) = if frame != 0 { (peek::<u64>(frame).unwrap_or(0), peek::<u64>(frame + 8).unwrap_or(0)) } else { (0, 0) };
            let arg = |i: u64| if args != 0 && (i as u32) < argc { peek::<u64>(args + 8 * i).unwrap_or(0) } else { 0 };
            let res = if ret != 0 && retc > 0 { peek::<u64>(ret).unwrap_or(0) } else { 0 };
            tracing::info!(handler = format_args!("{handler:x}"), at = format_args!("{:x}", at.wrapping_sub(code)), code = format_args!("{:x}", code >> 20),
                args = format_args!("{},{},{},{}", shown(arg(0)), shown(arg(1)), shown(arg(2)), shown(arg(3))), ret = %shown(res), "shop diag: car stage call");
        }
        // Camera natives, without the per-frame ones (the menu's data reads, the text ones).
        let camera = ((0x3CC_0000..0x3CE_0000).contains(&handler) && !(0x3CD_4B00..0x3CD_5400).contains(&handler)
            && !(0x3CD_A000..0x3CD_B000).contains(&handler) && handler != 0x3CC_F7C0 && handler != 0x3CD_46A0)
            || handler == 0x3C0_9D00 || handler == 0x3C0_A7B0
            // The drive-in scene's: tasks and their checks, the car's placing.
            || handler == 0x4A9_5DE0 || handler == 0x4A9_6F40 || handler == 0x44B_F470 || handler == 0x4BC_FBB0 || handler == 0x3C1_35B0;
        if (0x3CD_4B00..0x3CD_5400).contains(&handler) && super::ms() < SHOP_LOG_UNTIL.load(Relaxed) + 60_000 && RIG_LINES.fetch_add(1, Relaxed) < 400 {
            let blocks: Vec<String> = (0..argc.min(6) as u64).filter_map(|i| {
                let p = peek::<u64>(args + 8 * i)?;
                let v = peek::<[f32; 12]>(p)?;
                Some(format!("a{i}:{v:?}"))
            }).collect();
            tracing::info!(handler = format_args!("{handler:x}"), blocks = %blocks.join(" "), "shop diag: rig blocks after");
        }
        if camera && super::ms() < SHOP_LOG_UNTIL.load(Relaxed) + 240_000 && SHOP_LINES.fetch_add(1, Relaxed) < 40000 {
            let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
            let at = if frame != 0 { peek::<u64>(frame).unwrap_or(0).wrapping_sub(peek::<u64>(frame + 8).unwrap_or(0)) } else { 0 };
            let arg = |i: u64| if args != 0 && (i as u32) < argc { peek::<u64>(args + 8 * i).unwrap_or(0) } else { 0 };
            let res = |i: u64| if ret != 0 && (i as u32) < retc { peek::<u64>(ret + 8 * i).unwrap_or(0) } else { 0 };
            tracing::info!(obj = format_args!("{obj:x}"), handler = format_args!("{handler:x}"), at = format_args!("{at:x}"),
                args = format_args!("{},{},{},{}", shown(arg(0)), shown(arg(1)), shown(arg(2)), shown(arg(3))),
                code = format_args!("{:x}", if frame != 0 { peek::<u64>(frame + 8).unwrap_or(0) } else { 0 }), ret = format_args!("{},{}", shown(res(0)), shown(res(1))), "shop diag: worldshops call");
        }
        return;
    }
    if hash != MAIN { return; }
    let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
    let at = if frame != 0 { peek::<u64>(frame).unwrap_or(0).wrapping_sub(peek::<u64>(frame + 8).unwrap_or(0)) } else { 0 };
    let code_base = if frame != 0 { peek::<u64>(frame + 8).unwrap_or(0) } else { 0 };
    if code_base != 0 && BASES_SAID.lock().map(|mut s| s.insert(code_base)).unwrap_or(false) {
        tracing::info!(code = format_args!("{code_base:x}"), at = format_args!("{at:x}"), handler = format_args!("{handler:x}"), "shop diag: main script code part");
    }
    let arg = |i: u64| if args != 0 && (i as u32) < argc { peek::<u64>(args + 8 * i).unwrap_or(0) } else { 0 };
    let res = |i: u64| if ret != 0 && (i as u32) < retc { peek::<u64>(ret + 8 * i).unwrap_or(0) } else { 0 };
    let e = [handler as u64, at, argc as u64, arg(0), arg(1), arg(2), arg(3), res(0), res(1)];
    // Armed: the main script's next zone event (group 0, 0xe175c7f3) becomes "entered" this zone.
    if handler == 0x29C_C370 && e[3] >> 32 == 0xE175_C7F3 && e[5] > 0x10000 && e[6] >= 12 {
        let z = ZONE_SPOOF.swap(0, Relaxed);
        if z != 0 {
            // SAFETY: the call's data buffer (12 bytes asked) and result slot, just written.
            unsafe {
                *(e[5] as *mut [u32; 3]) = [z as u32, (z >> 32) as u32, 1];
                if ret != 0 && retc > 0 { *(ret as *mut u64) = 0; }
            }
            tracing::info!(zone = format_args!("{:x}", z as u32), "shop diag: main script zone event given");
        }
    }
    // The main script letting go of the place we told it of: what it did before, written out.
    if handler == 0x4A8_05D0 && e[3] as u32 as u64 == POSTED.load(Relaxed) && POSTED.load(Relaxed) != 0 {
        POSTED.store(0, Relaxed);
        let copy: Vec<[u64; 9]> = RING.lock().ok().and_then(|q| q.as_ref().map(|q| q.iter().copied().collect())).unwrap_or_default();
        let mut out = String::new();
        for e in copy.iter().chain(std::iter::once(&e)) {
            let _ = writeln!(out, "{:x} @{:x} n{} {},{},{},{} = {},{}", e[0], e[1], e[2], shown(e[3]), shown(e[4]), shown(e[5]), shown(e[6]), shown(e[7]), shown(e[8]));
        }
        let _ = std::fs::write(logs().join("manual6-shopdiag-drop.txt"), out);
        tracing::info!("shop diag: main script let our place go (written)");
    }
    // The main script meeting a new place (any): what it did before, written out (a few times).
    if handler == 0x4A8_8F70 && at == 0x1D_412D && SEEN_DUMPS.fetch_add(1, Relaxed) < 4 {
        let copy: Vec<[u64; 9]> = RING.lock().ok().and_then(|q| q.as_ref().map(|q| q.iter().copied().collect())).unwrap_or_default();
        let mut out = String::new();
        for e in copy.iter().chain(std::iter::once(&e)) {
            let _ = writeln!(out, "{:x} @{:x} n{} {},{},{},{} = {},{}", e[0], e[1], e[2], shown(e[3]), shown(e[4]), shown(e[5]), shown(e[6]), shown(e[7]), shown(e[8]));
        }
        let n = SEEN_DUMPS.load(Relaxed);
        let _ = std::fs::write(logs().join(format!("manual6-shopdiag-seen{n}.txt")), out);
        tracing::info!(place = %shown(e[3]), n, "shop diag: main script met a place");
    }
    // The player and their car (the main script asks for them), and while told: their place is the given one.
    if (handler == 0x450_4480 || handler == 0x450_0980) && e[7] != 0 {
        let i = usize::from(handler == 0x450_0980);
        WHO[i].store(e[7], Relaxed);
        WHO_HI[i].store(e[8], Relaxed);
    }
    if handler == 0x3C0_9D00 && super::ms() < NEAR_UNTIL.load(Relaxed) && ret != 0 && retc >= 2
        && (0..2).any(|i| e[3] == WHO[i].load(Relaxed) && e[4] == WHO_HI[i].load(Relaxed)) {
        // SAFETY: the call's result slots (two asked), just written.
        unsafe {
            *(ret as *mut u64) = NEAR_AT.load(Relaxed);
            *((ret + 8) as *mut u64) = NEAR_Z.load(Relaxed);
        }
        if NEAR_LINES.fetch_add(1, Relaxed) < 20 { tracing::info!(at = format_args!("{at:x}"), "shop diag: main script place answer changed"); }
    }
    // Guarded place: the engine's type-2 event for it (seen by the main script's event handler as "not valid")
    // does not reach its state machine (it would tear the place down).
    if handler == 0x4A8_8F70 && at == 0x2E_70F0 && ret != 0 && retc > 0 && GUARD.load(Relaxed) != 0
        && e[3] & 0xffff_ffff == GUARD.load(Relaxed) && (e[3] >> 32) & 0xff == 2 {
        // SAFETY: the call's result slot, just written.
        unsafe { *(ret as *mut u64) = 0; }
        if GUARD_LINES.fetch_add(1, Relaxed) < 5 { tracing::info!(arg = format_args!("{:x}", e[3]), "shop diag: type-2 event for our place dropped"); }
    }
    approach(handler, at, args, argc, &e);
    if let Ok(mut q) = RING.lock() {
        let q = q.get_or_insert_with(VecDeque::new);
        if q.len() >= 8000 { q.pop_front(); }
        q.push_back(e);
    }
}

/// The main script's request (its arguments): worldshops' per-garage object.
pub(crate) fn request(args: u64) {
    let (a0, a1, a2) = (peek::<u64>(args).unwrap_or(0), peek::<u64>(args + 8).unwrap_or(0), peek::<u64>(args + 16).unwrap_or(0));
    if a0 as u32 != WORLDSHOPS { return; }
    OBJECT.store(a1, Relaxed);
    // The garage's location: the last one the main script checked before asking (0x4a83660).
    if let Some(e) = RING.lock().ok().and_then(|q| q.as_ref().and_then(|q| q.iter().rev().find(|e| e[0] == 0x4A8_3660).copied())) {
        LOCATION.store(e[3] as u32 as u64, Relaxed);
        tracing::info!(location = format_args!("{:x}", e[3] as u32), "shop diag: garage location");
    }
    tracing::info!(object = format_args!("{a1:#x}"), arg2 = format_args!("{a2:#x}"), words = %words(a1, -0x20, 0x34), "shop diag: worldshops requested with this object");
    let n = DUMPS.fetch_add(1, Relaxed);
    if n >= 3 { return; }
    let copy: Vec<[u64; 9]> = RING.lock().ok().and_then(|q| q.as_ref().map(|q| q.iter().copied().collect())).unwrap_or_default();
    let mut text = format!("object {a1:x}\n");
    for e in copy {
        let mark = if e[3..].contains(&a1) { "  <== object" } else { "" };
        let _ = writeln!(text, "{:x} @{:x} n{} {},{},{},{} = {},{}{mark}", e[0], e[1], e[2], shown(e[3]), shown(e[4]), shown(e[5]), shown(e[6]), shown(e[7]), shown(e[8]));
    }
    let _ = std::fs::write(logs().join(format!("manual6-shopdiag-ring{n}.txt")), text);
}

/// The game's own worldshops start: its arguments, and where the game keeps them.
pub(crate) fn init(w0: u64, w1: u64, data: u64, reference: u64) {
    let object = OBJECT.load(Relaxed);
    tracing::info!(
        w0 = format_args!("{w0:#x}"), w1 = format_args!("{w1:#x}"), data = format_args!("{data:#x}"),
        reference = format_args!("{reference:#x}"), object = format_args!("{object:#x}"),
        into = format_args!("{:#x}", reference.wrapping_sub(object)),
        around = %words(reference, -0x40, 0x20), "shop diag: worldshops started by the game"
    );
    // The memory scan was done (the object is made on approach, not kept): not again.
    if SCANS.fetch_add(1, Relaxed) < 100 { return; }
    let n = SCANS.load(Relaxed);
    let mut head = format!("w0 {w0:x} w1 {w1:x} data {data:x} reference {reference:x} object {object:x} base {:x}\n", super::base());
    let _ = writeln!(head, "object words: {}", words(object, -0x20, 0x40));
    let _ = writeln!(head, "reference words: {}", words(reference, -0x40, 0x20));
    // The object's pointer fields, one level down.
    for i in 0..0x30u64 {
        let v = peek::<u64>(object + 8 * i).unwrap_or(0);
        if v > 0x1_0000 && v < 0x7fff_0000_0000 && v & 7 == 0 && peek::<u64>(v).is_some() {
            let _ = writeln!(head, "object +{:x} -> {v:x}: {}", 8 * i, words(v, -0x10, 0x14));
        }
    }
    let values = vec![object, reference];
    std::thread::spawn(move || {
        let text = scan(&values, head);
        let _ = std::fs::write(logs().join(format!("manual6-shopdiag-scan{n}.txt")), text);
        tracing::info!(n, "shop diag: memory scanned");
    });
}

/// Every writable place in memory holding one of `values` (8-aligned), with what is around it.
fn scan(values: &[u64], mut out: String) -> String {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let started = std::time::Instant::now();
    let mut buf = vec![0u8; 1 << 20];
    let own = (buf.as_ptr() as u64, buf.len() as u64);
    let (mut at, mut hits, mut bytes) = (0x1_0000u64, 0usize, 0u64);
    while at < 0x7fff_ffff_0000 && hits < 400 {
        // SAFETY: a query about our own address space into a zeroed struct of its type.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut m, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 { break; }
        let (base, size) = (m.BaseAddress as u64, m.RegionSize as u64);
        if size == 0 { break; }
        at = base + size;
        // Committed, not a guard page, writable (read-write, write-copy, and their execute forms).
        if m.State != 0x1000 || m.Protect & 0x100 != 0 || m.Protect & 0xCC == 0 { continue; }
        let mut off = 0;
        while off < size {
            let n = (size - off).min(buf.len() as u64) as usize;
            let mut got = 0usize;
            // SAFETY: into our own buffer, at most its size; a failed read is skipped.
            let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), (base + off) as *const _, buf.as_mut_ptr().cast(), n, &mut got) };
            if ok != 0 {
                bytes += got as u64;
                for (i, w) in buf[..got].chunks_exact(8).enumerate() {
                    let v = u64::from_le_bytes(w.try_into().unwrap_or_default());
                    let Some(which) = values.iter().position(|x| *x == v) else { continue };
                    let place = base + off + 8 * i as u64;
                    if place >= own.0 && place < own.0 + own.1 { continue; }
                    hits += 1;
                    let kind = match m.Type { 0x100_0000 => "image", 0x4_0000 => "mapped", _ => "private" };
                    let _ = writeln!(out, "hit {} at {place:x} ({kind} region {base:x}+{size:x} alloc {:x} prot {:x}): {}",
                        ["object", "reference"][which], m.AllocationBase as u64, m.Protect, words(place, -0x40, 0x10));
                }
            }
            off += n as u64;
        }
    }
    let _ = writeln!(out, "scanned {} MB in {:?}, {hits} hits", bytes >> 20, started.elapsed());
    out
}

fn car_distance(spot: [f32; 3]) -> f32 {
    let car: [f32; 3] = core::array::from_fn(|i| f32::from_bits(CAR_AT[i].load(Relaxed) as u32));
    if car[0] == 0.0 { return -1.0; }
    ((car[0] - spot[0]).powi(2) + (car[1] - spot[1]).powi(2)).sqrt()
}

/// Our copy started: its calls are traced until it is given its garage.
pub(crate) fn started() {
    let _ = std::fs::remove_file(logs().join("manual6-shopdiag-trace.txt"));
    if let Ok(mut b) = CALLS.lock() { *b = Some(Burst { t0: 0, last: 0, n: 0, items: 0, first: String::new(), item: String::new(), sites: Vec::new() }); }
    put(&format!("== started at {}\n", super::ms()));
    CALLS_UNTIL.store(super::ms() + 60_000, Relaxed);
}

/// Our copy given the garage: how far the car is.
pub(crate) fn given(spot: [f32; 3]) {
    let _ = std::fs::remove_file(logs().join("manual6-shopcalls.txt"));
    if let Ok(mut c) = CALLSEEN.lock() { c.0.clear(); c.1.clear(); c.2.clear(); c.2.push_str(&format!("== given at {}\n", super::ms())); }
    CALLLOG.store(1, Relaxed);
    SHOP_LOG_UNTIL.store(super::ms() + 30_000, Relaxed);
    STAGE_LINES.store(0, Relaxed);
    PUMP_LINES.store(0, Relaxed);
    STAGE_UNTIL.store(super::ms() + 1_200, Relaxed);
    // The trace stops here: the menu's making is timed without it.
    CALLS_UNTIL.store(0, Relaxed);
    if let Ok(mut guard) = CALLS.lock() { if let Some(b) = guard.as_mut() { flush(b); } }
    put(&format!("== given at {}\n", super::ms()));
    tracing::info!(distance = car_distance(spot), "shop diag: garage given at this distance");
}

/// A worldshops state machine's state written.
pub(crate) fn state(ours: bool, tid: u32, target: u64, old: u8, value: u8) {
    tracing::info!(ours, tid, machine = format_args!("{target:#x}"), old, value, "shop diag: state");
    if ours && super::ms() < CALLS_UNTIL.load(Relaxed) { trace_out(target, old, value); }
}

/// The garage's location number (as the location natives take it, low 32 bits), once a visit showed it.
static LOCATION: AtomicU64 = AtomicU64::new(0);
static EVENT_LINES: AtomicU64 = AtomicU64::new(0);
static LOCATION_LINES: AtomicU64 = AtomicU64::new(0);
static DISTANCE_AT: AtomicU64 = AtomicU64::new(0);
static NEAR: AtomicU64 = AtomicU64::new(0);

/// On the way to the garage (after a first visit): the main script's events with their data, its calls
/// about the garage's location, and every 2 s how far the car is.
fn approach(handler: u32, at: u64, args: u64, argc: u32, e: &[u64; 9]) {
    let location = LOCATION.load(Relaxed);
    let now = super::ms();
    if now.saturating_sub(DISTANCE_AT.load(Relaxed)) >= 1000 {
        DISTANCE_AT.store(now, Relaxed);
        let s = super::shop::spot_now();
        if let (Some(car), true) = (super::shop::car_now(), s[0] != 0.0) {
            let d = ((car[0] - s[0]).powi(2) + (car[1] - s[1]).powi(2)).sqrt();
            NEAR.store(u64::from(d < 800.0), Relaxed);
            tracing::info!(distance = d, x = car[0], y = car[1], z = car[2], "shop diag: car from the garage");
        }
    }
    // Only near the garage (the saved one): the main script reads many events everywhere.
    if NEAR.load(Relaxed) == 0 && TRACE.load(Relaxed) == 0 { return; }
    if handler == 0x29C_C370 && argc >= 4 {
        if EVENT_LINES.fetch_add(1, Relaxed) >= 40_000 { return; }
        let size = e[6].min(0x40);
        let data = if e[5] > 0x10000 {
            (0..size.div_ceil(8)).map(|i| format!("{:016x}", peek::<u64>(e[5] + 8 * i).unwrap_or(0))).collect::<Vec<_>>().join(" ")
        } else { String::new() };
        tracing::info!(at = format_args!("{at:x}"), event = format_args!("{:x}", e[3] >> 32), index = e[4] as u32, size = e[6], found = e[7], data = %data, "shop diag: main script event");
        return;
    }
    let _ = args;
    // The location natives (0x4a8...: any location, the number changes each game), and its own.
    let ours = (0x4A8_0000..0x4AA_0000).contains(&handler) || location != 0 && (0..4).any(|i| (i as u32) < argc && e[3 + i] as u32 as u64 == location);
    if ours && LOCATION_LINES.fetch_add(1, Relaxed) < 40_000 {
        tracing::info!(handler = format_args!("{handler:x}"), at = format_args!("{at:x}"),
            args = format_args!("{},{},{},{}", shown(e[3]), shown(e[4]), shown(e[5]), shown(e[6])),
            ret = format_args!("{},{}", shown(e[7]), shown(e[8])), code = format_args!("{:x}", peek::<u64>(peek::<u64>(running().2 + 0x48).unwrap_or(0) + 8).unwrap_or(0)), "shop diag: garage location call");
    }
}

/// A location's guid as the game reads it (an aligned 16-byte load).
#[repr(C, align(16))]
struct Guid([u8; 16]);
static PIN_LOOKED: AtomicU64 = AtomicU64::new(0);
/// The location natives' lock, its take and give, and "keep this location" (guid, on / off): what a
/// location's state 2 does (0x173cde0).
const LOCATION_LOCK: u64 = 0xAAD_44E0;
const LOCK: u64 = 0x4B40;
const LOCK_HEAD: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
const UNLOCK: u64 = 0x4D9_DAB0;
const UNLOCK_HEAD: [u8; 8] = [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a];
const KEEP: u64 = 0x5CE_D5E0;
const KEEP_HEAD: [u8; 8] = [0x56, 0x53, 0x48, 0x83, 0xec, 0x58, 0xc5, 0xf8];

/// On the main script's turn: `logs\manual6-pin.txt` ("<guid as 32 hex digits, as in memory> <1 keep | 0 let go>")
/// asks the game to keep that location (taken once, the file removed).
pub(crate) fn main_turn() {
    calllog_flush();
    let now = super::ms();
    if now.saturating_sub(PIN_LOOKED.load(Relaxed)) < 1000 { return; }
    PIN_LOOKED.store(now, Relaxed);
    // Once: where the main script's code is (read from outside, by the tools).
    if MAIN_CODE_SAID.swap(1, Relaxed) == 0 {
        let (_, _, obj) = running();
        let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
        let code = if frame != 0 { peek::<u64>(frame + 8).unwrap_or(0) } else { 0 };
        tracing::info!(code = format_args!("{code:x}"), obj = format_args!("{obj:x}"), "shop diag: main script code");
        if code == 0 { MAIN_CODE_SAID.store(0, Relaxed); }
    }
    let file = logs().join("manual6-pin.txt");
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let _ = std::fs::remove_file(&file);
    // The menu's garage row, without the menu: "open" and "cancel".
    if text.trim() == "open" { tracing::info!(status = super::shop::status(), "shop diag: open asked by file"); return super::shop::open(); }
    if let Some(rest) = text.trim().strip_prefix("hide ") { return hide(rest); }
    if text.trim() == "show" { return show(); }
    if text.trim() == "dump" { return dump_mods(); }
    // The liveries' masks: "mask 0|1" (the looks pointed at their masks or not, and where they stand), "watch <address>"
    // (who reads those eight bytes; 0 ends it), "watched" (what fired), "poke <address> <value>" (eight bytes written).
    if let Some(v) = text.trim().strip_prefix("mask ") { return super::livery::test_patch(v.trim() != "0"); }
    if let Some(v) = text.trim().strip_prefix("watch ") { return crate::watch::set(usize::from_str_radix(v.trim(), 16).unwrap_or(0)); }
    if text.trim() == "watched" { return crate::watch::report(); }
    if let Some(rest) = text.trim().strip_prefix("poke ") {
        let v: Vec<u64> = rest.split_whitespace().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        if v.len() == 2 && super::pointer_ok(v[0]) {
            let was = super::peek::<u64>(v[0]);
            // SAFETY: a test's own write into data it found, eight bytes.
            unsafe { (v[0] as *mut u64).write_unaligned(v[1]) };
            tracing::info!(at = format_args!("{:#x}", v[0]), was = format_args!("{:x}", was.unwrap_or(0)), now = format_args!("{:x}", v[1]), "shop diag: poked");
        }
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("anycar") {
        super::free::set_any_car(rest.trim() != "0");
        tracing::info!(on = rest.trim() != "0", "shop diag: any car switched");
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("gfree") {
        super::free::set_on(rest.trim() != "0");
        tracing::info!(on = rest.trim() != "0", "shop diag: free garage switched");
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("free") {
        super::susp::test::FREE.store(rest.trim().parse().unwrap_or(1), std::sync::atomic::Ordering::Relaxed);
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("wakes") {
        super::susp::test::WAKES.store(rest.trim().parse().unwrap_or(1), std::sync::atomic::Ordering::Relaxed);
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("ask ") {
        super::susp::test::ASK.store(rest.trim().parse().unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("setter") {
        super::susp::test::SETTER.store(rest.trim().parse().unwrap_or(1), std::sync::atomic::Ordering::Relaxed);
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("height ") {
        let mut v = rest.split_whitespace().map(|x| x.parse::<i32>().unwrap_or(0));
        return super::susp::test::height(v.next().unwrap_or(0), v.next().unwrap_or(0));
    }
    for (word, camber) in [("camber ", true), ("space ", false)] {
        if let Some(rest) = text.trim().strip_prefix(word) {
            let mut v = rest.split_whitespace().map(|x| x.parse::<i32>().unwrap_or(0));
            return super::susp::test::wheels(camber, v.next().unwrap_or(0), v.next().unwrap_or(0));
        }
    }
    if let Some(rest) = text.trim().strip_prefix("natlog") { return super::susp::test::natlog(rest.trim() != "0"); }
    if let Some(rest) = text.trim().strip_prefix("textlog") { return super::susp::test::log(rest.trim() != "0"); }
    if let Some(rest) = text.trim().strip_prefix("wantkit ") {
        let kit = u32::from_str_radix(rest.trim(), 16).unwrap_or(0);
        super::kits::WANT_KIT.store(kit, Relaxed);
        tracing::info!(kit = format_args!("{kit:08x}"), "shop diag: the tests take only a vehicle with this kit");
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("skey ") {
        return skey(rest);
    }
    if let Some(rest) = text.trim().strip_prefix("wkey ") {
        return wkey(rest);
    }
    if let Some(rest) = text.trim().strip_prefix("key ") {
        return key(rest);
    }
    if let Some(rest) = text.trim().strip_prefix("findveh ") {
        let w: Vec<&str> = rest.split_whitespace().collect();
        let model = w.first().and_then(|x| u64::from_str_radix(x, 16).ok()).unwrap_or(0);
        let radius = w.get(1).and_then(|x| x.parse().ok()).unwrap_or(150.0);
        let flags = w.get(2).and_then(|x| x.parse().ok()).unwrap_or(70);
        if model != 0 { super::kits::find_model(model, radius, flags); }
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("stress ") {
        let mut w = rest.split_whitespace();
        let ms = w.next().and_then(|x| x.parse().ok()).unwrap_or(400);
        return super::kits::stress(ms, w.filter_map(|x| u32::from_str_radix(x, 16).ok()).collect());
    }
    if let Some(rest) = text.trim().strip_prefix("drifttest") {
        let h: Vec<u64> = rest.split_whitespace().filter(|w| w.len() > 8).filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        if let Some(k) = rest.split_whitespace().filter(|w| w.len() == 8).find_map(|w| u32::from_str_radix(w, 16).ok()) { super::kits::test_mod(k); }
        if h.len() == 2 { return super::kits::drift_test(rest.contains("seat"), !rest.contains("look"), Some([h[0], h[1]])); }
        return super::kits::drift_test_soon(rest.contains("seat"), !rest.contains("look"));
    }
    if let Some(rest) = text.trim().strip_prefix("kit ") {
        if let Ok(k) = u32::from_str_radix(rest.trim(), 16) { super::kits::test(k); }
        return;
    }
    if text.trim() == "tokens" { std::thread::spawn(tokens); return; }
    if let Some(rest) = text.trim().strip_prefix("scan ") {
        let pat: Vec<u8> = rest.split_whitespace().filter_map(|w| u8::from_str_radix(w, 16).ok()).collect();
        if pat.len() >= 3 { std::thread::spawn(move || scan_mem(&pat)); }
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("mem ") {
        let v: Vec<u64> = rest.split_whitespace().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        if v.len() == 2 { mem_out(v[0], v[1]); }
        return;
    }
    if let Some(rest) = text.trim().strip_prefix("mark") {
        if let Ok(mut c) = CALLSEEN.lock() { c.0.clear(); c.1.clear(); c.2.push_str(&format!("== mark {} at {}\n", rest.trim(), super::ms())); }
        CALLLOG.store(1, Relaxed);
        tracing::info!(text = rest.trim(), "shop diag: mark");
        return;
    }
    if text.trim() == "cancel" { tracing::info!(status = super::shop::status(), "shop diag: cancel asked by file"); return super::shop::cancel(); }
    if let Some(v) = text.trim().strip_prefix("cam ") {
        let mode = v.trim().parse::<u8>().unwrap_or(0);
        super::shop::VIEW_MODE.store(mode, Relaxed);
        tracing::info!(mode, "shop diag: view mode");
        return;
    }
    if let Some(v) = text.trim().strip_prefix("widen ") {
        super::kits::test_on(v.trim() != "0");
        tracing::info!(on = v.trim(), "shop diag: all styles");
        return;
    }
    if text.trim_start().starts_with("call") { return call_native(&text); }
    if text.trim_start().starts_with("post") { return post_created(&text); }
    if text.trim_start().starts_with("volume") { return make_volume(&text); }
    if let Some(v) = text.trim().strip_prefix("seat ") { SEAT.store(u64::from(v.trim() == "1"), Relaxed); tracing::info!(on = v.trim(), "shop diag: seat"); return; }
    if text.trim_start().starts_with("shoplog") {
        SHOP_LINES.store(0, Relaxed);
        SHOP_LOG_UNTIL.store(now + 40_000, Relaxed);
        tracing::info!("shop diag: worldshops calls logged again");
        return;
    }
    if let Some(rest) = text.trim_start().strip_prefix("guard") {
        let h = u64::from_str_radix(rest.trim(), 16).unwrap_or(0);
        GUARD.store(h, Relaxed);
        tracing::info!(handle = format_args!("{h:x}"), "shop diag: place guarded from type-2 events");
        return;
    }
    if let Some(rest) = text.trim_start().strip_prefix("near") {
        let v: Vec<f32> = rest.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        if v.len() >= 4 {
            NEAR_AT.store(u64::from(v[1].to_bits()) | u64::from(v[2].to_bits()) << 32, Relaxed);
            NEAR_Z.store(u64::from(v[3].to_bits()), Relaxed);
            NEAR_UNTIL.store(now + (v[0] * 1000.0) as u64, Relaxed);
            tracing::info!(secs = v[0], x = v[1], y = v[2], z = v[3], "shop diag: main script told the player is there");
        }
        return;
    }
    if text.trim_start().starts_with("ring") {
        let copy: Vec<[u64; 9]> = RING.lock().ok().and_then(|q| q.as_ref().map(|q| q.iter().copied().collect())).unwrap_or_default();
        let mut out = String::new();
        for e in copy {
            let _ = writeln!(out, "{:x} @{:x} n{} {},{},{},{} = {},{}", e[0], e[1], e[2], shown(e[3]), shown(e[4]), shown(e[5]), shown(e[6]), shown(e[7]), shown(e[8]));
        }
        let _ = std::fs::write(logs().join("manual6-shopdiag-ringnow.txt"), out);
        tracing::info!("shop diag: ring written");
        return;
    }
    if let Some(v) = text.trim_start().strip_prefix("trace") {
        TRACE.store(u64::from(v.trim() != "0"), Relaxed);
        tracing::info!(on = v.trim() != "0", "shop diag: trace");
        return;
    }
    if let Some(rest) = text.trim_start().strip_prefix("zone") {
        let v: Vec<u32> = rest.split_whitespace().filter_map(|w| u32::from_str_radix(w, 16).ok()).collect();
        if v.len() >= 2 {
            ZONE_SPOOF.store(v[0] as u64 | (v[1] as u64) << 32, Relaxed);
            tracing::info!(zone = format_args!("{:x}", v[0]), second = format_args!("{:x}", v[1]), "shop diag: main script zone event armed");
        }
        return;
    }
    let mut words = text.split_whitespace();
    let hex = words.next().unwrap_or("");
    let keep = words.next().map_or(1u32, |w| u32::from(w != "0"));
    let mut guid = Guid([0; 16]);
    if hex.len() != 32 || (0..16).any(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map(|b| guid.0[i] = b).is_err()) {
        tracing::warn!(text = %text.trim(), "shop diag: pin file not understood");
        return;
    }
    let b = super::base();
    let head = |at: u64, want: &[u8; 8]| peek::<[u8; 8]>(b + at).as_ref() == Some(want);
    if b == 0 || !head(LOCK, &LOCK_HEAD) || !head(UNLOCK, &UNLOCK_HEAD) || !head(KEEP, &KEEP_HEAD) {
        tracing::warn!("shop diag: pin code not as expected: nothing done");
        return;
    }
    // SAFETY: the game's own functions, their first bytes checked, called as the location natives do, on
    // the main script's turn (its context in place), with the natives' lock held.
    unsafe {
        let lock: extern "C" fn(u64) = std::mem::transmute((b + LOCK) as usize);
        let unlock: extern "C" fn(u64) = std::mem::transmute((b + UNLOCK) as usize);
        let keep_fn: extern "C" fn(*const Guid, u32) = std::mem::transmute((b + KEEP) as usize);
        lock(b + LOCATION_LOCK);
        keep_fn(&guid, keep);
        unlock(b + LOCATION_LOCK);
    }
    tracing::info!(guid = hex, keep, "shop diag: location keep asked");
}

/// A native context as the handlers read it.
#[repr(C)]
struct Native {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    _rest: [u8; 0x2c],
}

/// `call <handler RVA> <args in hex...>`: one of the location natives (0x4a80000..0x4ab0000), on the main
/// script's turn; its results are logged.
fn call_native(text: &str) {
    let mut words = text.split_whitespace().skip(1);
    let rva = words.next().and_then(|w| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok()).unwrap_or(0);
    // "out": a slot of ours the native writes into (logged after).
    let mut out = [0u64; 4];
    let out_at = out.as_mut_ptr() as u64;
    let mut args: Vec<u64> = words.filter_map(|w| if w == "out" { Some(out_at) } else { u64::from_str_radix(w.trim_start_matches("0x"), 16).ok() }).collect();
    let b = super::base();
    if b == 0 || !(0x29C_0000..0x4C0_0000).contains(&rva) || peek::<[u8; 2]>(b + rva).is_none() {
        tracing::warn!(text = %text.trim(), "shop diag: call refused");
        return;
    }
    args.resize(8, 0);
    let mut ret = [0u64; 4];
    let argc = text.split_whitespace().count().saturating_sub(2) as i32;
    let mut ctx = Native { args: args.as_mut_ptr(), ret: ret.as_mut_ptr(), argc, _rest: [0; 0x2c] };
    // SAFETY: a native handler of the game's (its first bytes checked), with a context laid out as the
    // interpreter's, on the main script's turn.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute((b + rva) as usize);
        f(&mut ctx);
    }
    tracing::info!(text = %text.trim(), ret = format_args!("{:x},{:x}", ret[0], ret[1]), out = format_args!("{:x}", out[0]), "shop diag: native called");
}
static ZONE_SPOOF: AtomicU64 = AtomicU64::new(0);
static TRACE: AtomicU64 = AtomicU64::new(0);
static SEEN_DUMPS: AtomicU64 = AtomicU64::new(0);

/// What the location manager sends the scripts after it makes a place (0x2b2cf6d..0x2b2cfc7): the place's
/// guid, the maker's answer and the place's handle, posted to the local player's events.
#[repr(C, align(16))]
struct Created { guid: [u64; 2], answer: u32, handle: u32 }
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

/// `post <guid lo> <guid hi> <handle>` (hex): tell the scripts that place was made, as the location manager does.
fn post_created(text: &str) {
    let v: Vec<u64> = text.split_whitespace().skip(1).filter_map(|w| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok()).collect();
    let b = super::base();
    let heads = [(POST, POST_HEAD), (PLAYER_INFO, PLAYER_INFO_HEAD), (SCOPE_IN, SCOPE_IN_HEAD), (SCOPE_OUT, SCOPE_OUT_HEAD)];
    if b == 0 || v.len() < 3 || heads.iter().any(|&(at, head)| peek::<[u8; 8]>(b + at) != Some(head)) {
        tracing::warn!(text = %text.trim(), "shop diag: post refused");
        return;
    }
    let (scope, kind, player) = (peek::<u32>(b + POST_SCOPE).unwrap_or(0), peek::<u32>(b + POST_TYPE).unwrap_or(0), peek::<u32>(b + POST_PLAYER).unwrap_or(0));
    let data = Created { guid: [v[0], v[1]], answer: 8, handle: v[2] as u32 };
    POSTED.store(v[2] & 0xffff_ffff, Relaxed);
    #[repr(C, align(16))]
    struct Room([u8; 0x100]);
    let mut keep = Room([0; 0x100]);
    let mut callback = Room([0; 0x100]);
    // SAFETY: the game's own calls (heads checked) in the order the location manager makes them, on the game
    // thread (the main script's turn), with zeroed rooms larger than the game's.
    let info = unsafe {
        let scope_in: extern "C" fn(*mut Room, u32) = std::mem::transmute((b + SCOPE_IN) as usize);
        let scope_out: extern "C" fn(*mut Room) = std::mem::transmute((b + SCOPE_OUT) as usize);
        let player_info: extern "C" fn(u32) -> u64 = std::mem::transmute((b + PLAYER_INFO) as usize);
        let post: extern "C" fn(u64, u32, *mut Room, *const Created) = std::mem::transmute((b + POST) as usize);
        scope_in(&mut keep, scope);
        let info = player_info(player);
        if info != 0 { post(info, kind, &mut callback, &data); }
        scope_out(&mut keep);
        info
    };
    tracing::info!(text = %text.trim(), kind = format_args!("{kind:x}"), player, scope, info = format_args!("{info:x}"), "shop diag: place made, told");
}
static NEAR_AT: AtomicU64 = AtomicU64::new(0);
static NEAR_Z: AtomicU64 = AtomicU64::new(0);
static NEAR_UNTIL: AtomicU64 = AtomicU64::new(0);
static NEAR_LINES: AtomicU64 = AtomicU64::new(0);
static WHO: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static WHO_HI: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static POSTED: AtomicU64 = AtomicU64::new(0);
static MAIN_CODE_SAID: AtomicU64 = AtomicU64::new(0);
static BASES_SAID: Mutex<std::collections::BTreeSet<u64>> = Mutex::new(std::collections::BTreeSet::new());
static GUARD: AtomicU64 = AtomicU64::new(0);
static GUARD_LINES: AtomicU64 = AtomicU64::new(0);
static SHOP_LOG_UNTIL: AtomicU64 = AtomicU64::new(0);
static SHOP_LINES: AtomicU64 = AtomicU64::new(0);

/// A script's shape argument for "make a volume" (0x3c18bb0): its type's description (the shape kind at
/// +0x18), then the data, 16-byte aligned: a sphere is its centre and radius.
#[repr(C, align(16))]
struct Sphere { _pad: u64, kind: u64, centre: [f32; 4], radius: f32, _rest: [f32; 7] }
#[repr(C, align(16))]
struct Kind([u32; 16]);
const MAKE_VOLUME: u64 = 0x3C1_8BB0;
const MAKE_VOLUME_HEAD: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x83, 0x79];
const SPHERE: u32 = 0xD6B1_6E1E;

/// `volume <hash> <radius>`: a sphere volume named <hash> around the car, as a script would make it.
fn make_volume(text: &str) {
    let v: Vec<&str> = text.split_whitespace().skip(1).collect();
    let hash = v.first().and_then(|w| u32::from_str_radix(w, 16).ok()).unwrap_or(0);
    let radius: f32 = v.get(1).and_then(|w| w.parse().ok()).unwrap_or(30.0);
    let b = super::base();
    let car = super::shop::car_now();
    let (Some(car), true, true) = (car, b != 0, hash != 0) else {
        tracing::warn!(text = %text.trim(), "shop diag: volume refused (no car or hash)");
        return;
    };
    if peek::<[u8; 8]>(b + MAKE_VOLUME) != Some(MAKE_VOLUME_HEAD) {
        tracing::warn!("shop diag: volume refused (code not as expected)");
        return;
    }
    // Kept for the game: the volume's shape is built from these (copied), the kind is read once.
    let kind: &'static mut Kind = Box::leak(Box::new(Kind([0; 16])));
    kind.0[6] = SPHERE;
    let shape: &'static mut Sphere = Box::leak(Box::new(Sphere { _pad: 0, kind: kind as *mut Kind as u64, centre: [car[0], car[1], car[2], 0.0], radius, _rest: [0.0; 7] }));
    let mut args = [u64::from(hash), &mut shape.kind as *mut u64 as u64, 0, 0];
    let mut ret = [0u64; 2];
    let mut ctx = Native { args: args.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: 2, _rest: [0; 0x2c] };
    // SAFETY: the game's native (first bytes checked), with a context as the interpreter's, on the game thread.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute((b + MAKE_VOLUME) as usize);
        f(&mut ctx);
    }
    if let Some(id) = v.get(2).and_then(|w| u32::from_str_radix(w, 16).ok()) { give_id(b, hash, id); }
    tracing::info!(hash = format_args!("{hash:x}"), radius, x = car[0], y = car[1], z = car[2], ret = format_args!("{:x}", ret[0]), "shop diag: volume made");
}

const VOLUME_BY_NAME: u64 = 0x4F1_F810;
const VOLUME_BY_NAME_HEAD: [u8; 8] = [0x85, 0xc9, 0x0f, 0x84, 0xa5, 0x00, 0x00, 0x00];
const VOLUME_IDS_CAP: u64 = 0xAB5_D238;
const VOLUME_IDS: u64 = 0xAB5_D240;

/// The streamed volumes have a number other than their name: the volume named `hash` gets number `id`
/// (its +0x10), and the numbers' table's entry for `id` (made by a volume named `id`) points at it.
fn give_id(b: u64, hash: u32, id: u32) {
    if peek::<[u8; 8]>(b + VOLUME_BY_NAME) != Some(VOLUME_BY_NAME_HEAD) {
        tracing::warn!("shop diag: volume id refused (code not as expected)");
        return;
    }
    // SAFETY: the game's lookup by name (first bytes checked), on the game thread.
    let obj = unsafe {
        let f: extern "C" fn(u32) -> u64 = std::mem::transmute((b + VOLUME_BY_NAME) as usize);
        f(hash)
    };
    let cap = peek::<u32>(b + VOLUME_IDS_CAP).unwrap_or(0) as u64;
    let table = peek::<u64>(b + VOLUME_IDS).unwrap_or(0);
    if obj == 0 || cap == 0 || table == 0 { tracing::warn!("shop diag: volume id: not found"); return; }
    let mut i = u64::from(id) & (cap - 1);
    for _ in 0..cap {
        let key = peek::<u32>(table + 16 * i).unwrap_or(0);
        if key == 0 { break; }
        if key == id {
            // SAFETY: the volume object's number and the numbers' table entry, both the game's, just found.
            unsafe {
                *((obj + 0x10) as *mut u32) = id;
                *((table + 16 * i + 8) as *mut u64) = obj;
            }
            tracing::info!(hash = format_args!("{hash:x}"), id = format_args!("{id:x}"), "shop diag: volume given its number");
            return;
        }
        i = (i + 1) & (cap - 1);
    }
    tracing::warn!("shop diag: volume id: number not in the table");
}
static SEAT: AtomicU64 = AtomicU64::new(0);
static SEAT_LINES: AtomicU64 = AtomicU64::new(0);
static RIG_LINES: AtomicU64 = AtomicU64::new(0);

// ---- Buttons pressed from a file (so a build can be tried with nobody at the pad) ----

static PRESS_LOOKED: AtomicU64 = AtomicU64::new(0);
static PRESS_UNTIL: AtomicU64 = AtomicU64::new(0);
static PRESS_BITS: AtomicU64 = AtomicU64::new(0);
/// The triggers held with them (LT in the low byte, RT in the next).
static PRESS_TRIGGERS: AtomicU64 = AtomicU64::new(0);
/// The left stick held with them, left to right: -100 to 100, kept as that plus 100.
static PRESS_STICK: AtomicU64 = AtomicU64::new(100);

/// `logs\manual6-press.txt` ("<XInput button mask, hex> <ms>"): those buttons read as held for that long
/// (taken once, the file removed). The mask to add to the pad's buttons now.
pub(crate) fn press() -> u16 {
    let now = super::ms();
    if now.saturating_sub(PRESS_LOOKED.load(Relaxed)) >= 15 {
        PRESS_LOOKED.store(now, Relaxed);
        let file = logs().join("manual6-press.txt");
        if let Ok(text) = std::fs::read_to_string(&file) {
            let _ = std::fs::remove_file(&file);
            let mut w = text.split_whitespace();
            let bits = w.next().and_then(|v| u16::from_str_radix(v, 16).ok()).unwrap_or(0);
            let for_ms: u64 = w.next().and_then(|v| v.parse().ok()).unwrap_or(150);
            // Then, if given: LT and RT, 0 to 255.
            let lt: u64 = w.next().and_then(|v| v.parse().ok()).unwrap_or(0).min(255);
            let rt: u64 = w.next().and_then(|v| v.parse().ok()).unwrap_or(0).min(255);
            // Then, if given: the left stick, -100 (left) to 100 (right).
            let stick: i64 = w.next().and_then(|v| v.parse().ok()).unwrap_or(0).clamp(-100, 100);
            PRESS_STICK.store((stick + 100) as u64, Relaxed);
            PRESS_TRIGGERS.store(lt | rt << 8, Relaxed);
            PRESS_BITS.store(u64::from(bits), Relaxed);
            PRESS_UNTIL.store(now + for_ms.min(10_000), Relaxed);
            if for_ms >= 1000 {
                tracing::info!(bits = format_args!("{bits:x}"), for_ms, "shop diag: buttons pressed by file");
            }
        }
    }
    if now < PRESS_UNTIL.load(Relaxed) { PRESS_BITS.load(Relaxed) as u16 } else { 0 }
}

/// The left stick of the press file while it lasts: -32767 to 32767.
pub(crate) fn press_stick() -> i16 {
    if super::ms() < PRESS_UNTIL.load(Relaxed) {
        ((PRESS_STICK.load(Relaxed) as i64 - 100) * 32767 / 100) as i16
    } else {
        0
    }
}

/// The triggers of the press file while it lasts: (LT, RT), 0 to 255.
pub(crate) fn press_triggers() -> (u8, u8) {
    if super::ms() < PRESS_UNTIL.load(Relaxed) {
        let t = PRESS_TRIGGERS.load(Relaxed);
        (t as u8, (t >> 8) as u8)
    } else {
        (0, 0)
    }
}

static STAGE_UNTIL: AtomicU64 = AtomicU64::new(0);
static STAGE_LINES: AtomicU64 = AtomicU64::new(0);

// ---- A volume's name hidden (its entry in the names' table renamed), and shown again ----

const VOLUME_NAMES_CAP: u64 = 0xAB5_D228;
const VOLUME_NAMES: u64 = 0xAB5_D230;
/// The entries renamed (address, the name they had).
static HIDDEN: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());

fn name_slot(name: u32, cap: u64) -> u64 {
    let u = (name >> 16 ^ name).wrapping_mul(0x85EB_CA6B);
    let u = (u >> 13 ^ u).wrapping_mul(0xC2B2_AE35);
    u64::from(u >> 16 ^ u) & (cap - 1)
}

fn hide(text: &str) {
    let name = u32::from_str_radix(text.trim(), 16).unwrap_or(0);
    let b = super::base();
    let cap = u64::from(peek::<u32>(b + VOLUME_NAMES_CAP).unwrap_or(0));
    let table = peek::<u64>(b + VOLUME_NAMES).unwrap_or(0);
    if name == 0 || cap == 0 || cap & (cap - 1) != 0 || table == 0 {
        tracing::warn!(name = format_args!("{name:x}"), cap, "shop diag: hide refused");
        return;
    }
    // All the entries of that name, as the table holds them.
    for i in 0..cap {
        if peek::<u32>(table + 16 * i) == Some(name) {
            let obj = peek::<u64>(table + 16 * i + 8).unwrap_or(0);
            tracing::info!(slot = i, obj = format_args!("{obj:x}"), number = format_args!("{:x}", peek::<u32>(obj + 0x10).unwrap_or(0)),
                shape = format_args!("{:x}", peek::<u64>(obj + 0x18).unwrap_or(0)), "shop diag: volume entry");
        }
    }
    // The one a lookup finds: renamed.
    let mut i = name_slot(name, cap);
    for _ in 0..cap {
        match peek::<u32>(table + 16 * i) {
            Some(0) | None => { tracing::warn!("shop diag: hide: no such volume"); return; }
            Some(k) if k == name => {
                // SAFETY: the table's entry, read just above; on the game thread.
                unsafe { *((table + 16 * i) as *mut u32) = name ^ 0x5A5A_5A5A; }
                if let Ok(mut h) = HIDDEN.lock() { h.push((table + 16 * i, name)); }
                tracing::info!(name = format_args!("{name:x}"), slot = i, "shop diag: volume hidden");
                return;
            }
            _ => i = (i + 1) & (cap - 1),
        }
    }
}

fn show() {
    let Ok(mut h) = HIDDEN.lock() else { return };
    for (at, name) in h.drain(..) {
        // SAFETY: the entry renamed by `hide`.
        if peek::<u32>(at) == Some(name ^ 0x5A5A_5A5A) { unsafe { *(at as *mut u32) = name; } }
        tracing::info!(name = format_args!("{name:x}"), "shop diag: volume shown again");
    }
}

static PUMP_LINES: AtomicU64 = AtomicU64::new(0);

/// The game's own callers of the running code: the return addresses on the machine stack (image offsets).
fn machine_callers() -> String {
    let b = super::base();
    let size = peek::<u32>(b + 0x3c).and_then(|pe| peek::<u32>(b + u64::from(pe) + 0x50)).map_or(0, u64::from);
    let marker = 0u64;
    let mut p = (&marker as *const u64 as u64) & !7;
    let mut out: Vec<String> = Vec::new();
    for _ in 0..6000 {
        let Some(v) = peek::<u64>(p) else { break };
        if v > b + 0x1000 && v < b + size {
            let called = peek::<u8>(v - 5) == Some(0xE8) || peek::<u8>(v - 2) == Some(0xFF) || peek::<u8>(v - 3) == Some(0xFF) || peek::<u8>(v - 6) == Some(0xFF);
            if called { out.push(format!("{:x}", v - b)); }
        }
        p += 8;
        if out.len() >= 60 { break; }
    }
    out.join(" ")
}

// ---- Our copy's calls, each different one once (after it is given its garage) ----

static CALLLOG: AtomicU64 = AtomicU64::new(0);
/// The calls seen (a hash each), how many lines a call site has had, and the text not yet written.
static CALLSEEN: Mutex<(std::collections::BTreeSet<u64>, std::collections::BTreeMap<(u32, u64), u32>, String)> =
    Mutex::new((std::collections::BTreeSet::new(), std::collections::BTreeMap::new(), String::new()));

fn calllog_flush() {
    use std::io::Write as _;
    let text = match CALLSEEN.lock() { Ok(mut c) if !c.2.is_empty() => std::mem::take(&mut c.2), _ => return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs().join("manual6-shopcalls.txt")) {
        let _ = f.write_all(text.as_bytes());
    }
}

fn calllog(obj: u64, handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
    if frame == 0 { return; }
    let code = peek::<u64>(frame + 8).unwrap_or(0);
    let at = peek::<u64>(frame).unwrap_or(0).wrapping_sub(code);
    let a: [u64; 6] = core::array::from_fn(|i| if args != 0 && (i as u32) < argc { peek::<u64>(args + 8 * i as u64).unwrap_or(0) } else { 0 });
    let r: [u64; 2] = core::array::from_fn(|i| if ret != 0 && (i as u32) < retc { peek::<u64>(ret + 8 * i as u64).unwrap_or(0) } else { 0 });
    // Addresses of the script's own rooms change from call to call: they do not make a call a new one.
    let plain = |v: u64| if v > 0x1_0000_0000 && v < 0x7fff_ffff_ffff && v & 7 == 0 && peek::<u64>(v).is_some() { 1 } else { v };
    let mut key = 0xcbf2_9ce4_8422_2325u64;
    for v in [u64::from(handler), at, code >> 20, plain(a[0]), plain(a[1]), plain(a[2]), plain(a[3]), plain(r[0])] {
        key = (key ^ v).wrapping_mul(0x100_0000_01b3).rotate_left(17);
    }
    let Ok(mut c) = CALLSEEN.lock() else { return };
    if c.0.len() > 400_000 || !c.0.insert(key) { return; }
    let n = c.1.entry((handler, at)).or_insert(0);
    *n += 1;
    if *n > 400 { return; }
    let mut line = format!("{} {handler:x}@{:x}:{at:x}/{argc}", super::ms(), code >> 20);
    for v in a.iter().take(argc.min(6) as usize) { let _ = write!(line, " {}", shown(*v)); }
    let _ = write!(line, " = {}", shown(r[0]));
    if retc > 1 { let _ = write!(line, ",{}", shown(r[1])); }
    // What the rooms hold (after the call): the first words of each one given.
    for (i, v) in a.iter().enumerate().take(argc.min(6) as usize) {
        if plain(*v) == 1 {
            let n = if (0x3E8_0000..0x3E9_0000).contains(&handler) { 8 } else { 3 };
            let w: Vec<String> = (0..n).map(|k| peek::<u64>(*v + 8 * k).map_or("??".into(), |x| format!("{x:x}"))).collect();
            let _ = write!(line, " | a{i}:[{}]", w.join(" "));
        }
    }
    line.push('\n');
    c.2.push_str(&line);
    if c.2.len() > 0x4_0000 {
        let text = std::mem::take(&mut c.2);
        drop(c);
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs().join("manual6-shopcalls.txt")) {
            let _ = f.write_all(text.as_bytes());
        }
    }
}

// ---- The game's tuning data, written out: what each garage sells and each vehicle's tree of parts ----

const SHOP_DATA: u64 = 0xABB_75A0;
const VEHICLE_MODS: u64 = 0xA92_2BD8;

fn hexwords32(at: u64, n: u64) -> String {
    (0..n).map(|i| peek::<u32>(at + 4 * i).map_or("??".into(), |v| format!("{v:x}"))).collect::<Vec<_>>().join(" ")
}

fn dump_mods() {
    let b = super::base();
    let mut out = String::new();
    let data = peek::<u64>(b + SHOP_DATA).unwrap_or(0);
    let _ = writeln!(out, "== shop data at {data:x}");
    if data != 0 {
        let _ = writeln!(out, "head: {}", words(data, 0, 0x1c));
        // The shops: 0x68 bytes each.
        let (at, n) = (peek::<u64>(data + 0x58).unwrap_or(0), u64::from(peek::<u16>(data + 0x60).unwrap_or(0)));
        let _ = writeln!(out, "== shops n={n}");
        for i in 0..n.min(600) {
            let e = at + i * 0x68;
            let _ = write!(out, "shop {}", hexwords32(e, 0x1a));
            let (pairs, count) = (peek::<u64>(e + 0x10).unwrap_or(0), u64::from(peek::<u16>(e + 0x18).unwrap_or(0)));
            if pairs != 0 && count < 200 { let _ = write!(out, " | pairs: {}", hexwords32(pairs, count * 2)); }
            out.push('\n');
        }
        // The ways into the tree: 0x20 bytes each.
        let (at, n) = (peek::<u64>(data + 0x98).unwrap_or(0), u64::from(peek::<u16>(data + 0xa0).unwrap_or(0)));
        let _ = writeln!(out, "== ways n={n}");
        for i in 0..n.min(2000) {
            let e = at + i * 0x20;
            let (pairs, count) = (peek::<u64>(e + 0x10).unwrap_or(0), u64::from(peek::<u16>(e + 0x18).unwrap_or(0)));
            let _ = writeln!(out, "way {} | {}", hexwords32(e, 8), if pairs != 0 && count < 64 { hexwords32(pairs, count * 2) } else { String::new() });
        }
        // What each shop sells: 0x20 bytes each.
        let (at, n) = (peek::<u64>(data + 0xb0).unwrap_or(0), u64::from(peek::<u16>(data + 0xb8).unwrap_or(0)));
        let _ = writeln!(out, "== sells n={n}");
        for i in 0..n.min(600) {
            let e = at + i * 0x20;
            let (list, count) = (peek::<u64>(e + 0x10).unwrap_or(0), u64::from(peek::<u16>(e + 0x18).unwrap_or(0)));
            let _ = writeln!(out, "sells {} | {}", hexwords32(e, 8), if list != 0 && count < 400 { hexwords32(list, count) } else { String::new() });
        }
    }
    // The vehicles that have a tree.
    let map = peek::<u64>(b + VEHICLE_MODS).unwrap_or(0);
    let (groups, table) = (u64::from(peek::<u32>(map + 0x77c8).unwrap_or(0)), peek::<u64>(map + 0x77d0).unwrap_or(0));
    let _ = writeln!(out, "== vehicles map={map:x} groups={groups}");
    let mut seen_stores: Vec<u64> = Vec::new();
    for g in 0..groups.min(0x4000) {
        let ga = table + g * 0x110;
        for i in 0..16u64 {
            let Some(c) = peek::<u8>(ga + i) else { continue };
            if c & 0x80 != 0 { continue; }
            let handle = peek::<u32>(ga + 0x10 + i * 16).unwrap_or(0);
            let obj = peek::<u64>(ga + 0x18 + i * 16).unwrap_or(0);
            if obj == 0 { continue; }
            let store = peek::<u64>(obj + 0x10).unwrap_or(0);
            let _ = writeln!(out, "vehicle handle={handle:x} obj={obj:x} store={store:x}");
            let _ = writeln!(out, "  obj: {}", words(obj, 0, 0x30));
            let _ = writeln!(out, "  store: {}", words(store, 0, 0x14));
            if store == 0 || seen_stores.contains(&store) { continue; }
            seen_stores.push(store);
            let (sg, st) = (u64::from(peek::<u32>(store + 0x60).unwrap_or(0)), peek::<u64>(store + 0x68).unwrap_or(0));
            let mut count = 0u32;
            for g2 in 0..sg.min(0x400) {
                let na = st + g2 * 400;
                for k in 0..16u64 {
                    let Some(c) = peek::<u8>(na + k) else { continue };
                    if c & 0x80 != 0 { continue; }
                    let node = peek::<u64>(na + 0x20 + k * 0x18).unwrap_or(0);
                    if node == 0 { continue; }
                    count += 1;
                    let rd = |o: u64| peek::<u64>(node + o).unwrap_or(0);
                    let def = rd(0x38);
                    let parent = rd(0x30);
                    let _ = writeln!(out, "  node {:016x}{:016x} parent={:016x}{:016x} kind={:x} b={:x} kids={} v18={:x} def={} defhash={:x} | {}",
                        rd(0x28), rd(0x20),
                        peek::<u64>(parent + 0x28).unwrap_or(0), peek::<u64>(parent + 0x20).unwrap_or(0),
                        peek::<u32>(node + 0x40).unwrap_or(0), peek::<u8>(node + 0x44).unwrap_or(0),
                        peek::<u16>(node + 0x10).unwrap_or(0), rd(0x18), shown(def),
                        peek::<u32>(def + 8).unwrap_or(0),
                        if def != 0 { words(def, 0, 10) } else { String::new() });
                }
            }
            let _ = writeln!(out, "  nodes={count}");
        }
    }
    let _ = std::fs::write(logs().join("manual6-modtree.txt"), out);
    tracing::info!("shop diag: tuning data written");
}

/// A stretch of the game's memory written to a file (pages that cannot be read are left as zeros).
fn mem_out(start: u64, len: u64) {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let len = len.min(0x4000_0000);
    let mut out = vec![0u8; len as usize];
    let mut read = 0u64;
    let mut at = 0u64;
    while at < len {
        let n = (0x1000 - ((start + at) & 0xfff)).min(len - at);
        let mut got = 0usize;
        // SAFETY: into our own buffer, at most what is left of it.
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), (start + at) as *const _, out[at as usize..].as_mut_ptr().cast(), n as usize, &mut got) };
        if ok != 0 { read += got as u64; }
        at += n;
    }
    let _ = std::fs::write(logs().join(format!("manual6-mem-{start:x}.bin")), out);
    tracing::info!(start = format!("{start:x}"), len = format!("{len:x}"), read = format!("{read:x}"), "shop diag: memory written");
}

/// Every place in the process's readable memory that holds `pat`, with what is around it, written to a file.
fn scan_mem(pat: &[u8]) {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const CHUNK: usize = 0x80_0000;
    let mut out = String::new();
    let mut buf = vec![0u8; CHUNK + 0x100];
    let own = buf.as_ptr() as u64;
    let (mut at, mut hits, mut seen) = (0x1_0000u64, 0u32, 0u64);
    while at >> 47 == 0 && hits < 4000 {
        // SAFETY: a zeroed information block the call fills.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: asks about an address; the block is ours.
        if unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 { break; }
        let (base, size) = (info.BaseAddress as u64, info.RegionSize as u64);
        let readable = info.State == MEM_COMMIT && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0 && info.Protect != 0;
        if readable && !(own >= base && own < base + size) {
            let mut off = 0u64;
            while off < size && hits < 4000 {
                let n = ((size - off) as usize).min(CHUNK + pat.len());
                let mut got = 0usize;
                // SAFETY: into our own buffer, at most its size.
                let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), (base + off) as *const _, buf.as_mut_ptr().cast(), n, &mut got) };
                if ok != 0 && got >= pat.len() {
                    seen += got as u64;
                    let hay = &buf[..got];
                    let mut i = 0usize;
                    while let Some(k) = hay[i..].iter().position(|b| *b == pat[0]) {
                        let j = i + k;
                        if j + pat.len() > hay.len() { break; }
                        if hay[j..j + pat.len()] == *pat && (j < CHUNK) {
                            hits += 1;
                            let (a, b) = (j.saturating_sub(64), (j + 160).min(hay.len()));
                            let hexs: String = hay[a..b].iter().map(|c| format!("{c:02x}")).collect();
                            let _ = writeln!(out, "hit {:x} region={base:x}+{size:x} type={:x} ctx@{:x} {hexs}", base + off + j as u64, info.Type, base + off + a as u64);
                            if hits >= 4000 { break; }
                        }
                        i = j + 1;
                    }
                }
                off += CHUNK as u64;
            }
        }
        at = base + size.max(0x1000);
    }
    let _ = writeln!(out, "done hits={hits} seen={seen:x}");
    let _ = std::fs::write(logs().join("manual6-scan.txt"), out);
    tracing::info!(hits, seen = format!("{seen:x}"), "shop diag: scan done");
}

/// Every upper-case name with an underscore (6 to 80 letters) found in the process's readable memory, each once.
fn tokens() {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const CHUNK: usize = 0x80_0000;
    let mut names: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    let mut buf = vec![0u8; CHUNK + 0x100];
    let own = buf.as_ptr() as u64;
    let (mut at, mut seen) = (0x1_0000u64, 0u64);
    let part = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_';
    while at >> 47 == 0 && names.len() < 6_000_000 {
        // SAFETY: a zeroed information block the call fills.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: asks about an address; the block is ours.
        if unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 { break; }
        let (base, size) = (info.BaseAddress as u64, info.RegionSize as u64);
        let readable = info.State == MEM_COMMIT && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0 && info.Protect != 0;
        if readable && !(own >= base && own < base + size) {
            let mut off = 0u64;
            while off < size {
                let n = ((size - off) as usize).min(CHUNK + 0x80);
                let mut got = 0usize;
                // SAFETY: into our own buffer, at most its size.
                let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), (base + off) as *const _, buf.as_mut_ptr().cast(), n, &mut got) };
                if ok != 0 {
                    seen += got as u64;
                    let hay = &buf[..got];
                    let mut i = 0usize;
                    while i < hay.len() {
                        if !part(hay[i]) { i += 1; continue; }
                        let start = i;
                        let mut under = false;
                        while i < hay.len() && part(hay[i]) { under |= hay[i] == b'_'; i += 1; }
                        let len = i - start;
                        if under && (6..=80).contains(&len) && hay[start].is_ascii_uppercase() && start < CHUNK
                            && (i >= hay.len() || !hay[i].is_ascii_lowercase()) && (start == 0 || !hay[start - 1].is_ascii_lowercase()) {
                            names.insert(hay[start..i].to_vec());
                        }
                    }
                }
                off += CHUNK as u64;
            }
        }
        at = base + size.max(0x1000);
    }
    let mut all: Vec<Vec<u8>> = names.into_iter().collect();
    all.sort();
    let mut out = Vec::new();
    for n in &all { out.extend_from_slice(n); out.push(b'\n'); }
    let _ = std::fs::write(logs().join("manual6-tokens.txt"), out);
    tracing::info!(names = all.len(), seen = format!("{seen:x}"), "shop diag: names written");
}

// ---- Keys pressed for another mod's menu (it reads the keyboard itself, so the pad file does not reach it) ----

static KEYS_HOOKED: AtomicU64 = AtomicU64::new(0);
static KEY_STATE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static KEY_FRONT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static KEY_VK: AtomicU64 = AtomicU64::new(0);
static KEY_UNTIL: AtomicU64 = AtomicU64::new(0);
static KEY_WINDOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

static KEY_CALLS: AtomicU64 = AtomicU64::new(0);
static KEY_HITS: AtomicU64 = AtomicU64::new(0);

/// `skey <virtual key, hex>`: the key really pressed (system input), only while the game's window is in front.
fn skey(rest: &str) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetForegroundWindow};
    let mut parts = rest.split_whitespace();
    let vk = u16::from_str_radix(parts.next().unwrap_or(""), 16).unwrap_or(0);
    let hold: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(60);
    if KEY_WINDOW.load(Relaxed) == 0 {
        // SAFETY: lists the top-level windows.
        unsafe { EnumWindows(Some(each_window), 0) };
    }
    let window = KEY_WINDOW.load(Relaxed);
    let send = move |up: bool| {
        // SAFETY: plain calls; one keyboard event.
        unsafe {
            if GetForegroundWindow() as usize != window {
                return false;
            }
            let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E);
            let flags = if up { KEYEVENTF_KEYUP } else { 0 } | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
            let event = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: MapVirtualKeyW(u32::from(vk), 0) as u16, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
            SendInput(1, &event, std::mem::size_of::<INPUT>() as i32) == 1
        }
    };
    let down = send(false);
    if down {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(hold));
            // The key always comes up again, in front or not.
            // SAFETY: as above.
            unsafe {
                let event = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: KEYEVENTF_KEYUP, time: 0, dwExtraInfo: 0 } } };
                SendInput(1, &event, std::mem::size_of::<INPUT>() as i32);
            }
        });
    }
    tracing::info!(vk = format_args!("{vk:x}"), down, "shop diag: skey: pressed (false = the game is not in front)");
}

/// `wkey <virtual key, hex>`: the key's down and up messages, posted to the game's window.
fn wkey(rest: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, PostMessageW, WM_KEYDOWN, WM_KEYUP};
    let vk = usize::from_str_radix(rest.trim(), 16).unwrap_or(0);
    if KEY_WINDOW.load(Relaxed) == 0 {
        // SAFETY: lists the top-level windows.
        unsafe { EnumWindows(Some(each_window), 0) };
    }
    let window = KEY_WINDOW.load(Relaxed);
    // SAFETY: our own process's window.
    let a = unsafe { PostMessageW(window as _, WM_KEYDOWN, vk, 1) };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(70));
        // SAFETY: our own process's window.
        unsafe { PostMessageW(window as _, WM_KEYUP, vk, 0xC000_0001u32 as isize) };
    });
    tracing::info!(vk = format_args!("{vk:x}"), window = format_args!("{window:x}"), a, "shop diag: wkey: posted");
}

unsafe extern "system" fn key_state(vk: i32) -> i16 {
    KEY_CALLS.fetch_add(1, Relaxed);
    if vk as u64 == KEY_VK.load(Relaxed) { KEY_HITS.fetch_add(1, Relaxed); }
    if vk as u64 == KEY_VK.load(Relaxed) && super::ms() < KEY_UNTIL.load(Relaxed) {
        return 0x8001u16 as i16;
    }
    // SAFETY: user32's GetAsyncKeyState, kept when the import was redirected.
    let original: unsafe extern "system" fn(i32) -> i16 = unsafe { std::mem::transmute(KEY_STATE.load(Relaxed)) };
    unsafe { original(vk) }
}

unsafe extern "system" fn each_window(window: windows_sys::Win32::Foundation::HWND, _: isize) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};
    let mut pid = 0;
    // SAFETY: a window the system is listing.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        if pid == std::process::id() && IsWindowVisible(window) != 0 && KEY_WINDOW.load(Relaxed) == 0 {
            KEY_WINDOW.store(window as usize, Relaxed);
        }
    }
    1
}

unsafe extern "system" fn key_front() -> windows_sys::Win32::Foundation::HWND {
    if super::ms() < KEY_UNTIL.load(Relaxed) + 2000 {
        if KEY_WINDOW.load(Relaxed) == 0 {
            // SAFETY: lists the top-level windows.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows(Some(each_window), 0) };
        }
        let ours = KEY_WINDOW.load(Relaxed);
        if ours != 0 {
            return ours as _;
        }
    }
    // SAFETY: user32's GetForegroundWindow, kept when the import was redirected.
    let original: unsafe extern "system" fn() -> windows_sys::Win32::Foundation::HWND = unsafe { std::mem::transmute(KEY_FRONT.load(Relaxed)) };
    unsafe { original() }
}

/// `key <virtual key, hex> [ms] [module file]`: that key reads as held, for the module's own keyboard reads.
fn key(rest: &str) {
    let mut w = rest.split_whitespace();
    let vk = w.next().and_then(|v| u64::from_str_radix(v, 16).ok()).unwrap_or(0);
    let for_ms: u64 = w.next().and_then(|v| v.parse().ok()).unwrap_or(120);
    if KEYS_HOOKED.load(Relaxed) == 0 {
        let file = w.next().unwrap_or("dxgi.dll");
        let path = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(file)));
        let wide: Vec<u16> = path.map(|p| p.to_string_lossy().encode_utf16().chain(Some(0)).collect()).unwrap_or_default();
        // SAFETY: a NUL-terminated path.
        let base = if wide.is_empty() { 0 } else { (unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(wide.as_ptr()) }) as usize };
        if base == 0 {
            tracing::info!(file, "shop diag: key: that module is not loaded");
            return;
        }
        // SAFETY: the module's import table; ours have the imports' signatures.
        let (a, b) = unsafe {
            (crate::hook_import_in(base, "user32", b"GetAsyncKeyState", key_state as *const () as usize, &KEY_STATE),
             crate::hook_import_in(base, "user32", b"GetForegroundWindow", key_front as *const () as usize, &KEY_FRONT))
        };
        KEYS_HOOKED.store(1, Relaxed);
        tracing::info!(file, base = format_args!("{base:x}"), state = a != 0, front = b != 0, "shop diag: key: the module's keyboard reads come through here");
    }
    tracing::info!(calls = KEY_CALLS.load(Relaxed), hits = KEY_HITS.load(Relaxed), "shop diag: key: reads so far");
    KEY_VK.store(vk, Relaxed);
    KEY_UNTIL.store(super::ms() + for_ms.min(5000), Relaxed);
}

/// Test builds: the player's drivetrain, its wheels' holder and its wheels, logged when they change (for reading
/// the wheels from outside).
pub(crate) fn drivetrain_seen(drivetrain: u64) {
    use std::sync::atomic::AtomicU64;
    static LAST: AtomicU64 = AtomicU64::new(0);
    if LAST.swap(drivetrain, Relaxed) == drivetrain {
        return;
    }
    let holder: u64 = super::peek(drivetrain + 8).unwrap_or(0);
    let count: u32 = super::peek(holder + 0x64).unwrap_or(0);
    let wheels: Vec<String> = (0..u64::from(count.min(8))).map(|i| format!("{:x}", super::peek::<u64>(holder + 0x2e8 + 8 * i).unwrap_or(0))).collect();
    tracing::info!(drivetrain = format_args!("{drivetrain:#x}"), holder = format_args!("{holder:#x}"), count, wheels = wheels.join(" "), "shop diag: drivetrain seen");
}
