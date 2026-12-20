//! The garage with nothing to pay: while the switch is on and a garage's menu is up, every price the menu
//! reads has its amounts made nothing (the game then writes "FREE"), and the game's own sum of what a
//! purchase costs comes to nothing.
//!
//! Two places, because the menu and the purchase do not read the same thing:
//! - the menu's script reads prices with two natives, COST (one price of an item) and COSTS (all of them);
//!   their answers are edited after the call, as the ride height's own entries always were;
//! - the purchase goes to the game's code, which works each amount out again in one function (the price
//!   table's amount, any modifier, times the count). Its count is made 0 before it runs.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

use super::hook::Regs;
use super::{base, peek, pointer_ok};

/// One price of an item: `(item, index, out, 0, 0)`; `[out+0x10]` is the list of its amounts.
const COST: u32 = 0x3E8_CFD0;
/// Every price of an item: `(item, out array ptr, 0)`; each element is a record like COST's `out`.
const COSTS: u32 = 0x3E8_CB50;
/// The game's sum for one amount of a price: `(.., count at the 6th place, ..)`, returns amount x count.
const SUM: u64 = 0x190_7150;
/// The currency of money.
const CASH: u32 = 0x7C40_7083;
const SUM_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

/// 0 not tried, 1 hooked, 2 could not be.
static HOOKED: AtomicU8 = AtomicU8::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static ANY_CAR: AtomicBool = AtomicBool::new(false);

/// The checks a garage makes of the car it is given (its script's function at 0x61f8f), each a native call
/// at a fixed place of the script: `(handler, place, the answer that lets the car in)`. A normal car gets
/// these answers anyway; a police or army one does not, and is sent away with a help message.
const CAR_CHECKS: [(u32, u64, u64); 1] = [
    // "Is this an emergency / service vehicle?"
    (0x4A8_0E20, 0x6_25B9, 0),
];

/// From the menu: garages take any vehicle, or only those the game lets in.
pub(crate) fn set_any_car(on: bool) {
    ANY_CAR.store(on, Relaxed);
}

/// From the menu: on or off.
pub(crate) fn set_on(on: bool) {
    ON.store(on, Relaxed);
}

/// Whether prices are nothing now: the switch, and a garage's menu on the screen.
fn now() -> bool {
    ON.load(Relaxed) && super::shop::menu_up()
}

pub(crate) fn install() {
    let b = base();
    if b == 0 || HOOKED.load(Relaxed) != 0 {
        return;
    }
    // SAFETY: the game's mapped code, its first bytes checked by the hook; nothing jumps into them.
    match unsafe { super::hook::hook_entry((b + SUM) as usize, &SUM_HEAD, on_sum) } {
        Ok(()) => {
            HOOKED.store(1, Relaxed);
            tracing::info!("free garage: ready");
        }
        Err(e) => {
            HOOKED.store(2, Relaxed);
            tracing::warn!(error = %e, "free garage: off");
        }
    }
}

/// Before the game's sum: with the switch on in a garage, the count is 0, so the sum is.
unsafe extern "C" fn on_sum(regs: *mut Regs) {
    // SAFETY: the function's stack as it is entered: the return address, four home slots, then its 5th
    // argument on; the count is the 6th.
    let count = unsafe { (std::ptr::addr_of_mut!((*regs).ret) as *mut u64).add(6) };
    #[cfg(feature = "shop-diag")]
    {
        // SAFETY: as above; the price's {currency, amount} is the second argument.
        let (price, n) = unsafe { ((*regs).rdx, *count) };
        if unsafe { (*regs).ret }.wrapping_sub(base()) != 0x190_6F0B
        { tracing::info!(currency = format_args!("{:08x}", peek::<u32>(price).unwrap_or(0)), amount = peek::<u32>(price + 4), count = n,
            free = now(), from = format_args!("{:x}", unsafe { (*regs).ret }.wrapping_sub(base())), "free garage: the game sums a price"); }
    }
    // Only money: other things summed here (what a purchase gives) keep their count.
    if now() && peek::<u32>(unsafe { (*regs).rdx }) == Some(CASH) {
        // SAFETY: the 6th argument's slot, the caller's, read by the function only after this.
        unsafe { *count = 0 };
    }
}

/// A price record just answered: every amount of it is made nothing.
fn nothing(record: u64) {
    let Some(list) = peek::<u64>(record + 0x10).filter(|l| pointer_ok(*l)) else { return };
    let (Some(len), Some(size)) = (peek::<u32>(list + 8), peek::<u32>(list + 0x10)) else { return };
    if len > 8 || !(8..=64).contains(&size) || peek::<u32>(list + 12).is_none_or(|cap| cap < len) {
        return;
    }
    for i in 0..u64::from(len) {
        // SAFETY: an element of the list just made for this call, within its length: {currency, amount}.
        unsafe { ((list + super::susp::ARRAY_DATA + u64::from(size) * i + 4) as *mut u32).write_unaligned(0) };
    }
}

/// After a native call: a garage's check of the car answered as a normal car's would be.
fn car_check(handler: u32, ret: u64, retc: u32) {
    if !ANY_CAR.load(Relaxed) || ret == 0 || retc == 0 {
        return;
    }
    let Some(&(_, at, good)) = CAR_CHECKS.iter().find(|c| c.0 == handler) else { return };
    let (hash, _, obj) = super::shop::running();
    if hash != super::shop::WORLDSHOPS || super::shop::code_at(obj) != at {
        return;
    }
    #[cfg(feature = "shop-diag")]
    if peek::<u64>(ret) != Some(good) {
        tracing::info!(handler = format_args!("{handler:x}"), was = format_args!("{:x}", peek::<u64>(ret).unwrap_or(0)), "any car: a garage's check answered for the car");
    }
    // SAFETY: the call's result slot, just written by the native.
    unsafe { *(ret as *mut u64) = good };
}

/// After a native call of the garage's script.
pub(crate) fn native_post(handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    car_check(handler, ret, retc);
    if handler != COST && handler != COSTS || !ON.load(Relaxed) || !super::susp::in_shop() {
        return;
    }
    if args == 0 || ret == 0 || retc == 0 || peek::<u64>(ret).is_none_or(|r| r & 0xff == 0) {
        return;
    }
    let arg = |i: u64| if (i as u32) < argc { peek::<u64>(args + 8 * i).unwrap_or(0) } else { 0 };
    if handler == COST {
        nothing(arg(2));
        return;
    }
    let Some(array) = peek::<u64>(arg(1)).filter(|a| pointer_ok(*a)) else { return };
    let (Some(len), Some(size)) = (peek::<u32>(array + 8), peek::<u32>(array + 0x10)) else { return };
    if len > 16 || !(0x20..=0x80).contains(&size) || peek::<u32>(array + 12).is_none_or(|cap| cap < len) {
        return;
    }
    for i in 0..u64::from(len) {
        nothing(array + super::susp::ARRAY_DATA + u64::from(size) * i);
    }
}
