//! Every garage offers every style's tuning options, and the drift setup on every car with wheel kits.
//!
//! The game lists a tuning option for a car when the car's model has it in its kit and the option's style
//! bits (donk, high-end, hot rod, lowrider, muscle, off-road, race, retro, street...) meet the styles the
//! garage asks for. One function does it ([`LIST`]: kit, category, list out, asked styles), reached only
//! from the script call that fills a garage menu's category.
//!
//! Hooked at its entry: the asked styles become all of them. For the wheel-kit category the function
//! returns into a stub of ours, which adds the drift setup to what was found when the car has the street
//! setup (every car with wheel kits does; motorbikes and the rest do not) and not the drift one.

use super::hook::Regs;
use super::{base, peek};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};

/// The lister: `(kit entry, category, out list, asked styles)`.
const LIST: u64 = 0x32E_CB40;
/// Its first bytes: push r15; push r14; push r13.
const LIST_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// Where its one caller goes on (the script call's helper).
const LIST_BACK: u64 = 0x381_7BB3;
/// The mods map (pointer), and the base its entries' offsets count from (pointer).
const MODS: u64 = 0xAB8_3EB8;
const POOL: u64 = 0xAB8_3EC0;
/// The wheel-kit category, and the street and drift setups' mod keys.
const WHEEL_KIT: u32 = 0x8a4a_3454;
const STREET: u32 = 0xeb30_69b2;
const DRIFT: u32 = 0x9498_3855;
/// The styles are six bytes of bits.
const STYLE_BYTES: usize = 6;

/// 0 not tried, 1 hooked, 2 off (the game's code is not as expected).
static HOOKED: AtomicU8 = AtomicU8::new(0);
/// Whether the lists are widened (the menu's switch; the self-test turns it off to compare).
static ON: AtomicU8 = AtomicU8::new(1);
static STUB: AtomicUsize = AtomicUsize::new(0);
/// A caller other than the game's is let through (the self-test).
#[cfg(feature = "shop-diag")]
static ANY_CALLER: AtomicU8 = AtomicU8::new(0);

thread_local! {
    /// The call in flight on this thread: where it returns, its out list, the category asked, and whether
    /// the ride height's entries join it.
    static CALL: Cell<(u64, u64, u32, bool)> = const { Cell::new((0, 0, 0, false)) };
}

pub(crate) fn install() {
    let b = base();
    if b == 0 || HOOKED.load(Relaxed) != 0 {
        return;
    }
    let stub = match super::hook::after_stub(listed) {
        Ok(s) => s,
        Err(e) => {
            HOOKED.store(2, Relaxed);
            tracing::warn!(error = %e, "garage options: off");
            return;
        }
    };
    STUB.store(stub, Relaxed);
    // SAFETY: the game's mapped code, its first bytes checked by the hook; nothing jumps into them.
    match unsafe { super::hook::hook_entry((b + LIST) as usize, &LIST_HEAD, on_list) } {
        Ok(()) => {
            HOOKED.store(1, Relaxed);
            tracing::info!("garage options: every style, and the drift setup, are offered");
        }
        Err(e) => {
            HOOKED.store(2, Relaxed);
            tracing::warn!(error = %e, "garage options: off");
        }
    }
}

/// Before the lister: all styles asked; the wheel kits' list is looked at again when it returns.
unsafe extern "C" fn on_list(regs: *mut Regs) {
    // SAFETY: the trampoline's saved registers, during this call.
    let r = unsafe { &mut *regs };
    let known = r.ret == base() + LIST_BACK;
    #[cfg(feature = "shop-diag")]
    let known = known || ANY_CALLER.load(Relaxed) != 0;
    if !known || !super::pointer_ok(r.r9) || !super::pointer_ok(r.r8) {
        return;
    }
    // (Off in the menu: the garage's own styles; the ride height's entries join the lists all the same.)
    if ON.load(Relaxed) != 0 {
        // SAFETY: the caller's own six bytes of styles, made for this call.
        unsafe { std::ptr::write_bytes(r.r9 as *mut u8, 0xff, STYLE_BYTES) };
    }
    let stub = STUB.load(Relaxed) as u64;
    let asked = r.rdx as u32;
    let wanted = asked == WHEEL_KIT || asked == super::livery::CATEGORY || super::susp::is_category(asked) || super::stickers::is_category(asked);
    if wanted && stub != 0 {
        CALL.with(|c| c.set((r.ret, r.r8, asked, asked != WHEEL_KIT || super::susp::first_look())));
        r.ret = stub;
    }
}

/// After the lister, for wheel kits: the drift setup joins the list.
unsafe extern "C" fn listed(_rax: u64, slot: *mut u64) {
    let (back, out, asked, heights) = CALL.with(|c| c.replace((0, 0, 0, false)));
    // SAFETY: the stub's slot for the real return address.
    unsafe { *slot = back };
    if asked == WHEEL_KIT && ON.load(Relaxed) != 0 {
        add_drift(out);
    }
    if asked == super::livery::CATEGORY {
        // The car's liveries: whether the user's own is among them (its name in the garage).
        let keys = listed_keys(out).unwrap_or_default();
        super::livery::listed(&keys);
    }
    // The ride height's three entries: the whole list of their own category (which no car has), and
    // among the wheel kits when the garage first looks through the car's kit.
    if super::stickers::is_category(asked) {
        // The custom stickers' rows: the stickers kept for the user's pictures, as their own category.
        if super::susp::ready() && peek::<u32>(out + 4) == Some(0) {
            for key in super::stickers::entries(asked) {
                append(out, key);
            }
        }
    } else if heights && super::susp::ready() && (asked == WHEEL_KIT || peek::<u32>(out + 4) == Some(0)) {
        let had = listed_keys(out).unwrap_or_default();
        // The heights' three, the wheel position's two (those of the rows on); both among the wheel kits.
        for key in super::susp::entries_for(asked) {
            if !had.contains(&key) {
                append(out, key);
            }
        }
    }
}

/// The wheel kits found: the drift setup joins them on a car that has the street one.
fn add_drift(out: u64) {
    let Some(keys) = listed_keys(out) else { return };
    if keys.contains(&STREET) && !keys.contains(&DRIFT) {
        append(out, DRIFT);
    }
}

/// The out list (capacity, count, pointer to the mod entries' addresses): its mods' keys.
fn listed_keys(out: u64) -> Option<Vec<u32>> {
    let (count, at) = (peek::<u32>(out + 4)?, peek::<u64>(out + 8)?);
    if count == 0 || count > 0x1000 || !super::pointer_ok(at) {
        return None;
    }
    (0..u64::from(count)).map(|i| peek::<u64>(at + 8 * i).and_then(|e| peek::<u32>(e + 0x20))).collect()
}

/// The mod `key` joins the out list, if the list has room and the mod is loaded.
fn append(out: u64, key: u32) -> bool {
    let (Some(cap), Some(count), Some(at)) = (peek::<u32>(out), peek::<u32>(out + 4), peek::<u64>(out + 8)) else { return false };
    if count >= cap || !super::pointer_ok(at) {
        return false;
    }
    let Some(entry) = find(MODS, key) else { return false };
    // SAFETY: the list's own room (count < capacity), read just above.
    unsafe {
        ((at + 8 * u64::from(count)) as *mut u64).write_unaligned(entry);
        ((out + 4) as *mut u32).write_unaligned(count + 1);
    }
    true
}

/// The loaded vehicle mod `key`'s entry in the game's mods map (its data record at +0x10).
pub(crate) fn find_mod(key: u32) -> Option<u64> {
    find(MODS, key)
}

/// The game's map of looks (what a livery's part draws: its mask and picture), entries as the mods' ones.
const LOOKS: u64 = 0x856_81B0;

/// The loaded look `key`'s entry in the game's looks map (its data record at +0x10).
pub(crate) fn find_look(key: u32) -> Option<u64> {
    find(LOOKS, key)
}

/// The loaded entry with `key` in the game's map at `map` (sorted offsets from the pool's base).
fn find(map: u64, key: u32) -> Option<u64> {
    let b = base();
    let head = peek::<u64>(b + map).filter(|&h| h != 0)?;
    let pool = peek::<u64>(b + POOL)?;
    let count = peek::<u32>(head + 0x14)?;
    let offsets = peek::<u64>(head + 0x18)?;
    let entry = |i: u32| -> Option<(u64, u32)> {
        let off = peek::<u32>(offsets + 4 * u64::from(i)).filter(|&o| o != 0)?;
        let e = pool + u64::from(off);
        Some((e, peek::<u32>(e + 0x20)?))
    };
    let (mut lo, mut hi) = (0u32, count);
    let mut found = None;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (e, k) = entry(mid)?;
        match k.cmp(&key) {
            std::cmp::Ordering::Equal => {
                found = Some(e);
                break;
            }
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    // Loaded entries only (the game's own check).
    found.filter(|&e| peek::<u64>(e + 0x18).is_some_and(|w| (w >> 8) as u8 == 1))
}

/// The menu's switch (menu.ini `kits=0`: off): every style's options and the drift setup in any garage, or
/// the lists as the game has them. A garage reads them as its menu opens.
pub(crate) fn set_on(on: bool) {
    ON.store(u8::from(on), Relaxed);
}

/// Test only: the lists widened or as the game has them.
#[cfg(feature = "shop-diag")]
pub(crate) fn test_on(on: bool) {
    set_on(on);
}

/// Test only: what the lister gives for the kit `kit`'s wheel kits in a street garage, plain and widened.
#[cfg(feature = "shop-diag")]
pub(crate) fn test(kit: u32) {
    const KITS: u64 = 0xA92_2F20;
    let Some(entry) = find(KITS, kit) else {
        tracing::info!(kit = format_args!("{kit:08x}"), "garage options: test: no such kit");
        return;
    };
    let was = ON.load(Relaxed);
    for widened in [0u8, 1] {
        // The game's small list: capacity, count, pointer, then room for 0x32 entries.
        let mut list = vec![0u64; 2 + 0x32];
        let at = list.as_mut_ptr() as u64;
        list[0] = 0x32;
        list[1] = at + 0x10;
        let mut styles = [0x0400u64]; // street (bit 10)
        ON.store(widened, Relaxed);
        ANY_CALLER.store(1, Relaxed);
        // SAFETY: the game's lister with a kit entry of its own map and a list and styles of ours.
        unsafe {
            let f: unsafe extern "C" fn(u64, u32, u64, u64) = std::mem::transmute((base() + LIST) as usize);
            f(entry, WHEEL_KIT, at, styles.as_mut_ptr() as u64);
        }
        ANY_CALLER.store(0, Relaxed);
        let count = (list[0] >> 32) as u32;
        let keys: Vec<String> = (0..u64::from(count))
            .filter_map(|i| peek::<u64>(list[1] + 8 * i).and_then(|e| peek::<u32>(e + 0x20)))
            .map(|k| format!("{k:08x}"))
            .collect();
        tracing::info!(kit = format_args!("{kit:08x}"), widened, count, keys = keys.join(" "), "garage options: test");
    }
    ON.store(was, Relaxed);
}

/// Test only: a native handler called as the running script; its result slots.
#[cfg(feature = "shop-diag")]
fn native(rva: u64, args: &mut [u64]) -> [u64; 4] {
    #[repr(C)]
    struct Native {
        args: *mut u64,
        ret: *mut u64,
        argc: i32,
        _rest: [u8; 0x2c],
    }
    let mut ret = [0u64; 4];
    let mut ctx = Native { args: args.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: args.len() as i32, _rest: [0; 0x2c] };
    // SAFETY: the game's handler (an address from its own table), a context laid out as the game's, on a
    // script's turn.
    unsafe {
        let f: extern "C" fn(*mut Native) = std::mem::transmute((base() + rva) as usize);
        f(&mut ctx);
    }
    ret
}

/// Test only: the nearest vehicle gets the drift setup; what the game says before and after. With `seat`,
/// the player is put in its driver's seat.
#[cfg(feature = "shop-diag")]
pub(crate) fn drift_test(seat: bool, add: bool, given: Option<[u64; 2]>) {
    const PLAYER_PED: u64 = 0x450_4480;
    const COORDS: u64 = 0x3C0_9D00;
    const LAST_VEHICLE: u64 = 0x450_1530;
    const LAST_DRIVEN: u64 = 0x4A8_3E40;
    const IS_VEHICLE: u64 = 0x3C0_D8E0;
    const VEHICLE_ITEM: u64 = 0x4A8_29C0;
    const MOD_IN_SLOT: u64 = 0x4A8_2780;
    const ADD_MOD: u64 = 0x4A7_E390;
    const MOD_INSTALLED: u64 = 0x4A8_9070;
    const VISIBLE: u64 = 0x44C_B930;
    const UNLOCKED: u64 = 0x44C_B870;
    const INTO_VEHICLE: u64 = 0x4BF_8EA0;
    const DRIFT_ITEM: u64 = 0x63b5_22a5;
    let ped = native(PLAYER_PED, &mut [0; 2]);
    let pos = native(COORDS, &mut [ped[0], ped[1], 1, 0]);
    let xyz: [f32; 4] = [pos[0] as u32, (pos[0] >> 32) as u32, pos[1] as u32, (pos[1] >> 32) as u32].map(f32::from_bits);
    // The player's last vehicle (the nearest-vehicle native needs a model and faults without one).
    let mut veh = native(LAST_VEHICLE, &mut [0; 2]);
    let mut used = 1u64;
    if let Some(g) = given {
        veh = [g[0], g[1], 0, 0];
        used = 0;
    }
    if veh[0] == 0 {
        veh = native(LAST_DRIVEN, &mut [0; 2]);
        used = 2;
    }
    let is_vehicle = if veh[0] != 0 { native(IS_VEHICLE, &mut [veh[0], veh[1], 0, 0])[0] & 0xff } else { 0 };
    tracing::info!(ped = format_args!("{:x},{:x}", ped[0], ped[1]), x = xyz[0], y = xyz[1], z = xyz[2],
        vehicle = format_args!("{:x},{:x}", veh[0], veh[1]), from = used, is_vehicle, "garage options: drift test: the player's vehicle");
    if veh[0] == 0 || is_vehicle == 0 {
        return;
    }
    let at = native(COORDS, &mut [veh[0], veh[1], 1, 0]);
    let vxyz: [f32; 2] = [at[0] as u32, (at[0] >> 32) as u32].map(f32::from_bits);
    tracing::info!(x = vxyz[0], y = vxyz[1], "garage options: drift test: where it is");
    let kit = native(VEHICLE_ITEM, &mut [veh[0], veh[1], 0, 0])[0] as u32;
    let key = TEST_MOD.load(Relaxed);
    let before = native(MOD_IN_SLOT, &mut [veh[0], veh[1], u64::from(WHEEL_KIT), 0])[0] as u32;
    let had = native(MOD_INSTALLED, &mut [veh[0], veh[1], u64::from(key), 0])[0] & 0xff;
    if add {
        native(ADD_MOD, &mut [veh[0], veh[1], u64::from(key), 0]);
    }
    let after = native(MOD_IN_SLOT, &mut [veh[0], veh[1], u64::from(WHEEL_KIT), 0])[0] as u32;
    let has = native(MOD_INSTALLED, &mut [veh[0], veh[1], u64::from(key), 0])[0] & 0xff;
    state(veh[0], veh[1]);
    let visible = native(VISIBLE, &mut [DRIFT_ITEM, 0, 0, 0])[0] & 0xff;
    let unlocked = native(UNLOCKED, &mut [DRIFT_ITEM, 0, 0, 0])[0] & 0xff;
    tracing::info!(kit = format_args!("{kit:08x}"), key = format_args!("{key:08x}"), before = format_args!("{before:08x}"), had, add, after = format_args!("{after:08x}"), has, visible, unlocked,
        "garage options: drift test: wheel kit on the vehicle");
    if seat {
        native(INTO_VEHICLE, &mut [ped[0], ped[1], veh[0], veh[1], 0xffff_ffff, 0]);
        tracing::info!("garage options: drift test: player put in the driver's seat");
    }
}

/// Test only: a drift test waiting for a vehicle (1), with the seat (2), adding the setup (4).
#[cfg(feature = "shop-diag")]
static PENDING: AtomicU8 = AtomicU8::new(0);
#[cfg(feature = "shop-diag")]
static TEST_MOD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(DRIFT);
#[cfg(feature = "shop-diag")]
pub(crate) fn test_mod(key: u32) {
    TEST_MOD.store(key, Relaxed);
}
#[cfg(feature = "shop-diag")]
static PENDING_SEEN: AtomicUsize = AtomicUsize::new(0);

/// Test only: the drift test runs on the next vehicle a script asks the place of (a handle is good only
/// while its script holds it).
#[cfg(feature = "shop-diag")]
pub(crate) fn drift_test_soon(seat: bool, add: bool) {
    PENDING_SEEN.store(0, Relaxed);
    PENDING.store(1 | u8::from(seat) << 1 | u8::from(add) << 2, Relaxed);
}

/// Test only: a script asked the place of this entity.
#[cfg(feature = "shop-diag")]
pub(crate) fn test_with(lo: u64, hi: u64) {
    let p = PENDING.load(Relaxed);
    if p == 0 || lo == 0 {
        return;
    }
    const IS_VEHICLE: u64 = 0x3C0_D8E0;
    if native(IS_VEHICLE, &mut [lo, hi, 0, 0])[0] & 0xff == 0 {
        if PENDING_SEEN.fetch_add(1, Relaxed) == 3000 {
            PENDING.store(0, Relaxed);
            tracing::info!("garage options: drift test: no script asked about a vehicle");
        }
        return;
    }
    if !wanted(lo, hi) {
        return;
    }
    PENDING.store(0, Relaxed);
    drift_test(p & 2 != 0, p & 4 != 0, Some([lo, hi]));
}

/// Test only: what a vehicle has fitted, read from the game's own record of it.
#[cfg(feature = "shop-diag")]
fn state(lo: u64, hi: u64) {
    let handle = [lo, hi];
    // SAFETY: the game's own lookups (entity of a handle, then its fitted-parts record), as its natives
    // call them, on a script's turn.
    let (entity, record) = unsafe {
        let entity_of: extern "C" fn(*const u64) -> u64 = std::mem::transmute((base() + 0xD3_5050) as usize);
        let record_of: extern "C" fn(u32) -> u64 = std::mem::transmute((base() + 0x4E6_8150) as usize);
        let e = entity_of(handle.as_ptr());
        if e == 0 {
            (0, 0)
        } else {
            (e, record_of(peek::<u32>(e + 0x9c).unwrap_or(0)))
        }
    };
    if record == 0 {
        tracing::info!(entity = format_args!("{entity:x}"), "garage options: drift test: no record");
        return;
    }
    let keys = |list: u64, n: u32| -> String {
        (0..u64::from(n.min(600)))
            .filter_map(|i| peek::<u64>(list + 8 * i))
            .map(|m| format!("{:08x}", peek::<u32>(m + 0x20).unwrap_or(0)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let fitted = keys(peek::<u64>(record + 0x308).unwrap_or(0), peek::<u32>(record + 0x304).unwrap_or(0));
    let waiting = |at: u64| -> String {
        let l = peek::<u64>(record + at).unwrap_or(0);
        if l == 0 { String::new() } else { keys(l + 0x10, peek::<u32>(l + 0xc).unwrap_or(0)) }
    };
    tracing::info!(record = format_args!("{record:x}"), kit = format_args!("{:08x}", peek::<u32>(record + 0x2e0).unwrap_or(0)),
        setup = format_args!("{:08x}", peek::<u32>(record + 0x2e4).unwrap_or(0)), flags = format_args!("{:02x}", peek::<u8>(record + 0x4e9).unwrap_or(0)),
        count = peek::<u32>(record + 0x304).unwrap_or(0), fitted = %fitted, to_add = %waiting(0x288), to_remove = %waiting(0x290),
        "garage options: drift test: fitted parts");
}

/// Test only: parts fitted one after the other on the next vehicle a script asks about, each `STRESS_MS`
/// after the last (the menu's quick browsing, without its preloading).
#[cfg(feature = "shop-diag")]
static STRESS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
#[cfg(feature = "shop-diag")]
static STRESS_AT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "shop-diag")]
static STRESS_MS: AtomicUsize = AtomicUsize::new(400);
#[cfg(feature = "shop-diag")]
static STRESS_NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(feature = "shop-diag")]
pub(crate) fn stress(ms: usize, keys: Vec<u32>) {
    tracing::info!(parts = keys.len(), ms, "garage options: stress: asked");
    STRESS_MS.store(ms.max(30), Relaxed);
    STRESS_AT.store(0, Relaxed);
    if let Ok(mut s) = STRESS.lock() {
        *s = keys;
    }
}

/// Test only: a script asked the place of this entity (the stress test's tick).
#[cfg(feature = "shop-diag")]
pub(crate) fn stress_with(lo: u64, hi: u64) {
    let now = super::ms();
    if lo == 0 || now < STRESS_NEXT.load(Relaxed) {
        return;
    }
    let Ok(s) = STRESS.try_lock() else { return };
    let at = STRESS_AT.load(Relaxed);
    if at >= s.len() {
        return;
    }
    if native(0x3C0_D8E0, &mut [lo, hi, 0, 0])[0] & 0xff == 0 || !wanted(lo, hi) {
        return;
    }
    STRESS_NEXT.store(now + STRESS_MS.load(Relaxed) as u64, Relaxed);
    STRESS_AT.store(at + 1, Relaxed);
    let key = s[at];
    native(0x4A7_E390, &mut [lo, hi, u64::from(key), 0]);
    tracing::info!(n = at + 1, of = s.len(), key = format_args!("{key:08x}"), "garage options: stress: fitted");
}

/// Test only: the nearest vehicle of a model becomes the stress test's and the drift test's vehicle.
#[cfg(feature = "shop-diag")]
pub(crate) static FOUND: std::sync::Mutex<[u64; 2]> = std::sync::Mutex::new([0; 2]);

#[cfg(feature = "shop-diag")]
pub(crate) fn find_model(model: u64, radius: f32, flags: u64) {
    let ped = native(0x450_4480, &mut [0; 2]);
    let pos = native(0x3C0_9D00, &mut [ped[0], ped[1], 1, 0]);
    let veh = native(0x4A8_24C0, &mut [pos[0], pos[1], u64::from(radius.to_bits()), model, flags, 0]);
    let kit = if veh[0] != 0 { native(0x4A8_29C0, &mut [veh[0], veh[1], 0, 0])[0] as u32 } else { 0 };
    let at = if veh[0] != 0 { native(0x3C0_9D00, &mut [veh[0], veh[1], 1, 0]) } else { [0; 4] };
    tracing::info!(model = format_args!("{model:x}"), vehicle = format_args!("{:x},{:x}", veh[0], veh[1]), kit = format_args!("{kit:08x}"),
        x = f32::from_bits(at[0] as u32), y = f32::from_bits((at[0] >> 32) as u32), px = f32::from_bits(pos[0] as u32), py = f32::from_bits((pos[0] >> 32) as u32),
        "garage options: find: nearest of the model");
    if let Ok(mut f) = FOUND.lock() {
        *f = [veh[0], veh[1]];
    }
}

/// Test only: the tests take only a vehicle with this kit (0 = any).
#[cfg(feature = "shop-diag")]
pub(crate) static WANT_KIT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(feature = "shop-diag")]
fn wanted(lo: u64, hi: u64) -> bool {
    let want = WANT_KIT.load(Relaxed);
    want == 0 || native(0x4A8_29C0, &mut [lo, hi, 0, 0])[0] as u32 == want
}
