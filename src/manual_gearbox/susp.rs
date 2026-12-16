//! Ride height, set from a row of its own in the garage: "Suspensions", under "Wheel Kits"; and the wheel
//! position (each axle moved forward or back, for a car whose body was swapped), from the row under it,
//! "Wheel Position", made the same way: its own category ([`AXLE_CATEGORY`]) and two more carriers
//! ([`AXLE_CARRIERS`]: front, rear). How an axle is moved: see [`axles`]. Two more rows come with that one,
//! made the same way: "Camber" (the wheels' tilt) and "Wheel Spacing" (how far out the wheels sit), each
//! with a front and a rear entry; what they do to the car is in `camber.rs`. The tab is given its rows by a
//! node of the game's with as many ([`THREE_ROWS`] to [`SIX_ROWS`]).
//!
//! The garage's rows are a tree of the game's data, read by its script through one native ([`TREE`]: menu,
//! path of keys, 0 -> the node's children, each a key, a kind and flags). The script is given one more
//! child of "Pro Builds" ([`ROW`]), whose only child is a list of a category of ours ([`CATEGORY`]), as the
//! "Wheel Kits" row's is the list of the wheel kits. No array is made here: the answers are the game's own
//! for other nodes of the same shape (asked by us), with our keys written over theirs.
//!
//! That category lists three wheel kits of the game's that no car is given ([`CARRIERS`]; `kits.rs` adds
//! them to the list): the front, the rear, and both. The garage shows only what it noted as sold when it
//! first looked through the car's kit (slot by slot: what the car has in the slot, [`IN_SLOT`], then the
//! slot's list, [`LIST`]): in that look, and only there, the three are among the wheel kits too
//! ([`first_look`]). The script treats them as any kit; what it asks about them is answered here:
//! - their names and the row's: the game's text finder ([`TEXT`]: dictionary, key, whether the key is
//!   final, out) gives the text object (a table of functions, then the characters' address) a label is
//!   read from; it has none for these keys, so ours are given. A label shows its text only while the
//!   dictionary it was found in is loaded: ours are said to be of the dictionary the tab's own name was
//!   found in, by the game's function that notes a label's dictionary ([`KEEP`]);
//! - their parts ([`PARTS`]). The garage holds a kit to be on the car when each of its parts is, and
//!   every other place a wheel kit governs is as the kit leaves it. An entry whose end has a height set
//!   ([`active`]) is answered with all the car has on ([`INSTALLED`]): it reads "Applied", with no price.
//!   The others keep their own parts and read "Not owned";
//! - what showing one puts on the car and takes off it ([`ADD`], [`REMOVE`]): nothing, while the three
//!   are shown. So the car stays as it is, and the garage's buy button finds nothing to buy (it buys what
//!   the car has on that it had not when the list was opened);
//! - their price ([`COST`]): nothing.
//!
//! While one of the three is shown, up and down raise and lower that end of the car, a centimetre a press
//! (left and right are the garage's own: the next of the three): a preview, as the garage's own are. The
//! buy button (cross on a pad, Shift) or Enter sets the heights shown, which are then kept; leaving
//! without it puts the car back as it was. The garage writes the line under an entry's name when the
//! entry comes up, so when setting changes what it would say, the garage is shown the next entry and this
//! one again ([`look_again`], [`pad_tap`]). The heights are drawn by the mod's own display, from [`state_line`], as
//! three squares like the garage's paint samples.
//!
//! A wheel's suspension (`[wheel + 0x1180]`) has its ride height offset at `+0x48` (metres, more is
//! higher: it lengthens the springs). It is set as the game's own natives set it: by the game's function
//! ([`SET_OFFSET`]), which works out the springs' lengths again, and then the car is woken ([`wake`]): a
//! car standing still is asleep, and its body stays where it was until something wakes it (so a height
//! set at rest showed only once the car was driven, and a car asleep draws its wheels moved the other way).
//! It is brought to its figure gradually ([`RATE`]): springs lengthened by a lot at once throw the car
//! into the air. The game sets it too (a lowered or lifted wheel kit): ours is added to
//! the game's, which is kept per wheel ([`Wheels`]) and taken again whenever the game writes a new one. The front wheels are
//! those mounted ahead (`wheel + 0x1204` > 0). The heights are kept per model (the model's kit, as the game
//! names it) in `%LOCALAPPDATA%\ManualVI\height.ini` and set again whenever the player drives that model.

use super::hook::Regs;
use super::{base, ms, peek, pointer_ok};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// The text finder.
const TEXT: u64 = 0x375_80D0;
/// Its first bytes: push r15; push r14; push r13.
const TEXT_HEAD: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The text objects' table of functions.
pub(crate) const TEXT_TABLE: u64 = 0x650_1A20;
/// Notes a label's dictionary (the label's place for it, the dictionary, 0), counting the use.
const KEEP: u64 = 0x9B_30D0;
/// Its first bytes: push r15; push r14; push rsi; push rdi; push rbx; sub rsp, 0x40.
const KEEP_HEAD: [u8; 11] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40];
/// The wheel kits that carry the three entries (front, rear, both), and their shop items (their names'
/// keys).
pub(crate) const CARRIERS: [u32; 3] = [0x8573_89fa, 0x18c5_e62d, 0x8af8_560a];
const CARRIER_ITEMS: [u32; 3] = [0xbea6_db6e, 0x996d_60e5, 0xcee1_55e8];
/// The row's key (its label's too): `MENU_SUSPENSIONS`, as the game names its rows; and the category its
/// list is asked by, which no car has.
const ROW: u32 = 0x011d_e57e;
pub(crate) const CATEGORY: u32 = 0x4d36_5355;
/// The "Wheel Position" row under it (`MENU_WHEEL_POSITION`), its category, and the two wheel kits of the
/// game's that no car is given that carry its entries (front, rear), and their shop items.
const AXLE_ROW: u32 = 0x2c5d_7b43;
pub(crate) const AXLE_CATEGORY: u32 = 0x5f26_c77e;
pub(crate) const AXLE_CARRIERS: [u32; 2] = [0x095e_8d18, 0xbf72_df59];
const AXLE_ITEMS: [u32; 2] = [0x5c45_abcd, 0xb5d0_d556];
/// The "Camber" and "Wheel Spacing" rows under those (`MENU_CAMBER`, `MENU_WHEEL_SPACING`), made the same
/// way: each its category and two more such wheel kits (front, rear) with their shop items. What they do
/// to the car: `camber.rs`. They are on and off with the wheel position's row.
const CAMBER_ROW: u32 = 0xd6e9_b218;
pub(crate) const CAMBER_CATEGORY: u32 = 0xe5ad_0c26;
pub(crate) const CAMBER_CARRIERS: [u32; 2] = [0x19d1_677f, 0xa383_4837];
const CAMBER_ITEMS: [u32; 2] = [0x5169_ee60, 0x943e_26f9];
const SPACE_ROW: u32 = 0x83aa_7def;
pub(crate) const SPACE_CATEGORY: u32 = 0x8d64_8da9;
pub(crate) const SPACE_CARRIERS: [u32; 2] = [0xc446_1c66, 0x7b8b_89a1];
const SPACE_ITEMS: [u32; 2] = [0x0708_c65d, 0xe9c1_877e];
/// Every entry of the rows (0..3 the heights', 3..5 the wheel position's, 5..7 the camber's, 7..9 the
/// spacing's), and their shop items.
const ENTRIES: [u32; 9] = [
    CARRIERS[0], CARRIERS[1], CARRIERS[2], AXLE_CARRIERS[0], AXLE_CARRIERS[1],
    CAMBER_CARRIERS[0], CAMBER_CARRIERS[1], SPACE_CARRIERS[0], SPACE_CARRIERS[1],
];
const ENTRY_ITEMS: [u32; 9] = [
    CARRIER_ITEMS[0], CARRIER_ITEMS[1], CARRIER_ITEMS[2], AXLE_ITEMS[0], AXLE_ITEMS[1],
    CAMBER_ITEMS[0], CAMBER_ITEMS[1], SPACE_ITEMS[0], SPACE_ITEMS[1],
];
/// Our rows, each with its category, in the order the tab shows them.
const ROWS: [(u32, u32); 4] = [(ROW, CATEGORY), (AXLE_ROW, AXLE_CATEGORY), (CAMBER_ROW, CAMBER_CATEGORY), (SPACE_ROW, SPACE_CATEGORY)];
/// The category of a row of ours.
fn category_of(row: u32) -> u32 {
    ROWS.iter().find(|r| r.0 == row).map_or(CATEGORY, |r| r.1)
}
/// Whether a category is one of our rows'.
pub(crate) fn is_category(category: u32) -> bool {
    ROWS.iter().any(|r| r.1 == category)
}
/// Whether a row of ours is on: the heights' by its own switch, the others by the wheel position's.
fn row_on(row: u32) -> bool {
    if row == ROW { HEIGHT_ON.load(Relaxed) } else { AXLES_ON.load(Relaxed) }
}
/// The garage's menu for cars, its lobby, the "Pro Builds" tab and the "Wheel Kits" row; a node with three
/// rows (the lobby, "Cosmetics", "Underglow"), whose answer is made the tab's.
pub(crate) const MENU: u32 = 0x497f_3bbe;
pub(crate) const LOBBY: u32 = 0x3cce_b8f5;
const PRO_BUILDS: u32 = 0x0169_856b;
const WHEEL_KITS: u32 = 0xe135_1513;
/// Nodes with three rows (the lobby, "Cosmetics", "Underglow"), four and six (in "Bodywork") and five (in
/// "Interior"), whose answer is made the tab's: its two rows and ours (those the menu has on).
const THREE_ROWS: [u32; 3] = [LOBBY, 0xe7ff_feee, 0xd37a_1f45];
const FOUR_ROWS: [u32; 3] = [LOBBY, 0xbb56_efe1, 0x8f1b_641f];
const FIVE_ROWS: [u32; 3] = [LOBBY, 0xa38d_597f, 0x000c_0b84];
const SIX_ROWS: [u32; 3] = [LOBBY, 0xbb56_efe1, 0x17ea_1263];
/// The two rows on (the mod's menu: `height=0` / `wheelpos=0` in menu.ini turn them off). Off, the row is
/// not offered and the car is brought back to its own figures.
static HEIGHT_ON: AtomicBool = AtomicBool::new(true);
static AXLES_ON: AtomicBool = AtomicBool::new(true);

/// From the menu.
pub(crate) fn set_on(height: bool, axles: bool) {
    HEIGHT_ON.store(height, Relaxed);
    AXLES_ON.store(axles, Relaxed);
}

/// The entries the garage is given among the wheel kits (those of the rows on), or those of one of our
/// categories.
pub(crate) fn entries_for(asked: u32) -> Vec<u32> {
    let lists: [(u32, &[u32]); 4] = [(ROW, &CARRIERS), (AXLE_ROW, &AXLE_CARRIERS), (CAMBER_ROW, &CAMBER_CARRIERS), (SPACE_ROW, &SPACE_CARRIERS)];
    let mut out = Vec::new();
    for (row, list) in lists {
        if row_on(row) && (!is_category(asked) || asked == category_of(row)) {
            out.extend(list);
        }
    }
    out
}
/// A script array: its length at `+8` (its room after it), its elements from `+0x28`.
pub(crate) const ARRAY_DATA: u64 = 0x28;
/// Natives (handlers' addresses in the image): a node's children; a mod's parts (key, out list); the item a
/// viewer shows (key, out); whether a shop item can be bought; a recipe's slot; what a car has in a slot.
pub(crate) const TREE: u32 = 0x3E8_DD30;
const PARTS: u32 = 0x4A8_6220;
const SHOWS: u32 = 0x4A8_5CC0;
/// (vehicle, recipe): the recipe is put on the vehicle / taken off it. Nothing with no vehicle.
const ADD: u32 = 0x4A7_E390;
const REMOVE: u32 = 0x4A8_CF40;
/// (shop item, which, out, 0, 0): one of the item's prices: `out + 0x10` is a list of amounts (each a
/// currency and, 4 bytes on, how much; the element's size is at the list's `+0x10`).
const COST: u32 = 0x3E8_CFD0;
const IN_SLOT: u64 = 0x4A8_2780;
/// A slot's recipes for a car and styles (car, slot, styles, out).
const LIST: u32 = 0x4A8_4430;
/// Called once as a viewer opens and once as it closes (car): never between its items.
const VIEWER: u32 = 0x4A8_6900;
/// The player's last vehicle; a vehicle's kit (its model's).
const LAST_VEHICLE: u64 = 0x450_1530;
/// (vehicle, out): the list of all the vehicle has on.
const INSTALLED: u64 = 0x4A8_44F0;
const VEHICLE_KIT: u64 = 0x4A8_29C0;
/// The game's own way of setting a suspension's ride height offset (suspension, metres): it writes the
/// offset, then works out again the lengths the springs go by. Its first bytes: `vmovss [rcx + 0x48], xmm1`
/// and a jump to that working out, whose own first bytes follow.
const SET_OFFSET: u64 = 0x24F_1DD0;
const SET_OFFSET_HEAD: [u8; 6] = [0xc5, 0xfa, 0x11, 0x49, 0x48, 0xe9];
const LENGTHS: u64 = 0x521_1AC0;
/// The native that wakes an entity's body (entity): a car at rest is not moved by its springs until then.
const WAKE: u64 = 0x44F_BB70;
/// A height was written since the car was last woken.
static WRITTEN: AtomicBool = AtomicBool::new(false);
const LENGTHS_HEAD: [u8; 11] = [0x56, 0x48, 0x83, 0xec, 0x30, 0xc5, 0xf8, 0x29, 0x74, 0x24, 0x20];
const WHEEL_KIT: u32 = 0x8a4a_3454;
/// A native's first bytes: push rsi; push rdi, and soon `cmp dword [rcx + 0x10], 0` (its name, when asked).
fn native_ok(at: u64) -> bool {
    peek::<[u8; 12]>(at).is_some_and(|h| h[..2] == [0x56, 0x57] && h.windows(4).any(|w| w == [0x83, 0x79, 0x10, 0x00]))
}

/// The most a car is lowered and raised, centimetres.
const LOWEST: i32 = -25;
const HIGHEST: i32 = 25;
/// The most an axle is moved forward or back, centimetres.
const AXLE_MOST: i32 = 50;
/// The most a wheel is tilted either way, tenths of a degree, and a press of up or down; the most a wheel
/// is moved out or in, centimetres.
const CAMBER_MOST: i32 = 150;
const CAMBER_PRESS: i32 = 5;
const SPACE_MOST: i32 = 30;
/// How fast a wheel's offset is brought to its figure, metres a second.
const RATE: f32 = 0.25;
/// The time of the last step, milliseconds.
static STEPPED: AtomicU64 = AtomicU64::new(0);

/// 0 not tried, 1 hooked, 2 off (the game's code is not as expected).
static HOOKED: AtomicU8 = AtomicU8::new(0);
static STUB: AtomicUsize = AtomicUsize::new(0);
/// One of the three entries is on screen, and which (0 front, 1 rear, 2 both).
static SHOWN: AtomicBool = AtomicBool::new(false);
static END: AtomicU8 = AtomicU8::new(0);
/// The viewer open now is the three entries' (from the first of them shown until a viewer opens or closes).
static OURS: AtomicBool = AtomicBool::new(false);
/// While the garage is shown another entry and back: the entry that was shown, and until when (ms).
static AGAIN_END: AtomicU8 = AtomicU8::new(0);
static AGAIN_UNTIL: AtomicU64 = AtomicU64::new(0);
/// When the garage's script last called a native (ms).
static SHOP_AT: AtomicU64 = AtomicU64::new(0);
/// The player's car (its first wheel), the model it was last found to be, for which car, and when asked.
static CAR: AtomicU64 = AtomicU64::new(0);
static CAR_SINCE: AtomicU64 = AtomicU64::new(0);
static MODEL: AtomicU32 = AtomicU32::new(0);
static MODEL_CAR: AtomicU64 = AtomicU64::new(0);
static MODEL_AT: AtomicU64 = AtomicU64::new(0);
/// The model's heights, centimetres (higher is more).
static FRONT: AtomicI32 = AtomicI32::new(0);
static REAR: AtomicI32 = AtomicI32::new(0);
/// The heights set for the model (those kept); the ones above differ while a preview is shown.
static SET_FRONT: AtomicI32 = AtomicI32::new(0);
static SET_REAR: AtomicI32 = AtomicI32::new(0);
/// The model's wheel positions, centimetres (more is further forward), and those set.
static AXLE_FRONT: AtomicI32 = AtomicI32::new(0);
static AXLE_REAR: AtomicI32 = AtomicI32::new(0);
static SET_AXLE_FRONT: AtomicI32 = AtomicI32::new(0);
static SET_AXLE_REAR: AtomicI32 = AtomicI32::new(0);
/// The model's camber (tenths of a degree; less than nothing leans the tops in) and wheel spacing
/// (centimetres out), front and rear: those shown, and those set.
static CAMBER: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
static SET_CAMBER: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
static SPACE: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
static SET_SPACE: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];
/// Every model's heights, wheel positions, cambers and spacings.
static SAVED: Mutex<Option<HashMap<u32, (i32, i32)>>> = Mutex::new(None);
static SAVED_AXLES: Mutex<Option<HashMap<u32, (i32, i32)>>> = Mutex::new(None);
static SAVED_CAMBER: Mutex<Option<HashMap<u32, (i32, i32)>>> = Mutex::new(None);
static SAVED_SPACE: Mutex<Option<HashMap<u32, (i32, i32)>>> = Mutex::new(None);
/// The texts given: the rows' and the entries'. Each object is the game's table of functions, then the
/// characters.
static OBJECTS: [[AtomicU64; 2]; 13] =
    [const { [const { AtomicU64::new(0) }; 2] }; 13];
static LABELS: [&[u8]; 13] = [
    b"Suspensions\0", b"Front\0", b"Rear\0", b"Front & Rear\0", b"Wheel Position\0", b"Front\0", b"Rear\0",
    b"Camber\0", b"Front\0", b"Rear\0", b"Wheel Spacing\0", b"Front\0", b"Rear\0",
];
/// The same in Arabic (the menu's "garage in Arabic"; shown with an Arabic translation mod's font).
const LABELS_AR: [&str; 13] = [
    "ارتفاع السيارة", "الأمامي", "الخلفي", "الأمامي والخلفي", "مكان الكفرات", "الأمامي", "الخلفي",
    "ميلان الكفرات", "الأمامي", "الخلفي", "تباعد الكفرات", "الأمامي", "الخلفي",
];
static LABELS_AR_SHAPED: std::sync::OnceLock<Vec<&'static [u8]>> = std::sync::OnceLock::new();

/// The rows' names in the language the menu asks for (English, or Arabic: [`super::arabic`]).
pub(crate) fn apply_language() {
    if HOOKED.load(Relaxed) != 1 {
        return;
    }
    let arabic = LABELS_AR_SHAPED.get_or_init(|| {
        LABELS_AR.iter().map(|t| {
            let mut v = super::arabic::shape(t).into_bytes();
            v.push(0);
            &*Box::leak(v.into_boxed_slice())
        }).collect()
    });
    let on = super::arabic::on();
    for (i, object) in OBJECTS.iter().enumerate() {
        object[1].store(if on { arabic[i].as_ptr() } else { LABELS[i].as_ptr() } as u64, Relaxed);
    }
}
/// The dictionary the "Pro Builds" tab's name was last found in (the garage's own texts).
static DICTIONARY: AtomicU64 = AtomicU64::new(0);
const KEYS: [u32; 13] = [
    ROW, CARRIER_ITEMS[0], CARRIER_ITEMS[1], CARRIER_ITEMS[2], AXLE_ROW, AXLE_ITEMS[0], AXLE_ITEMS[1],
    CAMBER_ROW, CAMBER_ITEMS[0], CAMBER_ITEMS[1], SPACE_ROW, SPACE_ITEMS[0], SPACE_ITEMS[1],
];
/// A path of ours, laid out as the script's arrays of numbers (its first words copied from one of theirs).
static OUR_PATH: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

thread_local! {
    /// The finder's call in flight on this thread: where it returns, its key, whether the key was final,
    /// and the label's place for its dictionary (0 none).
    static ASKED: Cell<(u64, u32, u8, u64)> = const { Cell::new((0, 0, 0, 0)) };
    /// The tree's call in flight on this thread: what is asked (1 the tab's rows, 2 our row's children,
    /// 3 our list's), its path, and which of our rows.
    static NODE: Cell<(u8, u64, u32)> = const { Cell::new((0, 0, 0)) };
    /// The native called just before this one asked what the car has as its wheel kit; and the list
    /// being made now is the one asked right after that.
    static ASKED_KIT: Cell<bool> = const { Cell::new(false) };
    static FIRST_LOOK: Cell<bool> = const { Cell::new(false) };
}

/// Whether the row can be offered (the game's code was as expected).
pub(crate) fn ready() -> bool {
    HOOKED.load(Relaxed) == 1
}

pub(crate) fn install() {
    let b = base();
    if b == 0 || HOOKED.load(Relaxed) != 0 {
        return;
    }
    // The natives answered here, and those called: as expected, or nothing is offered.
    let natives = [u64::from(TREE), u64::from(PARTS), u64::from(SHOWS), u64::from(ADD), u64::from(REMOVE), u64::from(COST), IN_SLOT, INSTALLED, LAST_VEHICLE, VEHICLE_KIT, WAKE];
    // (The text objects' functions: the game's own, but another mod may have put its own in the table
    // before this is looked at, as the Arabic translation does with the second: any code will do there.)
    let entry = |i: u64| peek::<u64>(b + TEXT_TABLE + 8 * i);
    let table = (0..4).all(|i| entry(i).is_some_and(|f| f >= 0x1_0000 && f >> 47 == 0)) && (0..4).any(|i| entry(i).is_some_and(|f| f > b && f < b + 0x800_0000));
    // The setter jumps to the working out of the lengths: the jump's own offset is checked too.
    let setter = peek::<[u8; 6]>(b + SET_OFFSET) == Some(SET_OFFSET_HEAD)
        && peek::<i32>(b + SET_OFFSET + 6).is_some_and(|by| (SET_OFFSET + 10).wrapping_add_signed(i64::from(by)) == LENGTHS)
        && peek::<[u8; 11]>(b + LENGTHS) == Some(LENGTHS_HEAD);
    if !table || !setter || !natives.iter().all(|&n| native_ok(b + n)) || peek::<[u8; 11]>(b + KEEP) != Some(KEEP_HEAD) {
        HOOKED.store(2, Relaxed);
        tracing::warn!("ride height: off (the game's code is not the one known)");
        return;
    }
    load();
    for (object, label) in OBJECTS.iter().zip(LABELS) {
        object[1].store(label.as_ptr() as u64, Relaxed);
        object[0].store(b + TEXT_TABLE, Relaxed);
    }
    // The names' hook goes on the text finder only when a garage opens (`hook_text`): other mods (the Arabic
    // translation) check that function's first bytes when the game starts and turn themselves off if a
    // hook is already there.
    match super::hook::after_stub(found) {
        Ok(stub) => {
            STUB.store(stub, Relaxed);
            HOOKED.store(1, Relaxed);
            apply_language();
            tracing::info!("ride height: offered as a row of the garage's");
        }
        Err(e) => {
            HOOKED.store(2, Relaxed);
            tracing::warn!(error = %e, "ride height: off");
        }
    }
}

/// 0 not yet, 1 hooked, 2 failed: the text finder's hook for the rows' and stickers' names.
static TEXT_HOOKED: AtomicU8 = AtomicU8::new(0);

/// Hooks the text finder, once, the first time a garage's menu is built.
fn hook_text() {
    if TEXT_HOOKED.compare_exchange(0, 2, Relaxed, Relaxed).is_err() {
        return;
    }
    let b = base();
    // SAFETY: the game's mapped code, its first bytes checked by the hook (or another mod's jump there);
    // nothing jumps into them, and they are written at once.
    match unsafe { super::hook::hook_entry((b + TEXT) as usize, &TEXT_HEAD, on_text) } {
        Ok(()) => {
            TEXT_HOOKED.store(1, Relaxed);
            tracing::info!("ride height: the rows' names hooked");
        }
        Err(e) => tracing::warn!(error = %e, "ride height: the rows' names are not given"),
    }
}

/// For the mod's display (`Larp\logs\manual6-height.txt`, Height.cs): whether one of the three entries is
/// shown, the heights in centimetres, the entry shown (0 front, 1 rear, 2 both), whether the car is known.
pub(crate) fn state_line() -> String {
    format!(
        "shown={} front={} rear={} end={} car={} set_front={} set_rear={} axle_front={} axle_rear={} set_axle_front={} set_axle_rear={} camber_front={} camber_rear={} set_camber_front={} set_camber_rear={} space_front={} space_rear={} set_space_front={} set_space_rear={}",
        u8::from(shown()),
        FRONT.load(Relaxed),
        REAR.load(Relaxed),
        if ms() < AGAIN_UNTIL.load(Relaxed) { AGAIN_END.load(Relaxed) } else { END.load(Relaxed) },
        u8::from(MODEL.load(Relaxed) != 0),
        SET_FRONT.load(Relaxed),
        SET_REAR.load(Relaxed),
        AXLE_FRONT.load(Relaxed),
        AXLE_REAR.load(Relaxed),
        SET_AXLE_FRONT.load(Relaxed),
        SET_AXLE_REAR.load(Relaxed),
        CAMBER[0].load(Relaxed),
        CAMBER[1].load(Relaxed),
        SET_CAMBER[0].load(Relaxed),
        SET_CAMBER[1].load(Relaxed),
        SPACE[0].load(Relaxed),
        SPACE[1].load(Relaxed),
        SET_SPACE[0].load(Relaxed),
        SET_SPACE[1].load(Relaxed)
    )
}

/// Whether an entry (0 front, 1 rear, 2 both heights; 3 front, 4 rear wheel position; 5, 6 camber; 7, 8
/// wheel spacing) has a figure set.
fn active(end: usize) -> bool {
    let (front, rear) = (SET_FRONT.load(Relaxed) != 0, SET_REAR.load(Relaxed) != 0);
    match end {
        0 => front,
        1 => rear,
        2 => front || rear,
        3 => SET_AXLE_FRONT.load(Relaxed) != 0,
        4 => SET_AXLE_REAR.load(Relaxed) != 0,
        5 | 6 => SET_CAMBER[end - 5].load(Relaxed) != 0,
        _ => SET_SPACE[(end - 7).min(1)].load(Relaxed) != 0,
    }
}

// ---- The names ------------------------------------------------------------------------------------------
/// Before the finder: a key of ours is looked at again when it returns.
unsafe extern "C" fn on_text(regs: *mut Regs) {
    // SAFETY: the trampoline's saved registers, during this call.
    let r = unsafe { &mut *regs };
    let stub = STUB.load(Relaxed) as u64;
    if stub == 0 || ASKED.with(|a| a.get().0) != 0 {
        return;
    }
    let key = r.rdx as u32;
    #[cfg(feature = "shop-diag")]
    let wanted = KEYS.contains(&key) || key == PRO_BUILDS || super::stickers::label(key).is_some() || super::livery::label(key).is_some() || test::LOG.load(Relaxed) != 0;
    #[cfg(not(feature = "shop-diag"))]
    let wanted = KEYS.contains(&key) || key == PRO_BUILDS || super::stickers::label(key).is_some() || super::livery::label(key).is_some();
    if wanted {
        ASKED.with(|a| a.set((r.ret, key, r.r8 as u8, r.r9)));
        r.ret = stub;
    }
}

/// After the finder: `rax` (kept just under the slot) is the text object, or nothing.
unsafe extern "C" fn found(rax: u64, slot: *mut u64) {
    let (back, key, direct, place) = ASKED.with(|a| a.replace((0, 0, 0, 0)));
    // A dictionary as the game names one: a hash, and a number that is not -1.
    let dictionary = |d: u64| d as u32 != 0 && d >> 32 != 0xffff_ffff;
    // SAFETY: the stub's slot for the real return address, and the kept `rax` under it; the label's own
    // place for its dictionary, given to the finder for this; the game's function, its bytes checked.
    unsafe {
        *slot = back;
        if key == PRO_BUILDS {
            if let Some(d) = peek::<u64>(place).filter(|d| rax != 0 && pointer_ok(place) && dictionary(*d)) {
                DICTIONARY.store(d, Relaxed);
            }
        } else if let Some(object) = KEYS
            .iter()
            .position(|k| *k == key)
            .filter(|i| rax == 0 && OBJECTS[*i][0].load(Relaxed) != 0)
            .map(|i| OBJECTS[i].as_ptr() as u64)
            .or_else(|| super::stickers::label(key))
            .or_else(|| super::livery::label(key))
        {
            *slot.sub(1) = object;
            let d = DICTIONARY.load(Relaxed);
            if dictionary(d) && pointer_ok(place) {
                let keep: extern "C" fn(*mut u64, u64, u32) = std::mem::transmute((base() + KEEP) as usize);
                keep(place as *mut u64, d, 0);
            }
        }
    }
    #[cfg(feature = "shop-diag")]
    test::said(key, direct, rax);
    #[cfg(not(feature = "shop-diag"))]
    let _ = direct;
}

// ---- The row --------------------------------------------------------------------------------------------
/// A script array at `at`: its length and where its elements start.
pub(crate) fn array(at: u64) -> Option<(u32, u64)> {
    if !pointer_ok(at) {
        return None;
    }
    let len = peek::<u32>(at + 8)?;
    (len <= 64 && peek::<u32>(at + 12)? >= len).then_some((len, at + ARRAY_DATA))
}

/// The children of an answer of the tree's: each one's key, kind and flags, and where they are kept.
pub(crate) fn children(answer: u64) -> Option<Vec<(u64, [u32; 3])>> {
    let (len, at) = array(answer)?;
    (0..u64::from(len)).map(|i| {
        let child = peek::<u64>(at + 8 * i).filter(|c| pointer_ok(*c))?;
        Some((child + 8, peek::<[u32; 3]>(child + 8)?))
    }).collect()
}

/// Before the tree is asked: our row's children are asked as the "Wheel Kits" row's (one list), and that
/// list's as the wheel kits' (none).
fn node_pre(args: u64, argc: u32) {
    if argc < 2 || peek::<u32>(args) != Some(MENU) {
        return;
    }
    let Some(path) = peek::<u64>(args + 8) else { return };
    let Some((len, at)) = array(path) else { return };
    let key = |i: u64| peek::<u32>(at + 4 * i).unwrap_or(0);
    if !(2..=4).contains(&len) || key(0) != LOBBY || key(1) != PRO_BUILDS {
        return;
    }
    let row = key(2);
    let ours = ROWS.iter().any(|r| r.0 == row) && row_on(row);
    let asked = match len {
        2 => 1,
        3 if ours => 2,
        4 if ours && key(3) == category_of(row) => 3,
        _ => return,
    };
    // SAFETY: the script's own path, read just above; set back after the call.
    unsafe {
        if asked >= 2 {
            ((at + 8) as *mut u32).write_unaligned(WHEEL_KITS);
        }
        if asked == 3 {
            ((at + 12) as *mut u32).write_unaligned(WHEEL_KIT);
        }
    }
    NODE.with(|n| n.set((asked, path, row)));
}

/// After the tree is asked: the path as it was; the tab is given our row after its own; our row's list is
/// our category's.
fn node_post(args: u64, ret: u64, retc: u32) {
    let (asked, path, row) = NODE.with(|n| n.replace((0, 0, 0)));
    if asked == 0 {
        return;
    }
    let at = path + ARRAY_DATA;
    // SAFETY: the script's path, changed before this call.
    unsafe {
        if asked >= 2 {
            ((at + 8) as *mut u32).write_unaligned(row);
        }
        if asked == 3 {
            ((at + 12) as *mut u32).write_unaligned(category_of(row));
        }
    }
    if ret == 0 || retc == 0 {
        return;
    }
    let answer = peek::<u64>(ret).unwrap_or(0);
    match asked {
        1 => {
            if let Some(ours) = with_row(args, path, answer) {
                // SAFETY: the native's answer slot, the interpreter's, right after the call.
                unsafe { (ret as *mut u64).write_unaligned(ours) };
            }
        }
        2 => {
            if let Some([(at, [WHEEL_KIT, ..])]) = children(answer).as_deref() {
                // SAFETY: the child just made for this answer, read just above.
                unsafe { (*at as *mut u32).write_unaligned(category_of(row)) };
            }
        }
        _ => {}
    }
}

/// The tab's rows (two) and ours after them: the game's answer for a node with as many rows, each made one
/// of these. Nothing when the game has no such answer, or with both rows off.
fn with_row(args: u64, path: u64, answer: u64) -> Option<u64> {
    let rows = children(answer)?;
    let (_, last) = *rows.last()?;
    let our_rows: Vec<u32> = ROWS.iter().map(|r| r.0).filter(|r| row_on(*r)).collect();
    if our_rows.is_empty() || rows.len() != 2 || rows.iter().any(|(_, r)| ROWS.iter().any(|o| o.0 == r[0])) {
        return None;
    }
    let node = match our_rows.len() {
        1 => THREE_ROWS,
        2 => FOUR_ROWS,
        3 => FIVE_ROWS,
        _ => SIX_ROWS,
    };
    // Our path: the first words of the script's (what an array of numbers is), then the node's keys.
    for i in 0..5 {
        OUR_PATH[i].store(peek::<u64>(path + 8 * i as u64)?, Relaxed);
    }
    let n = node.len() as u64;
    OUR_PATH[1].store(n | n << 32, Relaxed);
    OUR_PATH[5].store(u64::from(node[0]) | u64::from(node[1]) << 32, Relaxed);
    OUR_PATH[6].store(u64::from(node[2]), Relaxed);
    let mut call = [peek::<u64>(args)?, OUR_PATH.as_ptr() as u64, peek::<u64>(args + 16).unwrap_or(0)];
    let ours = super::shop::call_with(base() + u64::from(TREE), &mut call)[0];
    let made = children(ours)?;
    if made.len() != rows.len() + our_rows.len() {
        return None;
    }
    let wanted = rows.iter().map(|(_, r)| *r).chain(our_rows.iter().map(|&k| [k, last[1], last[2]]));
    for ((at, _), row) in made.iter().zip(wanted) {
        // SAFETY: the children just made for our call, read just above.
        unsafe { (*at as *mut [u32; 3]).write_unaligned(row) };
    }
    Some(ours)
}

// ---- The garage's questions -----------------------------------------------------------------------------
pub(crate) fn in_shop() -> bool {
    super::shop::running().0 == super::shop::WORLDSHOPS
}

/// Whether the wheel kits being listed now are for the garage's first look through the car's kit.
pub(crate) fn first_look() -> bool {
    FIRST_LOOK.with(|f| f.get())
}

/// Before a native call: the tree's.
pub(crate) fn native_pre(handler: u32, args: u64, argc: u32) {
    if HOOKED.load(Relaxed) != 1 {
        return;
    }
    if TEXT_HOOKED.load(Relaxed) == 0 && in_shop() {
        hook_text();
    }
    let kit_asked = ASKED_KIT.with(|a| a.replace(handler == IN_SLOT as u32 && argc >= 3 && peek::<u32>(args + 16) == Some(WHEEL_KIT)));
    FIRST_LOOK.with(|f| f.set(kit_asked && handler == LIST));
    if handler == TREE && args != 0 && in_shop() {
        node_pre(args, argc);
    }
    if (handler == ADD || handler == REMOVE) && argc >= 3 && args != 0 && OURS.load(Relaxed) && in_shop() {
        // SAFETY: the call's own arguments, the interpreter's: the vehicle is made none.
        unsafe { (args as *mut [u64; 2]).write_unaligned([0; 2]) };
    }
}

/// An entry's parts, just answered: the list becomes all the car has on (the game's own list of it, made
/// in the answer's place), so that the garage finds the entry on the car already: showing it changes
/// nothing, and it reads "Applied" with no price.
fn own_parts(out: u64) {
    let b = base();
    let Some(asked) = peek::<u64>(out) else { return };
    let vehicle = super::shop::call_with(b + LAST_VEHICLE, &mut [0; 2]);
    if vehicle[0] == 0 {
        return;
    }
    super::shop::call_with(b + INSTALLED, &mut [vehicle[0], vehicle[1], out]);
    let list = peek::<u64>(out).filter(|l| pointer_ok(*l));
    let len = list.and_then(|l| peek::<u32>(l + 8)).filter(|n| *n <= 1024);
    #[cfg(feature = "shop-diag")]
    tracing::info!(?len, first = ?list.and_then(|l| peek::<[u32; 8]>(l + ARRAY_DATA)).map(|f| f.map(|k| format!("{k:08x}"))), "ride height: the car's own parts given");
    if len.is_none() {
        // SAFETY: the script's own slot for the answer, read just above: the answer as it was.
        unsafe { (out as *mut u64).write_unaligned(asked) };
    }
}

/// A price just answered: every amount of it is made nothing.
fn free(out: u64) {
    let Some(list) = peek::<u64>(out + 0x10).filter(|l| pointer_ok(*l)) else { return };
    let (Some(len), Some(size)) = (peek::<u32>(list + 8), peek::<u32>(list + 0x10)) else { return };
    if len > 8 || !(8..=64).contains(&size) || peek::<u32>(list + 12).is_none_or(|cap| cap < len) {
        return;
    }
    for i in 0..u64::from(len) {
        let amount = list + ARRAY_DATA + u64::from(size) * i + 4;
        #[cfg(feature = "shop-diag")]
        tracing::info!(i, size, currency = format_args!("{:08x}", peek::<u32>(amount - 4).unwrap_or(0)), amount = peek::<u32>(amount), "ride height: a price made nothing");
        // SAFETY: an element of the list just made for this call, within its length.
        unsafe { (amount as *mut u32).write_unaligned(0) };
    }
}

/// After a native call.
pub(crate) fn native_post(handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
    if HOOKED.load(Relaxed) != 1 {
        return;
    }
    model_now();
    #[cfg(feature = "shop-diag")]
    test::asked();
    if WRITTEN.swap(false, Relaxed) {
        wake();
    }
    if !in_shop() {
        return;
    }
    SHOP_AT.store(ms(), Relaxed);
    let arg = |i: u64| if (i as u32) < argc && args != 0 { peek::<u64>(args + 8 * i).unwrap_or(0) } else { 0 };
    match handler {
        TREE => node_post(args, ret, retc),
        PARTS => {
            if ENTRIES.iter().position(|k| *k == arg(0) as u32).is_some_and(active) {
                own_parts(arg(1));
            }
        }
        VIEWER => {
            SHOWN.store(false, Relaxed);
            OURS.store(false, Relaxed);
        }
        SHOWS => match ENTRIES.iter().position(|k| *k == arg(0) as u32) {
            Some(end) => {
                END.store(end as u8, Relaxed);
                SHOWN.store(true, Relaxed);
                OURS.store(true, Relaxed);
            }
            None => {
                SHOWN.store(false, Relaxed);
                OURS.store(false, Relaxed);
            }
        },
        #[cfg(feature = "shop-diag")]
        COST if test::FREE.load(Relaxed) != 1 => {}
        COST if ENTRY_ITEMS.contains(&(arg(0) as u32)) => free(arg(2)),
        _ => {}
    }
}

/// The player's car is woken, on a script's turn (as the game's own natives that set a ride height do after
/// setting it): its body then settles at the height just written.
fn wake() {
    #[cfg(feature = "shop-diag")]
    if test::WAKES.load(Relaxed) == 0 {
        return;
    }
    let b = base();
    let vehicle = super::shop::call_with(b + LAST_VEHICLE, &mut [0; 2]);
    if vehicle[0] != 0 {
        super::shop::call_with(b + WAKE, &mut [vehicle[0], vehicle[1]]);
    }
}

/// The model of the player's car, asked of the game on a script's turn: now and then, and soon after the
/// car changes.
fn model_now() {
    let (now, car) = (ms(), CAR.load(Relaxed));
    if car == 0 {
        return;
    }
    let known = MODEL_CAR.load(Relaxed) == car;
    let wait = if known { 5000 } else { 400 };
    if now < MODEL_AT.load(Relaxed) + wait || !known && now < CAR_SINCE.load(Relaxed) + 1500 {
        return;
    }
    MODEL_AT.store(now, Relaxed);
    let b = base();
    let vehicle = super::shop::call_with(b + LAST_VEHICLE, &mut [0; 2]);
    let kit = if vehicle[0] != 0 { super::shop::call_with(b + VEHICLE_KIT, &mut [vehicle[0], vehicle[1], 0, 0])[0] as u32 } else { 0 };
    if kit != MODEL.load(Relaxed) || !known {
        let kept = |m: &Mutex<Option<HashMap<u32, (i32, i32)>>>| m.lock().ok().and_then(|s| s.as_ref().and_then(|s| s.get(&kit).copied())).unwrap_or((0, 0));
        let ((front, rear), (axle_front, axle_rear)) = (kept(&SAVED), kept(&SAVED_AXLES));
        for (saved, shown, set) in [(&SAVED_CAMBER, &CAMBER, &SET_CAMBER), (&SAVED_SPACE, &SPACE, &SET_SPACE)] {
            let (f, r) = kept(saved);
            for (i, v) in [f, r].into_iter().enumerate() {
                shown[i].store(v, Relaxed);
                set[i].store(v, Relaxed);
            }
        }
        MODEL_CAR.store(0, Relaxed);
        FRONT.store(front, Relaxed);
        REAR.store(rear, Relaxed);
        SET_FRONT.store(front, Relaxed);
        SET_REAR.store(rear, Relaxed);
        AXLE_FRONT.store(axle_front, Relaxed);
        AXLE_REAR.store(axle_rear, Relaxed);
        SET_AXLE_FRONT.store(axle_front, Relaxed);
        SET_AXLE_REAR.store(axle_rear, Relaxed);
        MODEL.store(kit, Relaxed);
        #[cfg(feature = "shop-diag")]
        tracing::info!(model = format_args!("{kit:08x}"), front, rear, "ride height: the player's car");
    }
    MODEL_CAR.store(car, Relaxed);
}

// ---- The buttons ----------------------------------------------------------------------------------------
/// Whether one of the entries is on screen (the garage's script alive, and an entry the last item it
/// showed).
pub(crate) fn shown() -> bool {
    SHOWN.load(Relaxed) && ms() < SHOP_AT.load(Relaxed) + 700
}

fn nudge(by: i32) {
    if MODEL.load(Relaxed) == 0 {
        return;
    }
    let end = END.load(Relaxed);
    let moved = |v: &AtomicI32, low: i32, high: i32| v.store((v.load(Relaxed) + by).clamp(low, high), Relaxed);
    match end {
        3 => moved(&AXLE_FRONT, -AXLE_MOST, AXLE_MOST),
        4 => moved(&AXLE_REAR, -AXLE_MOST, AXLE_MOST),
        5 | 6 => {
            let v = &CAMBER[usize::from(end - 5)];
            v.store((v.load(Relaxed) + by * CAMBER_PRESS).clamp(-CAMBER_MOST, CAMBER_MOST), Relaxed);
        }
        7 | 8 => moved(&SPACE[usize::from(end - 7)], -SPACE_MOST, SPACE_MOST),
        _ => {
            if end != 1 {
                moved(&FRONT, LOWEST, HIGHEST);
            }
            if end != 0 {
                moved(&REAR, LOWEST, HIGHEST);
            }
        }
    }
}

/// The figures shown are set: kept for the model, and on the car from now on.
fn confirm() {
    if MODEL.load(Relaxed) == 0 {
        return;
    }
    let end = usize::from(END.load(Relaxed));
    let was = active(end);
    if end >= 5 {
        let path: fn() -> Option<std::path::PathBuf> = if end < 7 { camber_file } else { space_file };
        let (shown, set, saved) = if end < 7 { (&CAMBER, &SET_CAMBER, &SAVED_CAMBER) } else { (&SPACE, &SET_SPACE, &SAVED_SPACE) };
        for i in 0..2 {
            set[i].store(shown[i].load(Relaxed), Relaxed);
        }
        keep(saved, (set[0].load(Relaxed), set[1].load(Relaxed)), path);
    } else if end >= 3 {
        SET_AXLE_FRONT.store(AXLE_FRONT.load(Relaxed), Relaxed);
        SET_AXLE_REAR.store(AXLE_REAR.load(Relaxed), Relaxed);
        remember_axles();
    } else {
        SET_FRONT.store(FRONT.load(Relaxed), Relaxed);
        SET_REAR.store(REAR.load(Relaxed), Relaxed);
        remember();
    }
    if active(end) != was {
        look_again();
    }
}

/// An arrow key pressed and let go, as the keyboard's; only while the game's window is the one in front.
fn tap(vk: u16) -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let send = |up: u32| {
        // SAFETY: plain calls; one keyboard event.
        unsafe {
            let ki = KEYBDINPUT { wVk: vk, wScan: MapVirtualKeyW(u32::from(vk), 0) as u16, dwFlags: KEYEVENTF_EXTENDEDKEY | up, time: 0, dwExtraInfo: 0 };
            SendInput(1, &INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }, std::mem::size_of::<INPUT>() as i32) == 1
        }
    };
    let mut pid = 0u32;
    // SAFETY: plain calls.
    let front = unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == GetCurrentProcessId()
    };
    if !front || !send(0) {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    send(KEYEVENTF_KEYUP)
}

/// Pad buttons the game is given as held, and until when (ms): the pad's way of [`tap`].
static PAD_TAP: AtomicU32 = AtomicU32::new(0);
static PAD_TAP_UNTIL: AtomicU64 = AtomicU64::new(0);

/// The buttons to add to what the game gets from the pad in use.
pub(crate) fn pad_tap() -> u32 {
    if ms() < PAD_TAP_UNTIL.load(Relaxed) {
        PAD_TAP.load(Relaxed)
    } else {
        0
    }
}

/// The garage is shown the next entry and then this one again, as by left and right (the pad's when the
/// pad set the heights, else the keyboard's), so that it writes this one's line anew. It waits for the
/// button that set them to be let go: the garage must not take it for the next entry.
fn look_again() {
    let end = END.load(Relaxed);
    let by_pad = PAD_HELD.load(Relaxed) & SET != 0;
    AGAIN_END.store(end, Relaxed);
    AGAIN_UNTIL.store(ms() + 5000, Relaxed);
    std::thread::spawn(move || {
        let nap = |ms: u64| std::thread::sleep(std::time::Duration::from_millis(ms));
        for _ in 0..100 {
            if (PAD_HELD.load(Relaxed) | KEYS_HELD.load(Relaxed)) & SET == 0 {
                break;
            }
            nap(15);
        }
        nap(150);
        let wait = |shown: bool| {
            for _ in 0..80 {
                if (END.load(Relaxed) == end) == shown {
                    return true;
                }
                nap(15);
            }
            false
        };
        let go = |right: bool, shown: bool| {
            use super::pad::{LEFT, RIGHT};
            if by_pad {
                PAD_TAP.store(if right { RIGHT } else { LEFT }, Relaxed);
                PAD_TAP_UNTIL.store(ms() + 70, Relaxed);
                if wait(shown) {
                    return true;
                }
            }
            tap(if right { 0x27 } else { 0x25 }) && wait(shown)
        };
        // The next entry is to the right, but for the last of a row's.
        let last = matches!(end, 2 | 4 | 6 | 8);
        if self::shown() && go(!last, false) {
            nap(150);
            go(last, true);
        }
        AGAIN_UNTIL.store(ms() + 150, Relaxed);
    });
}

#[derive(Clone, Copy)]
struct Held {
    last: u32,
    again: u64,
}

static HELD: Mutex<Held> = Mutex::new(Held { last: 0, again: 0 });
/// Up, down, set, back: as bits.
const UP: u32 = 1;
const DOWN: u32 = 2;
const SET: u32 = 4;
const BACK: u32 = 8;

/// The buttons held now (pad and keyboard together are fine: either moves it).
fn press(held: u32) {
    let now = ms();
    let Ok(mut h) = HELD.lock() else { return };
    let new = held & !h.last;
    if held != h.last {
        h.again = now + 400;
    }
    h.last = held;
    let repeat = new == 0 && held & (UP | DOWN) != 0 && now >= h.again;
    if repeat {
        h.again = now + 90;
    }
    let act = if repeat { held } else { new };
    drop(h);
    if now < AGAIN_UNTIL.load(Relaxed) {
        return;
    }
    if act & BACK != 0 {
        SHOWN.store(false, Relaxed);
        return;
    }
    if act & SET != 0 {
        confirm();
        return;
    }
    match act & (UP | DOWN) {
        UP => nudge(1),
        DOWN => nudge(-1),
        _ => {}
    }
}

static PAD_HELD: AtomicU32 = AtomicU32::new(0);
static KEYS_HELD: AtomicU32 = AtomicU32::new(0);

/// A pad's buttons; returns those an entry takes while it is shown (up, down), for the gearbox to leave
/// alone.
pub(crate) fn pad(bits: u32) -> u32 {
    use super::pad::{A, B, DOWN as PAD_DOWN, UP as PAD_UP};
    if !shown() {
        PAD_HELD.store(0, Relaxed);
        return 0;
    }
    let pick = |bit: u32, to: u32| if bits & bit != 0 { to } else { 0 };
    let held = pick(PAD_UP, UP) | pick(PAD_DOWN, DOWN) | pick(A, SET) | pick(B, BACK);
    PAD_HELD.store(held, Relaxed);
    press(held | KEYS_HELD.load(Relaxed));
    PAD_UP | PAD_DOWN
}

/// The keyboard: up, down, the keys that set the heights shown, and those that leave the viewer.
pub(crate) fn keys(up: bool, down: bool, set: bool, back: bool) {
    if !shown() {
        KEYS_HELD.store(0, Relaxed);
        return;
    }
    let held = u32::from(up) * UP | u32::from(down) * DOWN | u32::from(set) * SET | u32::from(back) * BACK;
    KEYS_HELD.store(held, Relaxed);
    press(held | PAD_HELD.load(Relaxed));
}

// ---- The car --------------------------------------------------------------------------------------------
/// A car's wheels as last left: the game's own offset of each, and the offset written.
#[derive(Clone, Copy)]
struct Wheels {
    car: u64,
    own: [f32; 8],
    set: [f32; 8],
}

/// The cars moved lately (a car left and come back to still has our offsets in its wheels).
static MOVED: Mutex<Vec<Wheels>> = Mutex::new(Vec::new());

/// The game's own offset now: the one kept while the wheel still holds what was written, else what the
/// wheel holds (first seen, or the game wrote a new one: another wheel kit).
fn own_offset(kept: Option<(f32, f32)>, now: f32) -> f32 {
    match kept {
        Some((own, set)) if (now - set).abs() <= 1e-5 => own,
        _ => now,
    }
}

/// On the player's drivetrain update: the model's heights are added to the wheels' own.
pub(crate) fn step(drivetrain: u64) {
    let Some(holder) = peek::<u64>(drivetrain + 8).filter(|h| pointer_ok(*h)) else { return };
    let Some(first) = peek::<u64>(holder + 0x2e8).filter(|w| pointer_ok(*w)) else { return };
    if CAR.swap(first, Relaxed) != first {
        CAR_SINCE.store(ms(), Relaxed);
        #[cfg(feature = "shop-diag")]
        tracing::info!(first = format_args!("{first:x}"), "ride height: the knob's car changed");
    }
    if MODEL_CAR.load(Relaxed) != first || MODEL.load(Relaxed) == 0 {
        return;
    }
    if !shown() {
        // A preview left without being set: the car is as it was.
        FRONT.store(SET_FRONT.load(Relaxed), Relaxed);
        REAR.store(SET_REAR.load(Relaxed), Relaxed);
        AXLE_FRONT.store(SET_AXLE_FRONT.load(Relaxed), Relaxed);
        AXLE_REAR.store(SET_AXLE_REAR.load(Relaxed), Relaxed);
        for i in 0..2 {
            CAMBER[i].store(SET_CAMBER[i].load(Relaxed), Relaxed);
            SPACE[i].store(SET_SPACE[i].load(Relaxed), Relaxed);
        }
    }
    axles(first);
    // The camber and the spacing, with the wheel position's switch: off, the wheels go back to their own.
    let on = AXLES_ON.load(Relaxed);
    let figure = |v: &AtomicI32, per: f32| if on { v.load(Relaxed) as f32 / per } else { 0.0 };
    let camber = (figure(&CAMBER[0], 10.0), figure(&CAMBER[1], 10.0));
    let spacing = (figure(&SPACE[0], 100.0), figure(&SPACE[1], 100.0));
    if super::camber::step(first, holder, fragment(first), camber, spacing, ms()) {
        WRITTEN.store(true, Relaxed);
    }
    let (front, rear) = if HEIGHT_ON.load(Relaxed) { (FRONT.load(Relaxed), REAR.load(Relaxed)) } else { (0, 0) };
    let Ok(mut moved) = MOVED.lock() else { return };
    let at = moved.iter().position(|w| w.car == first);
    // Untouched cars stay so; one that was moved is followed back to its own heights.
    if front == 0 && rear == 0 && at.is_none() {
        return;
    }
    let kept = at.map(|i| moved[i]);
    let now_ms = ms();
    let reach = reach(now_ms.saturating_sub(STEPPED.swap(now_ms, Relaxed)));
    let mut wheels = Wheels { car: first, own: [0.0; 8], set: [0.0; 8] };
    let count = peek::<i32>(holder + 0x64).unwrap_or(0).clamp(0, 8) as usize;
    for i in 0..count {
        let Some(wheel) = peek::<u64>(holder + 0x2e8 + 8 * i as u64).filter(|w| pointer_ok(*w)) else { continue };
        let (Some(susp), Some(ahead)) = (peek::<u64>(wheel + 0x1180).filter(|s| pointer_ok(*s)), peek::<f32>(wheel + 0x1204)) else { continue };
        let Some(now) = peek::<f32>(susp + 0x48).filter(|v| v.is_finite()) else { continue };
        let own = own_offset(kept.map(|k| (k.own[i], k.set[i])), now);
        #[cfg(feature = "shop-diag")]
        if let Some(k) = kept.filter(|k| (now - k.set[i]).abs() > 1e-5) {
            tracing::info!(i, now, set = k.set[i], own = k.own[i], front, rear, susp = format_args!("{susp:x}"), "ride height: the knob was written by the game");
        }
        let want = toward(now, own + offset(if ahead > 0.0 { front } else { rear }), reach);
        if (now - want).abs() > 1e-5 {
            // SAFETY: the game's own setter (its bytes checked when the row was offered), given the wheel's
            // suspension object, just read; the game calls it so on the vehicle's update, as this is.
            unsafe {
                let set: extern "C" fn(u64, f32) = std::mem::transmute((base() + SET_OFFSET) as usize);
                #[cfg(feature = "shop-diag")]
                let set: extern "C" fn(u64, f32) = if test::SETTER.load(Relaxed) == 0 { test::bare } else { set };
                set(susp, want);
            }
            WRITTEN.store(true, Relaxed);
        }
        wheels.own[i] = own;
        wheels.set[i] = want;
    }
    match at {
        Some(i) => moved[i] = wheels,
        None => {
            if moved.len() >= 16 {
                moved.remove(0);
            }
            moved.push(wheels);
        }
    }
}

/// How far an offset may go in a step that comes so many milliseconds after the last one (a long gap,
/// as after a pause, counts as a short one).
fn reach(gap_ms: u64) -> f32 {
    RATE * gap_ms.min(50) as f32 / 1000.0
}

/// The offset to write now: the wanted one, or as near to it as one step reaches.
fn toward(now: f32, want: f32, reach: f32) -> f32 {
    if (want - now).abs() <= reach { want } else { now + reach.copysign(want - now) }
}

/// The suspension's offset for a height in centimetres (metres, more is higher).
fn offset(cm: i32) -> f32 {
    cm.clamp(LOWEST, HIGHEST) as f32 / 100.0
}

// ---- The wheel position ---------------------------------------------------------------------------------
// A car's wheels hang from bones of its model's skeleton: each wheel's line of bones (wheel, camber, ...)
// starts at a bone under the first one, the chassis ("suspension_f" and "suspension_r" on the Hellion),
// whose position along the car (`y`, metres, more is further forward) is where that axle is. The game
// reads it every frame, for the wheels drawn and for their physics alike, so moving it moves the axle
// (seen: the front's 40 cm forward made the wheelbase 3.46 m from 3.06 m, drawn and driven). The skeleton
// is the model's, in its fragment, so every car of the model has it: it is kept per model, as the
// heights are, in `%LOCALAPPDATA%\ManualVI\axle.ini`.

/// The table of functions of a fragment (a model's body, skeleton and wheels as loaded).
const FRAGMENT_TABLE: u64 = 0x618_CD18;
/// How fast an axle is brought to its place, metres a second.
const AXLE_RATE: f32 = 0.5;
static AXLE_STEPPED: AtomicU64 = AtomicU64::new(0);

/// The axle bones of the fragment last looked at: each one's place for its position along the car, and
/// whether it is the front's.
struct AxleBones {
    fragment: u64,
    bones: Vec<(u64, bool)>,
}
static AXLE_BONES: Mutex<AxleBones> = Mutex::new(AxleBones { fragment: 0, bones: Vec::new() });
/// The bones moved: the place, the model's own position, and the one written.
static AXLES_MOVED: Mutex<Vec<(u64, f32, f32)>> = Mutex::new(Vec::new());

/// The fragment of the car whose first wheel this is: the wheel's entity (`+0x1160`), its model (`+0x28`),
/// the model's fragment (`+0x140`), known by its table of functions.
fn fragment(first: u64) -> Option<u64> {
    let entity = peek::<u64>(first + 0x1160).filter(|p| pointer_ok(*p))?;
    let model = peek::<u64>(entity + 0x28).filter(|p| pointer_ok(*p))?;
    let fragment = peek::<u64>(model + 0x140).filter(|p| pointer_ok(*p))?;
    (peek::<u64>(fragment)? == base() + FRAGMENT_TABLE).then_some(fragment)
}

/// The bones that carry the axles: for each of the four wheels, the bone of its line that hangs from the
/// chassis. The skeleton: fragment `+0x18` drawable, `+0x18` skeleton; its bones at `+0x28`, as many as
/// the `u16` at `+0x6c`, each 0x50 bytes: position at `+0x10`, name at `+0x30`, parent (`i16`) at `+0x46`.
/// None unless the front's and the rear's are others, and at most two each.
fn find_axle_bones(fragment: u64) -> Vec<(u64, bool)> {
    let found = || -> Option<Vec<(u64, bool)>> {
        let drawable = peek::<u64>(fragment + 0x18).filter(|p| pointer_ok(*p))?;
        let skeleton = peek::<u64>(drawable + 0x18).filter(|p| pointer_ok(*p))?;
        let bones = peek::<u64>(skeleton + 0x28).filter(|p| pointer_ok(*p))?;
        let count = u64::from(peek::<u16>(skeleton + 0x6c)?);
        if count == 0 || count > 2048 {
            return None;
        }
        let bone = |i: u64| bones + i * 0x50;
        let parent = |i: u64| peek::<i16>(bone(i) + 0x46);
        let (mut front, mut rear) = (Vec::new(), Vec::new());
        for i in 0..count {
            // (A name is characters: where it starts is not a multiple of 8.)
            let Some(name) = peek::<u64>(bone(i) + 0x30).filter(|p| pointer_ok(*p & !7)).and_then(peek::<[u8; 9]>) else { continue };
            let ahead = match &name {
                b"wheel_lf\0" | b"wheel_rf\0" => true,
                b"wheel_lr\0" | b"wheel_rr\0" => false,
                _ => continue,
            };
            // Up its line, to the bone under the chassis.
            let mut at = i;
            for _ in 0..64 {
                let p = parent(at)?;
                if p <= 0 {
                    break;
                }
                at = p as u64;
                if at >= count {
                    return None;
                }
            }
            if at == 0 || parent(at)? != 0 {
                return None;
            }
            let list = if ahead { &mut front } else { &mut rear };
            if !list.contains(&at) {
                list.push(at);
            }
        }
        if front.is_empty() || rear.is_empty() || front.len() > 2 || rear.len() > 2 || front.iter().any(|f| rear.contains(f)) {
            return None;
        }
        Some(front.iter().map(|&i| (bone(i) + 0x14, true)).chain(rear.iter().map(|&i| (bone(i) + 0x14, false))).collect())
    };
    found().unwrap_or_default()
}

/// On the player's drivetrain update: the model's wheel positions are added to its axles' own.
fn axles(first: u64) {
    let (front, rear) = if AXLES_ON.load(Relaxed) { (AXLE_FRONT.load(Relaxed), AXLE_REAR.load(Relaxed)) } else { (0, 0) };
    let Ok(mut moved) = AXLES_MOVED.lock() else { return };
    // Nothing asked and nothing moved: the bones are not looked for.
    if front == 0 && rear == 0 && moved.is_empty() {
        return;
    }
    let Some(fragment) = fragment(first) else { return };
    let Ok(mut known) = AXLE_BONES.lock() else { return };
    if known.fragment != fragment {
        known.bones = find_axle_bones(fragment);
        known.fragment = fragment;
        tracing::info!(fragment = format_args!("{fragment:x}"), bones = known.bones.len(), "wheel position: the car's axles");
    }
    let now_ms = ms();
    let gap = now_ms.saturating_sub(AXLE_STEPPED.swap(now_ms, Relaxed)).min(50);
    let reach = AXLE_RATE * gap as f32 / 1000.0;
    for &(at, ahead) in &known.bones {
        let Some(now) = peek::<f32>(at).filter(|v| v.is_finite() && v.abs() < 20.0) else { continue };
        let kept = moved.iter().position(|m| m.0 == at);
        let own = own_offset(kept.map(|i| (moved[i].1, moved[i].2)), now);
        let want = toward(now, own + (if ahead { front } else { rear }) as f32 / 100.0, reach);
        if (now - want).abs() > 1e-5 {
            // SAFETY: the bone's position in the model's fragment, read just above (writable data, read by
            // the game each frame).
            unsafe { (at as *mut f32).write_volatile(want) };
            WRITTEN.store(true, Relaxed);
        }
        match kept {
            Some(i) => moved[i] = (at, own, want),
            None => moved.push((at, own, want)),
        }
    }
    // A bone back at its own place is no longer followed.
    moved.retain(|m| (m.1 - m.2).abs() > 1e-5);
    if moved.len() > 64 {
        moved.remove(0);
    }
}

// ---- Kept between games ---------------------------------------------------------------------------------
fn file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("height.ini"))
}

fn axle_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("axle.ini"))
}

/// Tenths of a degree, front and rear.
fn camber_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("camber.ini"))
}

/// Centimetres out, front and rear.
fn space_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("spacing.ini"))
}

/// A line per model: `<model, hex>=<front> <rear>` (centimetres).
fn parse(text: &str) -> HashMap<u32, (i32, i32)> {
    parse_in(text, LOWEST, HIGHEST)
}

/// The same, each figure kept within `low..=high`.
fn parse_in(text: &str, low: i32, high: i32) -> HashMap<u32, (i32, i32)> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once('=')?;
            let mut v = v.split_whitespace().map(|x| x.parse::<i32>().ok());
            let (front, rear) = (v.next()??, v.next()??);
            Some((u32::from_str_radix(k.trim(), 16).ok()?, (front.clamp(low, high), rear.clamp(low, high))))
        })
        .collect()
}

fn written(all: &HashMap<u32, (i32, i32)>) -> String {
    let mut lines: Vec<_> = all.iter().filter(|(_, v)| **v != (0, 0)).map(|(k, (f, r))| format!("{k:08x}={f} {r}\r\n")).collect();
    lines.sort();
    lines.concat()
}

fn load() {
    let all = file().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default();
    if let Ok(mut s) = SAVED.lock() {
        *s = Some(all);
    }
    let axles = axle_file().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse_in(&t, -AXLE_MOST, AXLE_MOST)).unwrap_or_default();
    if let Ok(mut s) = SAVED_AXLES.lock() {
        *s = Some(axles);
    }
    let read = |path: fn() -> Option<std::path::PathBuf>, most: i32| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse_in(&t, -most, most)).unwrap_or_default();
    if let Ok(mut s) = SAVED_CAMBER.lock() {
        *s = Some(read(camber_file, CAMBER_MOST));
    }
    if let Ok(mut s) = SAVED_SPACE.lock() {
        *s = Some(read(space_file, SPACE_MOST));
    }
}

/// The model's heights into the table and the file.
fn remember() {
    keep(&SAVED, (SET_FRONT.load(Relaxed), SET_REAR.load(Relaxed)), file);
}

/// The model's wheel positions into the table and the file.
fn remember_axles() {
    keep(&SAVED_AXLES, (SET_AXLE_FRONT.load(Relaxed), SET_AXLE_REAR.load(Relaxed)), axle_file);
}

fn keep(saved: &Mutex<Option<HashMap<u32, (i32, i32)>>>, v: (i32, i32), path: fn() -> Option<std::path::PathBuf>) {
    let model = MODEL.load(Relaxed);
    let Ok(mut s) = saved.lock() else { return };
    let all = s.get_or_insert_with(HashMap::new);
    all.insert(model, v);
    let text = written(all);
    drop(s);
    std::thread::spawn(move || {
        if let Some(p) = path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
            let _ = std::fs::write(p, text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_goes_to_its_figure_a_step_at_a_time() {
        assert_eq!(reach(0), 0.0);
        assert!((reach(10) - 0.0025).abs() < 1e-7);
        assert_eq!(reach(5_000), reach(50));
        assert!((toward(0.0, 0.25, 0.01) - 0.01).abs() < 1e-7);
        assert!((toward(0.0, -0.15, 0.01) + 0.01).abs() < 1e-7);
        assert_eq!(toward(0.245, 0.25, 0.01), 0.25);
        assert_eq!(toward(0.1, 0.1, 0.0), 0.1);
        assert_eq!(toward(0.1, 0.2, 0.0), 0.1);
    }

    #[test]
    fn offset_is_metres_and_more_is_higher() {
        assert_eq!(offset(0), 0.0);
        assert!((offset(10) - 0.10).abs() < 1e-6);
        assert!((offset(-10) + 0.10).abs() < 1e-6);
        assert!((offset(99) - 0.25).abs() < 1e-6);
        assert!((offset(-99) + 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_games_own_offset_is_kept_until_the_game_writes_another() {
        // First seen: what the wheel holds is the game's.
        assert_eq!(own_offset(None, -0.03), -0.03);
        // Still what we wrote: the game's is the one kept.
        assert_eq!(own_offset(Some((-0.03, -0.13)), -0.13), -0.03);
        // The game wrote a new one (another wheel kit): that is its own now.
        assert_eq!(own_offset(Some((-0.03, -0.13)), 0.05), 0.05);
    }

    #[test]
    fn file_round_trips_and_skips_what_it_cannot_read() {
        let all = parse("e5ed040f=3 -2\r\nrubbish\r\n0000abcd=40 0\r\n12345678=0 0\r\nzz=1 1\r\n1=2\r\n");
        assert_eq!(all.get(&0xe5ed040f), Some(&(3, -2)));
        assert_eq!(all.get(&0xabcd), Some(&(25, 0)));
        assert_eq!(all.len(), 3);
        assert_eq!(written(&all), "0000abcd=25 0\r\ne5ed040f=3 -2\r\n");
    }
}

/// Test only: every text asked for, once a key, into `manual6-textlog.txt`; a mod key added to the wheel kits.
#[cfg(feature = "shop-diag")]
pub(crate) mod test {
    use super::super::peek;
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    pub(crate) static LOG: AtomicU8 = AtomicU8::new(0);
    /// How the entries' price is answered: 0 the game's, 1 nothing.
    pub(crate) static FREE: AtomicU8 = AtomicU8::new(1);
    /// How the offset is written: 1 by the game's setter, 0 bare.
    pub(crate) static SETTER: AtomicU8 = AtomicU8::new(1);

    /// The offset written bare, as the mod first did.
    pub(super) extern "C" fn bare(susp: u64, offset: f32) {
        // SAFETY: the wheel's suspension object, read by the caller.
        unsafe { ((susp + 0x48) as *mut f32).write_unaligned(offset) };
    }

    /// Whether the car is woken after a height is written: 1 yes, 0 no.
    pub(crate) static WAKES: AtomicU8 = AtomicU8::new(1);
    /// A native asked for by a pin, called on the next script's turn: 1 wake, 2 on the ground, 3 freeze,
    /// 4 let go.
    pub(crate) static ASK: AtomicU8 = AtomicU8::new(0);

    pub(super) fn asked() {
        let ask = ASK.swap(0, Relaxed);
        if ask == 0 {
            return;
        }
        let b = super::base();
        let v = super::super::shop::call_with(b + super::LAST_VEHICLE, &mut [0; 2]);
        let r = match ask {
            1 => super::super::shop::call_with(b + super::WAKE, &mut [v[0], v[1]]),
            2 => super::super::shop::call_with(b + 0x4A9_4020, &mut [v[0], v[1], 0, 0, 0]),
            3 => super::super::shop::call_with(b + 0x3C0_8A00, &mut [v[0], v[1], 1]),
            _ => super::super::shop::call_with(b + 0x3C0_8A00, &mut [v[0], v[1], 0]),
        };
        tracing::info!(ask, vehicle = format_args!("{:x},{:x}", v[0], v[1]), ret = r[0], "ride height: a native called by the test");
    }

    /// The heights set at once, as if set in the garage (not kept).
    pub(crate) fn height(front: i32, rear: i32) {
        super::FRONT.store(front, Relaxed);
        super::REAR.store(rear, Relaxed);
        super::SET_FRONT.store(front, Relaxed);
        super::SET_REAR.store(rear, Relaxed);
        tracing::info!(front, rear, "ride height: heights given by the test");
    }
    /// The camber (tenths of a degree) or the spacing (centimetres) set at once (not kept).
    pub(crate) fn wheels(camber: bool, front: i32, rear: i32) {
        let (shown, set) = if camber { (&super::CAMBER, &super::SET_CAMBER) } else { (&super::SPACE, &super::SET_SPACE) };
        for (i, v) in [front, rear].into_iter().enumerate() {
            shown[i].store(v, Relaxed);
            set[i].store(v, Relaxed);
        }
        tracing::info!(camber, front, rear, "camber: figures given by the test");
    }
    static SEEN: std::sync::Mutex<Option<std::collections::HashSet<(u32, u8)>>> = std::sync::Mutex::new(None);

    pub(crate) fn log(on: bool) {
        if let Ok(mut s) = SEEN.lock() {
            *s = Some(std::collections::HashSet::new());
        }
        LOG.store(u8::from(on), Relaxed);
        tracing::info!(on, "ride height: text log");
    }

    static NAT: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
    static NAT_ON: AtomicU8 = AtomicU8::new(0);

    /// Every native call of the garage's script while on; written when turned off.
    pub(crate) fn natlog(on: bool) {
        NAT_ON.store(u8::from(on), Relaxed);
        let Ok(mut n) = NAT.lock() else { return };
        if on {
            *n = Some(Vec::new());
        } else if let Some(lines) = n.take() {
            let _ = std::fs::write(super::super::shop_diag::logs().join("manual6-natlog.txt"), lines.join("\n"));
        }
        tracing::info!(on, "ride height: native log");
    }

    pub(crate) fn native(obj: u64, handler: u32, args: u64, ret: u64, argc: u32, retc: u32) {
        if NAT_ON.load(Relaxed) == 0 {
            return;
        }
        let Ok(mut n) = NAT.lock() else { return };
        let Some(lines) = n.as_mut() else { return };
        if lines.len() > 400_000 {
            return;
        }
        let frame = peek::<u64>(obj + 0x48).unwrap_or(0);
        let at = if frame != 0 { peek::<u64>(frame).unwrap_or(0).wrapping_sub(peek::<u64>(frame + 8).unwrap_or(0)) } else { 0 };
        let a: Vec<String> = (0..u64::from(argc.min(6))).map(|i| format!("{:x}", peek::<u64>(args + 8 * i).unwrap_or(0))).collect();
        let r: Vec<String> = (0..u64::from(retc.min(3))).map(|i| format!("{:x}", peek::<u64>(ret + 8 * i).unwrap_or(0))).collect();
        // What the mod natives' address arguments hold after the call.
        let mut held = String::new();
        if (0x4A7_0000..0x4AA_0000).contains(&handler) || (0x4BF_0000..0x4C0_0000).contains(&handler) || handler == 0x3E8_CFD0 {
            for i in 1..u64::from(argc.min(6)) {
                let p = peek::<u64>(args + 8 * i).unwrap_or(0);
                if p > 0x1_0000_0000 && p < 0x7fff_ffff_0000 && p & 7 == 0 && peek::<u64>(p).is_some() {
                    let q: Vec<String> = (0..10u64).map(|j| format!("{:x}", peek::<u64>(p + 8 * j).unwrap_or(0))).collect();
                    held.push_str(&format!(" [{i}: {}]", q.join(" ")));
                }
            }
        }
        // The menu tree's children: the path asked, and what the array returned holds.
        if handler == 0x3E8_DD30 {
            let good = |p: u64| p > 0x1_0000_0000 && p < 0x7fff_ffff_0000 && p & 3 == 0 && peek::<u64>(p).is_some();
            let path = peek::<u64>(args + 8).unwrap_or(0);
            if good(path) {
                let n = u64::from(peek::<u32>(path + 8).unwrap_or(0).min(12));
                let ints: Vec<String> = (0..n + 6).map(|j| format!("{:08x}", peek::<u32>(path + 0x10 + 4 * j).unwrap_or(0))).collect();
                held.push_str(&format!(" path[{}]", ints.join(" ")));
            }
            let arr = peek::<u64>(ret).unwrap_or(0);
            if good(arr) {
                let q: Vec<String> = (0..10u64).map(|j| format!("{:x}", peek::<u64>(arr + 8 * j).unwrap_or(0))).collect();
                held.push_str(&format!(" arr[{}]", q.join(" ")));
                for j in 2..10u64 {
                    let e = peek::<u64>(arr + 8 * j).unwrap_or(0);
                    if good(e) {
                        let d: Vec<String> = (0..6u64).map(|k| format!("{:08x}", peek::<u32>(e + 4 * k).unwrap_or(0))).collect();
                        held.push_str(&format!(" e{}@{e:x}[{}]", j - 2, d.join(" ")));
                    }
                }
            }
        }
        lines.push(format!("{} {handler:x} @{at:x} ({}) = {}{held}", super::super::ms(), a.join(","), r.join(",")));
    }

    pub(super) fn said(key: u32, direct: u8, object: u64) {
        let Ok(mut seen) = SEEN.lock() else { return };
        let Some(seen) = seen.as_mut() else { return };
        if seen.len() > 60_000 || !seen.insert((key, direct)) {
            return;
        }
        let chars = if object != 0 { peek::<u64>(object + 8).unwrap_or(0) } else { 0 };
        let mut text = Vec::new();
        if chars != 0 {
            for i in 0..160u64 {
                match peek::<u8>(chars + i) {
                    Some(0) | None => break,
                    Some(c) => text.push(c),
                }
            }
        }
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(super::super::shop_diag::logs().join("manual6-textlog.txt")) {
            let _ = writeln!(f, "{} {key:08x} {direct} {object:x} {}", super::super::ms(), String::from_utf8_lossy(&text));
        }
    }
}
