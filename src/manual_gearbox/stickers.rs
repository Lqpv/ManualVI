//! The user's own window stickers: two rows of the garage's Decals list, "Front Window Custom" and "Rear
//! Window Custom", whose stickers show pictures of the user's choice (their own files, or a text of theirs,
//! Arabic too, drawn by the overlay).
//!
//! **The pictures.** The game keeps its car stickers' pictures in its texture database
//! (`data\ttdb\vehicles\*.ttpf`): each picture one or two zlib pieces, read through DirectStorage (larp's,
//! `xcrdapi.dll`) as a sticker comes on a car. Some stickers are kept for the user ([`SLOTS`]: the front
//! strip "Elevated" and six rear strips, all 4:1 pictures of 256x64 that nearly every car's kit has). When
//! the game asks for one of their pieces and the user has a picture for that slot, the read is turned into a
//! copy from our memory: the user's picture made into the game's block format (BC7) and laid out the way the
//! GPU keeps it, each piece the same size and place as the game's. Those stickers draw their pictures as
//! colour layers; a slot with a picture of the user's is switched to full colour in the game's sticker
//! definitions (its look record: byte `+0x3a`, and its colours). The pictures come ready-sized as raw RGBA
//! (`%LOCALAPPDATA%\ManualVI\stickers\cache\<slot>.rgba`, written by the overlay's `Stickers.cs` from the
//! files in `stickers\front` and `stickers\rear`), with their names (`labels.txt`); they are read again when
//! they change. A picture the game has already read stays until the game reads it again (another car, or
//! the next start).
//!
//! **The rows.** Made as the ride height's row is (`susp.rs`): the Decals node is given two more children
//! ([`FRONT_ROW`], [`REAR_ROW`]; a node of five of the game's, [`FIVE_ROWS`], made to hold them), each asked
//! of the tree as the "Rear Window" row (one list), whose list is made a category of ours ([`FRONT_LIST`],
//! [`REAR_LIST`]); `kits.rs` gives those categories the slots' stickers. The stickers are the game's own, of
//! the car's own windscreen categories: fitting, previews, prices and "Applied" are the garage's. Their names
//! are the user's pictures' names (the text finder, through `susp.rs`).

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};

use super::{base, peek, pointer_ok};

/// DirectStorage request options (larp's `dstorage.rs`).
const ZLIB: u64 = 1;
const BCPACK: u64 = 0xf << 1;
const MEMORY_SOURCE: u64 = 1 << 22;

/// Where a picture's blocks lie in its texture: the GPU's "standard" tiles (4 KB tiles as larp's addrlib
/// lays them out, checked block by block against it; 64 KB tiles as the game's own big textures decode).
pub(crate) struct Shape {
    /// Picture size in pixels.
    w: u32,
    h: u32,
    /// The tile in blocks, and which offset bit each x / y bit of a block in its tile sets.
    tw: u32,
    th: u32,
    xbits: &'static [u32],
    ybits: &'static [u32],
    /// Per mip: offset, pitch in blocks, and for the small mips packed in the first tile, their place there.
    mips: &'static [(u32, u32, Option<(u32, u32)>)],
    /// The whole texture's bytes.
    size: usize,
    /// A block's bytes: 16 (BC7) or 8 (BC1).
    block: u32,
}

impl Shape {
    fn swizzle(&self, x: u32, y: u32) -> u32 {
        let mut o = 0;
        for (i, b) in self.xbits.iter().enumerate() {
            if x >> i & 1 != 0 {
                o |= b;
            }
        }
        for (i, b) in self.ybits.iter().enumerate() {
            if y >> i & 1 != 0 {
                o |= b;
            }
        }
        o
    }

    /// Byte offset of block (`bx`, `by`) of mip `mip`.
    pub(crate) fn offset(&self, mip: usize, bx: u32, by: u32) -> usize {
        let (at, pitch, tail) = self.mips[mip];
        match tail {
            Some((tx, ty)) => (self.swizzle(bx + tx, by + ty) * self.block) as usize,
            None => {
                let tiles_x = pitch.div_ceil(self.tw);
                let tile = (by / self.th) * tiles_x + bx / self.tw;
                (at + tile * self.tw * self.th * self.block + self.swizzle(bx % self.tw, by % self.th) * self.block) as usize
            }
        }
    }
}

/// BC7 256x64, 5 mips: every slot's picture.
static STRIP: Shape = Shape {
    w: 256,
    h: 64,
    tw: 16,
    th: 16,
    xbits: &[4, 8, 32, 128],
    ybits: &[1, 2, 16, 64],
    mips: &[(0x4000, 64, None), (0x2000, 32, None), (0x1000, 16, None), (0, 8, Some((8, 0))), (0, 4, Some((4, 8)))],
    size: 0x8000,
    block: 16,
};


/// BC7 2048x2048, 10 mips, in 64 KB tiles: a car's livery sheet ([`super::livery`]). The block order in a
/// tile, from the lowest address bit: x0 y0 x1 y1 y2 x2 y3 x3 y4 x4 y5 x5 (found on the game's own sheets,
/// which decode cleanly with it, the six small mips in the first tile too). Kept with its test for the cars
/// whose own picture is BC7, which the liveries do not cover yet.
#[cfg(test)]
pub(crate) static SHEET: Shape = Shape {
    w: 2048,
    h: 2048,
    tw: 64,
    th: 64,
    xbits: &[1, 4, 32, 128, 512, 2048],
    ybits: &[2, 8, 16, 64, 256, 1024],
    mips: &[
        (0x16_0000, 512, None),
        (0x6_0000, 256, None),
        (0x2_0000, 128, None),
        (0x1_0000, 64, None),
        (0, 32, Some((32, 0))),
        (0, 16, Some((0, 32))),
        (0, 8, Some((16, 0))),
        (0, 4, Some((0, 16))),
        (0, 2, Some((8, 0))),
        (0, 1, Some((4, 8))),
    ],
    size: 0x56_0000,
    block: 16,
};

/// BC1 2048x2048, 10 mips, in 64 KB tiles (128x64 blocks): a car's full-colour livery picture. The block
/// order in a tile, from the lowest address bit: x0 y0 x1 x2 y1 y2 x3 y3 x4 y4 x5 y5 x6 (the game's own
/// pictures decode cleanly with it, and it puts the seven small mips where the GPU's layout has them).
pub(crate) static PICTURE: Shape = Shape {
    w: 2048,
    h: 2048,
    tw: 128,
    th: 64,
    xbits: &[1, 4, 8, 64, 256, 1024, 4096],
    ybits: &[2, 16, 32, 128, 512, 2048],
    mips: &[
        (0xb_0000, 512, None),
        (0x3_0000, 256, None),
        (0x1_0000, 128, None),
        (0, 64, Some((64, 0))),
        (0, 32, Some((0, 32))),
        (0, 16, Some((32, 0))),
        (0, 8, Some((0, 16))),
        (0, 4, Some((16, 0))),
        (0, 2, Some((8, 8))),
        (0, 1, Some((0, 12))),
    ],
    size: 0x2b_0000,
    block: 8,
};

/// A sticker kept for the user's pictures (GTA VI Xbox 1.0.2.1).
pub(crate) struct Slot {
    /// The slot's name (its picture's file), front or rear.
    pub(crate) slot: &'static str,
    pub(crate) front: bool,
    /// The sticker's mod and its item (the key its name is found by).
    pub(crate) mod_key: u32,
    item: u32,
    /// The look record its part draws with (in the loaded sticker definitions, data.rpf entry 476): its key,
    /// and its picture's hash.
    look_key: u32,
    picture: u64,
    /// Its pieces in the texture database file: file offset, compressed bytes (exact, and to the next
    /// piece), uncompressed bytes, place in the texture.
    pieces: &'static [(u64, u32, u32, u32, u32)],
}

pub(crate) static SLOTS: [Slot; 7] = [
    // VEHICLEMOD_CMN_STICKERS_WINDSCREEN_F_DONK_ELEVATED_4X1_01 "Elevated" (its look is the rear Elevated's
    // too), ttdb_vehicles_loose_0_1
    Slot { slot: "f1", front: true, mod_key: 0xc422_3a48, item: 0xcc8f_1117, look_key: 0xc7cd_c62a, picture: 0xb44c_54db_e0e1_1c34,
        pieces: &[(0x24f4_3400, 0x8e6, 0x900, 0x4000, 0), (0x24f4_3d00, 0xebc, 0xf00, 0x4000, 0x4000)] },
    // ..._R_TUNER_ARIKOVAC (3b687878), loose_0_1
    Slot { slot: "r1", front: false, mod_key: 0x3b68_7878, item: 0xc34e_be42, look_key: 0xaa5b_a85c, picture: 0xde13_6d5f_f78d_c1a0,
        pieces: &[(0x2c13_c700, 0xacb, 0xb00, 0x4000, 0), (0x2c13_d200, 0x11b6, 0x1200, 0x4000, 0x4000)] },
    // ..._R_TUNER_CIFER (7414a911), loose_0_1
    Slot { slot: "r2", front: false, mod_key: 0x7414_a911, item: 0xc3cf_bec6, look_key: 0xbc88_db7d, picture: 0x7aad_fbd7_f652_956c,
        pieces: &[(0x1943_1000, 0x73b, 0x800, 0x4000, 0), (0x1943_1800, 0x7b0, 0x800, 0x4000, 0x4000)] },
    // ..._R_OFFROAD_XYLTONE_4X1_02, loose_0_1
    Slot { slot: "r3", front: false, mod_key: 0xad05_e026, item: 0xe427_41a8, look_key: 0x927f_8f22, picture: 0x0423_fde9_0c3f_1e5a,
        pieces: &[(0x00ec_a400, 0x96c, 0xa00, 0x4000, 0), (0x00ec_ae00, 0xbbd, 0xc00, 0x4000, 0x4000)] },
    // ..._R_TUNER_FORST_4X1_01 "Fürst Logo", loose_1_1
    Slot { slot: "r4", front: false, mod_key: 0xb186_177c, item: 0x8141_75a3, look_key: 0x7b35_af44, picture: 0x82a1_1b31_7c85_e765,
        pieces: &[(0x1c2c_1200, 0x8bf, 0x900, 0x4000, 0), (0x1c2c_1b00, 0xb5b, 0xc00, 0x4000, 0x4000)] },
    // ..._R_TUNER_FORGBILT_4X1_01, loose_0_1
    Slot { slot: "r5", front: false, mod_key: 0x1675_b8a1, item: 0x1282_46e4, look_key: 0x2d60_4455, picture: 0x766f_1001_0c5f_e140,
        pieces: &[(0x181a_2300, 0x21e4, 0x2200, 0x8000, 0)] },
    // "Popović" (b4031ea4), loose_1_1
    Slot { slot: "r6", front: false, mod_key: 0xb403_1ea4, item: 0x7007_5454, look_key: 0xe0af_66bb, picture: 0xf106_21f7_7e59_cce1,
        pieces: &[(0x32a5_6c00, 0x2711, 0x3400, 0x8000, 0)] },
];
const N: usize = SLOTS.len();
/// The text keys of the slots' names as the garage shows them under the tiles (1.0.2.1), in slot order:
/// Elevated, Arikovac, Cifer, Xyltone, Fürst Logo, Forgbilt, Popović.
const SHOWN_NAMES: [u32; N] = [0x9d8c_31df, 0x2c25_2abb, 0xb658_fcec, 0x196b_86bc, 0x9a5f_1f2f, 0xf36e_394e, 0x0188_4b82];

/// The rows' and lists' keys (made up), and the garage's own keys they go with.
const FRONT_ROW: u32 = 0x6d1f_0a31;
const REAR_ROW: u32 = 0x6d1f_0a32;
const FRONT_LIST: u32 = 0x5c7a_e101;
const REAR_LIST: u32 = 0x5c7a_e102;
const COSMETICS: u32 = 0xe7ff_feee;
const DECALS: u32 = 0x15c3_d271;
const REAR_WINDOW: u32 = 0xb30b_bd85;
const REAR_STICKERS: u32 = 0x574a_c2cd;
/// A node of five rows (the Interior tab's first row: five children), its answer made the Decals list's.
const FIVE_ROWS: [u32; 3] = [super::susp::LOBBY, 0xa38d_597f, 0x000c_0b84];

/// Each slot's texture bytes, once the user has a picture for it (kept for good: a read may still copy from
/// an old one).
static READY: Mutex<[Option<&'static [u8]>; N]> = Mutex::new([None; N]);
/// Each slot's name, as a text object of the game's (its table of functions, then the characters).
static NAMES: Mutex<[Option<&'static [u64; 2]>; N]> = Mutex::new([None; N]);
/// The same in Arabic, for the menu's "garage in Arabic" (labels.txt `slot@=` lines: the sticker's own name).
static NAMES_AR: Mutex<[Option<&'static [u64; 2]>; N]> = Mutex::new([None; N]);
/// The two rows' names: English, then Arabic.
static ROW_NAMES: Mutex<Option<[&'static [u64; 2]; 4]>> = Mutex::new(None);
/// Each slot's look: the times it was looked for (up to [`LOOK_TRIES`]), [`COLOURED_DONE`] once switched to
/// full colour.
static COLOURED: [AtomicU8; N] = [const { AtomicU8::new(0) }; N];
const LOOK_TRIES: u8 = 30;
/// Seconds after the import is bound before a queue of ours is made, if the game's never came through.
const OWN_QUEUE_AFTER: u64 = 60;
const COLOURED_DONE: u8 = 0xff;
static ENQUEUE: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// Reads turned to our pictures (shown in the log now and then).
static SERVED: AtomicUsize = AtomicUsize::new(0);
/// A path of ours, laid out as the script's arrays of numbers.
static OUR_PATH: [std::sync::atomic::AtomicU64; 8] = [const { std::sync::atomic::AtomicU64::new(0) }; 8];

thread_local! {
    /// The tree's call in flight on this thread: what is asked (1 the Decals rows, 2 our row's children,
    /// 3 our list's), its path, and which of our rows.
    static NODE: Cell<(u8, u64, u32)> = const { Cell::new((0, 0, 0)) };
}

/// The folder of the prepared pictures.
pub(crate) fn cache_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("stickers").join("cache"))
}

/// Starts the worker: hooks the storage queue once the game's import is bound, and keeps the pictures.
pub(crate) fn install(image: usize) {
    if STARTED.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || worker(image));
}

fn worker(image: usize) {
    let mut seen: [Option<(u64, std::time::SystemTime)>; N + 1] = [None; N + 1];
    let mut hooked: Option<std::time::Instant> = None;
    let mut own_tried = false;
    loop {
        match hooked {
            None => {
                // SAFETY: the game's mapped image.
                match unsafe { hook_queue(image) } {
                    Ok(true) => hooked = Some(std::time::Instant::now()),
                    Ok(false) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "stickers: off");
                        return;
                    }
                }
                // (The runner binds the import when the game first asks for it: a minute or more after
                // the start on a slow machine. Asked again until then.)
            }
            Some(at) if !own_tried && ENQUEUE.load(Relaxed) == 0 && at.elapsed().as_secs() >= OWN_QUEUE_AFTER => {
                own_tried = true;
                // SAFETY: the factory found, long after the game set its readers up.
                if let Err(e) = unsafe { own_queue() } {
                    tracing::warn!(error = %e, "stickers: off");
                    return;
                }
            }
            Some(_) => {}
        }
        refresh(&mut seen);
        super::livery::refresh();
        super::livery::patch();
        let ready = READY.lock().map(|r| *r).unwrap_or([None; N]);
        for (i, r) in ready.iter().enumerate() {
            if r.is_some() && COLOURED[i].load(Relaxed) < LOOK_TRIES {
                full_colour(i);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(if hooked.is_some() { 2000 } else { 250 }));
    }
}

/// A text object of the game's for `text` (kept for good).
pub(crate) fn text_object(text: &str) -> &'static [u64; 2] {
    let mut chars = text.as_bytes().to_vec();
    chars.retain(|&c| c != 0);
    chars.push(0);
    let chars: &'static [u8] = Box::leak(chars.into_boxed_slice());
    Box::leak(Box::new([base() + super::susp::TEXT_TABLE, chars.as_ptr() as u64]))
}

/// Reads the pictures and names that are new or changed.
fn refresh(seen: &mut [Option<(u64, std::time::SystemTime)>; N + 1]) {
    let Some(dir) = cache_dir() else { return };
    if base() == 0 {
        return;
    }
    if let Ok(mut rows) = ROW_NAMES.lock() {
        if rows.is_none() {
            *rows = Some([
                text_object("Front Window Custom"),
                text_object("Rear Window Custom"),
                text_object(&super::arabic::shape("ملصقاتي الأمامية")),
                text_object(&super::arabic::shape("ملصقاتي الخلفية")),
            ]);
        }
    }
    let stamp = |path: &std::path::Path| std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)));
    // The names: `slot=name` lines (none: the game's own).
    let names = dir.join("labels.txt");
    let now = stamp(&names);
    if seen[N] != now {
        seen[N] = now;
        let text = std::fs::read_to_string(&names).unwrap_or_default();
        let mut given: [Option<&'static [u64; 2]>; N] = [None; N];
        let mut given_ar: [Option<&'static [u64; 2]>; N] = [None; N];
        for line in text.lines() {
            let Some((slot, name)) = line.split_once('=') else { continue };
            let name: String = name.trim().chars().take(40).collect();
            let (slot, own) = match slot.trim().strip_suffix('@') {
                Some(s) => (s, true),
                None => (slot.trim(), false),
            };
            if let Some(i) = SLOTS.iter().position(|s| s.slot == slot).filter(|_| !name.is_empty()) {
                if own {
                    given_ar[i] = Some(text_object(&super::arabic::shape(&name)));
                } else {
                    given[i] = Some(text_object(&name));
                }
            }
        }
        if let Ok(mut n) = NAMES.lock() {
            *n = given;
        }
        if let Ok(mut n) = NAMES_AR.lock() {
            *n = given_ar;
        }
    }
    for (i, s) in SLOTS.iter().enumerate() {
        let path = dir.join(format!("{}.rgba", s.slot));
        let Some(now) = stamp(&path) else { continue };
        if seen[i] == Some(now) {
            continue;
        }
        seen[i] = Some(now);
        let want = u64::from(STRIP.w * STRIP.h * 4);
        if now.0 != want {
            tracing::warn!(slot = s.slot, size = now.0, want, "stickers: picture of the wrong size, left out");
            continue;
        }
        let Ok(rgba) = std::fs::read(&path) else { continue };
        let tex: &'static [u8] = Box::leak(build(&STRIP, &rgba).into_boxed_slice());
        if let Ok(mut r) = READY.lock() {
            r[i] = Some(tex);
        }
        tracing::info!(slot = s.slot, "stickers: picture ready");
    }
}

/// The text object for a key of ours (a row's name, or a slot's item while the user has named it).
pub(crate) fn label(key: u32) -> Option<u64> {
    match key {
        FRONT_ROW | REAR_ROW => {
            let rows = ROW_NAMES.lock().ok().and_then(|r| *r)?;
            let ar = if super::arabic::on() { 2 } else { 0 };
            Some(rows[ar + usize::from(key == REAR_ROW)].as_ptr() as u64)
        }
        _ => {
            let i = SLOTS.iter().position(|s| s.item == key).or_else(|| SHOWN_NAMES.iter().position(|&k| k == key))?;
            let own = if super::arabic::on() { NAMES_AR.lock().ok().and_then(|n| n[i]) } else { None };
            own.or_else(|| NAMES.lock().ok().and_then(|n| n[i])).map(|o| o.as_ptr() as u64)
        }
    }
}

/// Whether `category` is one of our lists.
pub(crate) fn is_category(category: u32) -> bool {
    category == FRONT_LIST || category == REAR_LIST
}

/// The stickers of one of our lists.
pub(crate) fn entries(category: u32) -> Vec<u32> {
    SLOTS.iter().filter(|s| s.front == (category == FRONT_LIST)).map(|s| s.mod_key).collect()
}

// ---- The rows -------------------------------------------------------------------------------------------

fn list_of(row: u32) -> u32 {
    if row == FRONT_ROW { FRONT_LIST } else { REAR_LIST }
}

/// Before a native call: our rows' paths are asked as the "Rear Window" row's.
pub(crate) fn native_pre(handler: u32, args: u64, argc: u32) {
    if handler != super::susp::TREE || args == 0 || argc < 2 || !super::susp::ready() || !super::susp::in_shop() {
        return;
    }
    if peek::<u32>(args) != Some(super::susp::MENU) {
        return;
    }
    let Some(path) = peek::<u64>(args + 8) else { return };
    let Some((len, at)) = super::susp::array(path) else { return };
    let key = |i: u64| peek::<u32>(at + 4 * i).unwrap_or(0);
    if !(3..=5).contains(&len) || key(0) != super::susp::LOBBY || key(1) != COSMETICS || key(2) != DECALS {
        return;
    }
    let row = if len > 3 { key(3) } else { 0 };
    let ours = row == FRONT_ROW || row == REAR_ROW;
    let asked = match len {
        3 => 1,
        4 if ours => 2,
        5 if ours && key(4) == list_of(row) => 3,
        _ => return,
    };
    // SAFETY: the script's own path, read just above; set back after the call.
    unsafe {
        if asked >= 2 {
            ((at + 12) as *mut u32).write_unaligned(REAR_WINDOW);
        }
        if asked == 3 {
            ((at + 16) as *mut u32).write_unaligned(REAR_STICKERS);
        }
    }
    NODE.with(|n| n.set((asked, path, row)));
}

/// After a native call: the path as it was; the Decals node is given our rows; our row's list is ours.
pub(crate) fn native_post(handler: u32, args: u64, ret: u64, _argc: u32, retc: u32) {
    if handler != super::susp::TREE {
        return;
    }
    let (asked, path, row) = NODE.with(|n| n.replace((0, 0, 0)));
    if asked == 0 {
        return;
    }
    let at = path + super::susp::ARRAY_DATA;
    // SAFETY: the script's path, changed before this call.
    unsafe {
        if asked >= 2 {
            ((at + 12) as *mut u32).write_unaligned(row);
        }
        if asked == 3 {
            ((at + 16) as *mut u32).write_unaligned(list_of(row));
        }
    }
    if ret == 0 || retc == 0 {
        return;
    }
    let answer = peek::<u64>(ret).unwrap_or(0);
    match asked {
        1 => {
            if let Some(ours) = with_rows(args, path, answer) {
                // SAFETY: the native's answer slot, the interpreter's, right after the call.
                unsafe { (ret as *mut u64).write_unaligned(ours) };
            }
        }
        2 => {
            if let Some([(at, [REAR_STICKERS, ..])]) = super::susp::children(answer).as_deref() {
                // SAFETY: the child just made for this answer, read just above.
                unsafe { (*at as *mut u32).write_unaligned(list_of(row)) };
            }
        }
        _ => {}
    }
}

/// The Decals rows (three: front, rear, and the rear bumper's, which the garage shows on the cars that
/// have it) with ours after the first two: the game's answer for a node of five, each row made one of these.
fn with_rows(args: u64, path: u64, answer: u64) -> Option<u64> {
    let rows = super::susp::children(answer)?;
    if rows.len() != 3 || rows.iter().any(|(_, r)| r[0] == FRONT_ROW || r[0] == REAR_ROW) || rows[1].1[0] != REAR_WINDOW {
        return None;
    }
    for (i, word) in OUR_PATH.iter().enumerate().take(5) {
        word.store(peek::<u64>(path + 8 * i as u64)?, Relaxed);
    }
    let n = FIVE_ROWS.len() as u64;
    OUR_PATH[1].store(n | n << 32, Relaxed);
    OUR_PATH[5].store(u64::from(FIVE_ROWS[0]) | u64::from(FIVE_ROWS[1]) << 32, Relaxed);
    OUR_PATH[6].store(u64::from(FIVE_ROWS[2]), Relaxed);
    let mut call = [peek::<u64>(args)?, OUR_PATH.as_ptr() as u64, peek::<u64>(args + 16).unwrap_or(0)];
    let ours = super::shop::call_with(base() + u64::from(super::susp::TREE), &mut call)[0];
    let made = super::susp::children(ours)?;
    if made.len() != 5 {
        return None;
    }
    let (kind, flags) = (rows[1].1[1], rows[1].1[2]);
    let wanted = [rows[0].1, rows[1].1, [FRONT_ROW, kind, flags], [REAR_ROW, kind, flags], rows[2].1];
    for ((at, _), row) in made.iter().zip(wanted) {
        // SAFETY: the children just made for our call, read just above.
        unsafe { (*at as *mut [u32; 3]).write_unaligned(row) };
    }
    Some(ours)
}

// ---- The storage queue ------------------------------------------------------------------------------------

type GetFactory = unsafe extern "system" fn(*const u8, *mut *mut usize) -> i32;
type CreateQueue = unsafe extern "system" fn(usize, *const u8, *const u8, *mut *mut usize) -> i32;
type Release = unsafe extern "system" fn(usize) -> u32;
type Enqueue = unsafe extern "system" fn(usize, *const u8);

/// IDStorageFactory and IDStorageQueue.
const FACTORY_IID: [u8; 16] = guid(0x6295_9d11, 0xd45f, 0x4884, [0xa0, 0xa3, 0xf7, 0x86, 0x2e, 0xa2, 0x43, 0xae]);
const QUEUE_IID: [u8; 16] = guid(0xcfdb_d83f, 0x9e06, 0x4fda, [0x8e, 0xa5, 0x69, 0x04, 0x21, 0x23, 0xf0, 0x92]);

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let a = a.to_le_bytes();
    let b = b.to_le_bytes();
    let c = c.to_le_bytes();
    [a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]
}

/// Where the game's import descriptors are in its file (1.0.2.1): the runner points the header's import
/// directory elsewhere once it has bound the imports, and leaves the file's table in place.
const FILE_IMPORTS: usize = 0x0679_1ab4;

/// The bound address of an import of the module at `image`, once the loader has bound it.
unsafe fn bound_import(image: usize, dll: &str, name: &[u8]) -> Option<usize> {
    let rd32 = |at: usize| unsafe { (at as *const u32).read_unaligned() } as usize;
    let rd64 = |at: usize| unsafe { (at as *const u64).read_unaligned() } as usize;
    let nt = image + rd32(image + 0x3c);
    let size = rd32(nt + 0x18 + 0x38);
    let inside = |rva: usize| rva != 0 && rva < size;
    for imports in [rd32(nt + 0x18 + 0x70 + 8), FILE_IMPORTS] {
        if !inside(imports) {
            continue;
        }
        let mut desc = image + imports;
        for _ in 0..512 {
            let (names, name_rva, thunks) = (rd32(desc), rd32(desc + 12), rd32(desc + 16));
            if !inside(name_rva) {
                break;
            }
            // SAFETY: a NUL-terminated name inside the image.
            let module = unsafe { std::ffi::CStr::from_ptr((image + name_rva) as *const _) }.to_string_lossy().to_ascii_lowercase();
            if module.starts_with(dll) && inside(names) && inside(thunks) {
                for i in 0..512 {
                    let entry = rd64(image + names + 8 * i);
                    if entry == 0 {
                        break;
                    }
                    if entry >> 63 != 0 || !inside(entry) {
                        continue;
                    }
                    // SAFETY: IMAGE_IMPORT_BY_NAME: a hint, then the name.
                    let found = unsafe { std::ffi::CStr::from_ptr((image + entry + 2) as *const _) };
                    if found.to_bytes() == name {
                        let bound = rd64(image + thunks + 8 * i);
                        // Unbound, the slot still holds the name's offset in the image.
                        return (bound != entry && (bound < image || bound >= image + size)).then_some(bound);
                    }
                }
            }
            desc += 20;
        }
    }
    None
}

/// larp's queue-making method (the factory's slot 10), while ours stands in it.
static CREATE: AtomicUsize = AtomicUsize::new(0);
/// The storage factory, once found.
static FACTORY: AtomicUsize = AtomicUsize::new(0);

/// Writes `ours` into method `index` of the table at `table`; the method that was there, or `None`.
unsafe fn patch(table: usize, index: usize, ours: usize) -> Option<usize> {
    let slot = (table as *mut usize).wrapping_add(index);
    let mut old = 0;
    // SAFETY: a method table of larp's (static, read-only); made writable for the one word.
    unsafe {
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
            return None;
        }
        let was = slot.read();
        if was != ours {
            slot.write(ours);
        }
        VirtualProtect(slot.cast(), 8, old, &mut old);
        Some(was)
    }
}

/// The queues' method table (shared by every queue): its request method (slot 3) becomes [`enqueue`].
unsafe fn hook_requests(queue: usize) -> bool {
    // SAFETY: a queue of larp's: its method table first.
    let table = unsafe { *(queue as *const usize) };
    let ours = enqueue as *const () as usize;
    // SAFETY: as above.
    match unsafe { patch(table, 3, ours) } {
        Some(was) => {
            if was != ours {
                ENQUEUE.store(was, Relaxed);
                tracing::info!("stickers: the texture reads come through here");
            }
            true
        }
        None => false,
    }
}

/// In the factory's queue-making slot: the game's queue, once made, shows the queues' method table.
unsafe extern "system" fn create_queue(factory: usize, desc: *const u8, iid: *const u8, out: *mut *mut usize) -> i32 {
    // SAFETY: larp's method, with the game's arguments.
    let hr = unsafe { std::mem::transmute::<usize, CreateQueue>(CREATE.load(Relaxed))(factory, desc, iid, out) };
    if hr >= 0 && ENQUEUE.load(Relaxed) == 0 {
        // SAFETY: the queue just made.
        if let Some(queue) = (unsafe { out.as_ref() }).map(|q| *q as usize).filter(|&q| q != 0) {
            unsafe { hook_requests(queue) };
        }
    }
    hr
}

/// Once the game's storage import is bound: the factory's queue-making slot is ours, so the queue the
/// game makes shows the queues' method table. Making a queue of ours this early would start larp's
/// readers before the game has set them up (which has closed the game), so [`own_queue`] waits.
/// `Ok(false)`: not bound yet.
unsafe fn hook_queue(image: usize) -> Result<bool, &'static str> {
    // SAFETY: the caller's image.
    let Some(get) = (unsafe { bound_import(image, "xcrdapi", b"DStorageGetFactory") }) else { return Ok(false) };
    let mut factory: *mut usize = std::ptr::null_mut();
    // SAFETY: larp's DStorageGetFactory, as the game calls it (it hands out one static object).
    let hr = unsafe { std::mem::transmute::<usize, GetFactory>(get)(FACTORY_IID.as_ptr(), &mut factory) };
    if hr < 0 || factory.is_null() {
        return Err("no storage factory");
    }
    FACTORY.store(factory as usize, Relaxed);
    // SAFETY: the factory's method table; slot 10 makes a queue.
    let table = unsafe { *factory };
    match unsafe { patch(table, 10, create_queue as *const () as usize) } {
        Some(was) if was != create_queue as *const () as usize => CREATE.store(was, Relaxed),
        Some(_) => {}
        None => return Err("the factory's table cannot be written"),
    }
    Ok(true)
}

/// The game made its queues before ours stood in the factory: a queue of ours (once the game has long
/// been running) shows the method table.
unsafe fn own_queue() -> Result<(), &'static str> {
    let factory = FACTORY.load(Relaxed);
    let create = CREATE.load(Relaxed);
    if factory == 0 || create == 0 {
        return Err("no storage factory");
    }
    // The queue's description: source type, capacity, priority, name, and the field the title sets to 1.
    #[repr(C)]
    struct Desc {
        source: u64,
        capacity: u16,
        priority: i8,
        name: *const u8,
        unknown: u64,
    }
    let desc = Desc { source: 0, capacity: 8, priority: 0, name: c"manual6 stickers".as_ptr().cast(), unknown: 1 };
    let mut queue: *mut usize = std::ptr::null_mut();
    // SAFETY: larp's queue-making method.
    let hr = unsafe { std::mem::transmute::<usize, CreateQueue>(create)(factory, (&raw const desc).cast(), QUEUE_IID.as_ptr(), &mut queue) };
    if hr < 0 || queue.is_null() {
        return Err("no storage queue");
    }
    // SAFETY: our queue; slot 2 releases it once its table is known.
    unsafe {
        let hooked = hook_requests(queue as usize);
        std::mem::transmute::<usize, Release>(*((*queue as *const usize).add(2)))(queue as usize);
        if hooked { Ok(()) } else { Err("the queue's table cannot be written") }
    }
}

/// The piece a read asks for, if it is one of ours: (slot, place in the texture).
fn ours(offset: u64, compressed: u32, size: u32) -> Option<(usize, u32)> {
    for (i, s) in SLOTS.iter().enumerate() {
        for &(at, exact, padded, unpacked, place) in s.pieces {
            // The read's size: the exact compressed bytes, to the next 256 bytes, or to the next piece.
            let sized = compressed == exact || compressed == exact.next_multiple_of(0x100) || compressed == padded;
            if at == offset && unpacked == size && sized {
                return Some((i, place));
            }
        }
    }
    None
}

/// The queue's request slot: a read of one of our pieces becomes a copy of our picture's bytes.
unsafe extern "system" fn enqueue(queue: usize, request: *const u8) {
    let original = ENQUEUE.load(Relaxed);
    if !request.is_null() {
        // SAFETY: the game's request: options, destination, page offset, destination size, source, offset,
        // source size, intermediate size, tag, name (0x48 bytes).
        let (options, size, offset, compressed) = unsafe {
            (
                (request as *const u64).read_unaligned(),
                (request.add(0x18) as *const u32).read_unaligned(),
                (request.add(0x28) as *const u64).read_unaligned(),
                (request.add(0x30) as *const u32).read_unaligned(),
            )
        };
        #[cfg(feature = "shop-diag")]
        super::ds_diag::request(request);
        if options & MEMORY_SOURCE == 0 && options & (ZLIB | BCPACK) != 0 {
            // Ours: a sticker slot's piece, or a livery sheet's.
            #[allow(unused_mut)]
            let mut found: Option<(&'static str, u32, &'static [u8])> = ours(offset, compressed, size)
                .and_then(|(i, place)| READY.lock().ok().and_then(|r| r[i]).map(|tex| (SLOTS[i].slot, place, tex)))
                .or_else(|| super::livery::piece(offset, compressed, size));
            #[cfg(feature = "shop-diag")]
            if let Some(bytes) = super::ds_diag::swap(offset, size) {
                found = Some(("test", 0, bytes));
            }
            if let Some((slot, place, tex)) = found {
                if place as usize + size as usize <= tex.len() {
                    let mut copy = [0u8; 0x48];
                    // SAFETY: as above; the runner copies the request when it is enqueued.
                    unsafe { std::ptr::copy_nonoverlapping(request, copy.as_mut_ptr(), 0x48) };
                    let source = tex[place as usize..].as_ptr() as u64;
                    copy[0..8].copy_from_slice(&((options & !(ZLIB | BCPACK)) | MEMORY_SOURCE).to_le_bytes());
                    copy[0x20..0x28].copy_from_slice(&source.to_le_bytes());
                    copy[0x28..0x30].copy_from_slice(&0u64.to_le_bytes());
                    copy[0x30..0x34].copy_from_slice(&size.to_le_bytes());
                    copy[0x34..0x38].copy_from_slice(&0u32.to_le_bytes());
                    let n = SERVED.fetch_add(1, Relaxed);
                    if n < 64 {
                        tracing::info!(slot, place, size, "stickers: a piece of the user's picture");
                    }
                    // SAFETY: the original slot, with our copy (kept on this stack for the call).
                    unsafe { std::mem::transmute::<usize, Enqueue>(original)(queue, copy.as_ptr()) };
                    return;
                }
            }
        }
    }
    // SAFETY: the original slot, with the game's arguments.
    unsafe { std::mem::transmute::<usize, Enqueue>(original)(queue, request) }
}

// ---- Full colour ----------------------------------------------------------------------------------------

/// A slot's look record: drawn in full colour, as the game's full-colour stickers are. The loaded records are
/// not laid out as in the file: the look is found by its key and picture (16 bytes, 8-aligned) in the memory
/// around its mod's record (found within 9 MB of it in 1.0.2.1; 64 MB each way looked through).
fn full_colour(i: usize) {
    let s = &SLOTS[i];
    let Some(entry) = super::kits::find_mod(s.mod_key) else { return };
    let Some(record) = peek::<u64>(entry + 0x10).filter(|&r| pointer_ok(r)) else { return };
    if peek::<u32>(record + 8) != Some(s.mod_key) {
        return;
    }
    let tries = COLOURED[i].fetch_add(1, Relaxed) + 1;
    let Some(look) = find_look(record, s.look_key, s.picture) else {
        if tries == LOOK_TRIES {
            tracing::warn!(slot = s.slot, "stickers: the sticker's look was not found; left in colour layers");
        }
        return;
    };
    // +0x3a: 0, the picture's own colours; each colour layer white, which leaves them as drawn (a zero
    // layer hides the sticker on the glass, though the menu's tile still shows it).
    let colours: [u32; 4] = [0xffff_ffff; 4];
    let mut old = 0;
    // SAFETY: the loaded definitions, inside the record found just above (committed, readable).
    unsafe {
        if VirtualProtect((look as usize) as *const _, 0x40, PAGE_READWRITE, &mut old) == 0 {
            return;
        }
        for (k, c) in colours.iter().enumerate() {
            ((look + 0x20 + 4 * k as u64) as *mut u32).write_unaligned(*c);
        }
        ((look + 0x3a) as *mut u8).write(0);
        VirtualProtect((look as usize) as *const _, 0x40, old, &mut old);
    }
    COLOURED[i].store(COLOURED_DONE, Relaxed);
    tracing::info!(slot = s.slot, look = format_args!("{look:#x}"), "stickers: drawn in full colour");
}

/// The look record `key` (then four zero bytes, then `picture`) near `near`.
fn find_look(near: u64, key: u32, picture: u64) -> Option<u64> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery};
    const REACH: u64 = 64 << 20;
    let (from, to) = (near.saturating_sub(REACH) & !7, near + REACH);
    let mut at = from;
    while at < to {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query only.
        if unsafe { VirtualQuery(at as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            return None;
        }
        let (start, end) = (mbi.BaseAddress as u64, mbi.BaseAddress as u64 + mbi.RegionSize as u64);
        let readable = mbi.State == MEM_COMMIT
            && mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0
            && mbi.Protect & (PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY) != 0;
        if readable {
            let (a, b) = (start.max(from).next_multiple_of(8), end.min(to));
            if b > a + 16 {
                // SAFETY: committed, readable memory of this region, read just above.
                let words = unsafe { std::slice::from_raw_parts(a as *const u64, ((b - a) / 8) as usize) };
                let first = u64::from(key);
                if let Some(k) = words.windows(2).position(|w| w[0] == first && w[1] == picture) {
                    return Some(a + 8 * k as u64);
                }
            }
        }
        at = end.max(at + 0x1000);
    }
    None
}

// ---- Pictures into blocks --------------------------------------------------------------------------------

/// The texture's bytes for an RGBA picture of the shape's size: every mip made, in blocks, in place.
pub(crate) fn build(shape: &Shape, rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; shape.size];
    let (mut w, mut h) = (shape.w as usize, shape.h as usize);
    let mut level = rgba.to_vec();
    for mip in 0..shape.mips.len() {
        let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
        for by in 0..bh {
            for bx in 0..bw {
                let mut px = [[0u8; 4]; 16];
                for (k, p) in px.iter_mut().enumerate() {
                    let (x, y) = ((bx * 4 + k % 4).min(w - 1), (by * 4 + k / 4).min(h - 1));
                    p.copy_from_slice(&level[(y * w + x) * 4..(y * w + x) * 4 + 4]);
                }
                let at = shape.offset(mip, bx as u32, by as u32);
                if shape.block == 8 {
                    out[at..at + 8].copy_from_slice(&bc1(&px));
                } else {
                    out[at..at + 16].copy_from_slice(&bc7(&px));
                }
            }
        }
        if mip + 1 < shape.mips.len() {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut next = vec![0u8; nw * nh * 4];
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let s: u32 = [(2 * x, 2 * y), (2 * x + 1, 2 * y), (2 * x, 2 * y + 1), (2 * x + 1, 2 * y + 1)]
                            .iter()
                            .map(|&(sx, sy)| u32::from(level[(sy.min(h - 1) * w + sx.min(w - 1)) * 4 + c]))
                            .sum();
                        next[(y * nw + x) * 4 + c] = ((s + 2) / 4) as u8;
                    }
                }
            }
            level = next;
            (w, h) = (nw, nh);
        }
    }
    out
}

/// The two ends of the colours' main line (by the spread along the channel with the widest range).
fn ends(px: &[[i32; 4]], channels: usize) -> ([i32; 4], [i32; 4]) {
    let n = px.len().max(1) as i32;
    let mut mean = [0i32; 4];
    for p in px {
        for c in 0..channels {
            mean[c] += p[c];
        }
    }
    for m in mean.iter_mut() {
        *m /= n;
    }
    // The main direction of the spread: the covariance matrix's leading vector (power iteration).
    let mut cov = [[0f32; 4]; 4];
    for p in px {
        for i in 0..channels {
            for j in 0..channels {
                cov[i][j] += ((p[i] - mean[i]) * (p[j] - mean[j])) as f32;
            }
        }
    }
    let mut dir = [0f32; 4];
    // Start from the channel with the widest spread.
    let k = (0..channels).max_by(|&a, &b| cov[a][a].total_cmp(&cov[b][b])).unwrap_or(0);
    dir[k] = 1.0;
    for _ in 0..12 {
        let mut next = [0f32; 4];
        for i in 0..channels {
            for j in 0..channels {
                next[i] += cov[i][j] * dir[j];
            }
        }
        let n = next.iter().map(|d| d * d).sum::<f32>().sqrt();
        if n == 0.0 {
            break;
        }
        for i in 0..channels {
            dir[i] = next[i] / n;
        }
    }
    let len = dir.iter().map(|d| d * d).sum::<f32>().sqrt();
    if len == 0.0 {
        return (mean, mean);
    }
    for d in dir.iter_mut() {
        *d /= len;
    }
    let proj = |p: &[i32; 4]| (0..channels).map(|c| (p[c] - mean[c]) as f32 * dir[c]).sum::<f32>();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px {
        let t = proj(p);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let at = |t: f32| {
        let mut e = [0i32; 4];
        for c in 0..channels {
            e[c] = (mean[c] as f32 + t * dir[c]).round().clamp(0.0, 255.0) as i32;
        }
        e
    };
    (at(hi), at(lo))
}

fn dist(a: &[i32], b: &[i32]) -> i32 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

/// One BC1 block: two 5:6:5 colours and 2-bit indices. All opaque: four colours on the line. With clear
/// pixels (alpha under half): three colours, the fourth index clear.
pub(crate) fn bc1(px: &[[u8; 4]; 16]) -> [u8; 8] {
    let solid: Vec<[i32; 4]> = px.iter().filter(|p| p[3] >= 128).map(|p| [i32::from(p[0]), i32::from(p[1]), i32::from(p[2]), 255]).collect();
    if solid.is_empty() {
        return [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
    }
    let clear = solid.len() < 16;
    let (a, b) = ends(&solid, 3);
    let pack = |e: [i32; 4]| (((e[0] * 31 + 127) / 255) << 11 | ((e[1] * 63 + 127) / 255) << 5 | ((e[2] * 31 + 127) / 255)) as u16;
    let (mut c0, mut c1) = (pack(a), pack(b));
    // Four colours while the first is the greater; three and a clear one otherwise.
    if (c0 < c1) != clear {
        std::mem::swap(&mut c0, &mut c1);
    }
    let wide = |c: u16| {
        let (r, g, b) = (i32::from(c >> 11), i32::from(c >> 5 & 63), i32::from(c & 31));
        [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
    };
    let (e0, e1) = (wide(c0), wide(c1));
    let mix = |x: i32, y: i32| if c0 > c1 { [(2 * x + y) / 3, (x + 2 * y) / 3] } else { [(x + y) / 2, 0] };
    let mut palette = [e0, e1, [0; 3], [0; 3]];
    for c in 0..3 {
        let m = mix(e0[c], e1[c]);
        palette[2][c] = m[0];
        palette[3][c] = m[1];
    }
    let colours = if c0 > c1 { 4 } else { 3 };
    let mut bits = 0u32;
    for (k, p) in px.iter().enumerate() {
        let i = if p[3] < 128 {
            3
        } else {
            let v = [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])];
            (0..colours).min_by_key(|&i| dist(&v, &palette[i])).unwrap_or(0) as u32
        };
        bits |= i << (2 * k);
    }
    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&bits.to_le_bytes());
    out
}

/// One BC7 block: mode 6 (RGBA together, 16 levels) where alpha is even, else mode 5 (colour and alpha
/// apart, 4 levels each), which keeps sharp edges of transparency.
pub(crate) fn bc7(px: &[[u8; 4]; 16]) -> [u8; 16] {
    if px.iter().all(|p| p[3] == px[0][3]) { bc7_mode6(px) } else { bc7_mode5(px) }
}

/// Mode 5: colour ends of 7 bits, alpha ends of 8 bits, 2-bit indices each, no rotation.
fn bc7_mode5(px: &[[u8; 4]; 16]) -> [u8; 16] {
    let all: Vec<[i32; 4]> = px.iter().map(|p| [i32::from(p[0]), i32::from(p[1]), i32::from(p[2]), i32::from(p[3])]).collect();
    const W: [i32; 4] = [0, 21, 43, 64];
    let (a, b) = ends(&all, 3);
    let q7 = |v: i32| ((v.clamp(0, 255) * 127 + 127) / 255).clamp(0, 127);
    let x7 = |q: i32| q << 1 | q >> 6;
    let (mut c0, mut c1) = ([q7(a[0]), q7(a[1]), q7(a[2])], [q7(b[0]), q7(b[1]), q7(b[2])]);
    let lerp = |e0: i32, e1: i32, k: usize| ((64 - W[k]) * e0 + W[k] * e1 + 32) >> 6;
    let mut ci = [0u32; 16];
    for (i, p) in all.iter().enumerate() {
        ci[i] = (0..4)
            .min_by_key(|&k| (0..3).map(|c| (lerp(x7(c0[c]), x7(c1[c]), k) - p[c]).pow(2)).sum::<i32>())
            .unwrap_or(0) as u32;
    }
    if ci[0] >= 2 {
        std::mem::swap(&mut c0, &mut c1);
        for v in ci.iter_mut() {
            *v = 3 - *v;
        }
    }
    let (mut a0, mut a1) = (all.iter().map(|p| p[3]).max().unwrap_or(255), all.iter().map(|p| p[3]).min().unwrap_or(255));
    let mut ai = [0u32; 16];
    for (i, p) in all.iter().enumerate() {
        ai[i] = (0..4).min_by_key(|&k| (lerp(a0, a1, k) - p[3]).abs()).unwrap_or(0) as u32;
    }
    if ai[0] >= 2 {
        std::mem::swap(&mut a0, &mut a1);
        for v in ai.iter_mut() {
            *v = 3 - *v;
        }
    }
    let mut bits: u128 = 1 << 5;
    let mut pos = 6 + 2; // mode, then rotation 0
    let mut put = |v: u128, n: u32| {
        bits |= v << pos;
        pos += n;
    };
    for c in 0..3 {
        put(c0[c] as u128, 7);
        put(c1[c] as u128, 7);
    }
    put(a0 as u128, 8);
    put(a1 as u128, 8);
    for (i, v) in ci.iter().enumerate() {
        put(u128::from(*v), if i == 0 { 1 } else { 2 });
    }
    for (i, v) in ai.iter().enumerate() {
        put(u128::from(*v), if i == 0 { 1 } else { 2 });
    }
    bits.to_le_bytes()
}

/// Mode 6: one set of RGBA ends of 7 bits and a p-bit each, 16 levels.
fn bc7_mode6(px: &[[u8; 4]; 16]) -> [u8; 16] {
    let all: Vec<[i32; 4]> = px.iter().map(|p| [i32::from(p[0]), i32::from(p[1]), i32::from(p[2]), i32::from(p[3])]).collect();
    let (a, b) = ends(&all, 4);
    // Ends: 7 bits plus a p-bit; the p-bit from the low bits' majority.
    let quant = |e: [i32; 4]| -> ([i32; 4], i32, [i32; 4]) {
        let ones = e.iter().filter(|&&v| v & 1 != 0).count();
        let p = i32::from(ones >= 2);
        let mut q = [0i32; 4];
        let mut full = [0i32; 4];
        for c in 0..4 {
            q[c] = ((e[c] - p + 1) >> 1).clamp(0, 127);
            full[c] = q[c] << 1 | p;
        }
        (q, p, full)
    };
    let (mut q0, mut p0, mut f0) = quant(a);
    let (mut q1, mut p1, mut f1) = quant(b);
    const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
    let pick = |f0: &[i32; 4], f1: &[i32; 4]| -> [u32; 16] {
        let mut idx = [0u32; 16];
        for (i, p) in all.iter().enumerate() {
            idx[i] = (0..16)
                .min_by_key(|&k| {
                    let c: Vec<i32> = (0..4).map(|ch| ((64 - W[k]) * f0[ch] + W[k] * f1[ch] + 32) >> 6).collect();
                    dist(p, &c)
                })
                .unwrap_or(0) as u32;
        }
        idx
    };
    let mut idx = pick(&f0, &f1);
    if idx[0] >= 8 {
        std::mem::swap(&mut q0, &mut q1);
        std::mem::swap(&mut p0, &mut p1);
        std::mem::swap(&mut f0, &mut f1);
        for v in idx.iter_mut() {
            *v = 15 - *v;
        }
    }
    let mut bits: u128 = 1 << 6;
    let mut pos = 7;
    let mut put = |v: u128, n: u32| {
        bits |= v << pos;
        pos += n;
    };
    for c in 0..4 {
        put(q0[c] as u128, 7);
        put(q1[c] as u128, 7);
    }
    put(p0 as u128, 1);
    put(p1 as u128, 1);
    for (i, v) in idx.iter().enumerate() {
        put(u128::from(*v), if i == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_layout_is_the_gpus() {
        for &(m, x, y, want) in &[
            (0, 11, 0, 0x48c0), (0, 55, 8, 0x76c0), (0, 53, 8, 0x7640), (0, 8, 15, 0x4d30), (0, 30, 12, 0x5f80),
            (0, 11, 9, 0x4cd0), (1, 13, 0, 0x2a40), (0, 54, 5, 0x7390), (0, 7, 9, 0x46d0), (1, 16, 6, 0x3120),
            (0, 15, 13, 0x4fd0), (0, 28, 9, 0x5e10), (2, 2, 3, 0x10b0), (2, 1, 0, 0x1040), (4, 0, 0, 0x600),
            (4, 1, 0, 0x640), (4, 2, 0, 0x680), (4, 3, 0, 0x6c0),
        ] {
            assert_eq!(STRIP.offset(m, x, y), want, "mip {m} block {x},{y}");
        }
    }

    fn bc7_mode5_decode(v: u128) -> [[i32; 4]; 16] {
        let mut pos = 6;
        let mut get = |n: u32| {
            let r = (v >> pos) & ((1u128 << n) - 1);
            pos += n;
            r as i32
        };
        assert_eq!(get(2), 0);
        let mut e = [[0i32; 4]; 2];
        for c in 0..3 {
            let (a, b) = (get(7), get(7));
            e[0][c] = a << 1 | a >> 6;
            e[1][c] = b << 1 | b >> 6;
        }
        e[0][3] = get(8);
        e[1][3] = get(8);
        const W: [i32; 4] = [0, 21, 43, 64];
        let ci: Vec<usize> = (0..16).map(|i| get(if i == 0 { 1 } else { 2 }) as usize).collect();
        let ai: Vec<usize> = (0..16).map(|i| get(if i == 0 { 1 } else { 2 }) as usize).collect();
        let mut out = [[0; 4]; 16];
        for (i, o) in out.iter_mut().enumerate() {
            for c in 0..3 {
                o[c] = ((64 - W[ci[i]]) * e[0][c] + W[ci[i]] * e[1][c] + 32) >> 6;
            }
            o[3] = ((64 - W[ai[i]]) * e[0][3] + W[ai[i]] * e[1][3] + 32) >> 6;
        }
        out
    }

    fn bc7_mode6_decode(b: &[u8; 16]) -> [[i32; 4]; 16] {
        let v = u128::from_le_bytes(*b);
        if v & 0x3f == 1 << 5 {
            return bc7_mode5_decode(v);
        }
        assert_eq!(v & 0x7f, 1 << 6);
        let mut pos = 7;
        let mut get = |n: u32| {
            let r = (v >> pos) & ((1u128 << n) - 1);
            pos += n;
            r as i32
        };
        let mut e = [[0i32; 4]; 2];
        for c in 0..4 {
            e[0][c] = get(7);
            e[1][c] = get(7);
        }
        let (p0, p1) = (get(1), get(1));
        for c in 0..4 {
            e[0][c] = e[0][c] << 1 | p0;
            e[1][c] = e[1][c] << 1 | p1;
        }
        const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
        let mut out = [[0; 4]; 16];
        for (i, o) in out.iter_mut().enumerate() {
            let k = get(if i == 0 { 3 } else { 4 }) as usize;
            for c in 0..4 {
                o[c] = ((64 - W[k]) * e[0][c] + W[k] * e[1][c] + 32) >> 6;
            }
        }
        out
    }

    fn sample(seed: u32) -> [[u8; 4]; 16] {
        let mut s = seed;
        let mut px = [[0u8; 4]; 16];
        for (i, p) in px.iter_mut().enumerate() {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let t = (i as u32 * 15 + (s >> 16) % 9) as u8;
            *p = [t, 255 - t, t / 2 + 40, 255];
        }
        px
    }

    #[test]
    fn bc7_keeps_the_colours_close() {
        for seed in 0..50 {
            let mut px = sample(seed);
            if seed % 2 == 1 {
                px[seed as usize % 16][3] = 0;
            }
            let got = bc7_mode6_decode(&bc7(&px));
            for i in 0..16 {
                assert!((got[i][3] - i32::from(px[i][3])).abs() <= 2, "seed {seed} px {i} alpha");
                for c in 0..3 {
                    assert!((got[i][c] - i32::from(px[i][c])).abs() <= 48, "seed {seed} px {i} ch {c}: {} vs {}", got[i][c], px[i][c]);
                }
            }
        }
    }

    #[test]
    fn a_whole_picture_fills_its_texture() {
        let rgba = vec![60u8; (STRIP.w * STRIP.h * 4) as usize];
        assert_eq!(build(&STRIP, &rgba).len(), 0x8000);
    }

    #[test]
    fn sheet_layout_is_the_games() {
        // The small mips' places in the first tile (as the GPU's layout has them), and the big ones' tiles.
        assert_eq!(SHEET.offset(9, 0, 0), 1536);
        assert_eq!(SHEET.offset(8, 0, 0), 2048);
        assert_eq!(SHEET.offset(7, 0, 0), 4096);
        assert_eq!(SHEET.offset(6, 0, 0), 8192);
        assert_eq!(SHEET.offset(5, 0, 0), 16384);
        assert_eq!(SHEET.offset(4, 0, 0), 32768);
        assert_eq!(SHEET.offset(3, 0, 0), 0x1_0000);
        assert_eq!(SHEET.offset(0, 1, 0), 0x16_0000 + 16);
        assert_eq!(SHEET.offset(0, 0, 1), 0x16_0000 + 32);
        assert_eq!(SHEET.offset(0, 64, 0), 0x17_0000);
        assert_eq!(SHEET.offset(0, 0, 64), 0x16_0000 + 8 * 0x1_0000);
        assert_eq!(SHEET.offset(0, 511, 511), SHEET.size - 16);
        // Every block of every mip has its own place.
        let mut used = vec![false; SHEET.size / 16];
        let mut n = 512u32;
        for mip in 0..10 {
            for y in 0..n {
                for x in 0..n {
                    let at = SHEET.offset(mip, x, y) / 16;
                    assert!(!used[at], "mip {mip} block {x},{y}");
                    used[at] = true;
                }
            }
            n = (n / 2).max(1);
        }
    }

    #[test]
    fn picture_layout_is_the_games() {
        // The small mips' places in the first tile, as the GPU's layout has them.
        for (mip, at) in [(3, 32768), (4, 16384), (5, 8192), (6, 4096), (7, 2048), (8, 1536), (9, 1280)] {
            assert_eq!(PICTURE.offset(mip, 0, 0), at, "mip {mip}");
        }
        assert_eq!(PICTURE.offset(2, 0, 0), 0x1_0000);
        assert_eq!(PICTURE.offset(2, 0, 64), 0x2_0000);
        assert_eq!(PICTURE.offset(0, 128, 0), 0xc_0000);
        assert_eq!(PICTURE.offset(0, 511, 511), PICTURE.size - 8);
        let mut used = vec![false; PICTURE.size / 8];
        let mut n = 512u32;
        for mip in 0..10 {
            for y in 0..n {
                for x in 0..n {
                    let at = PICTURE.offset(mip, x, y) / 8;
                    assert!(!used[at], "mip {mip} block {x},{y}");
                    used[at] = true;
                }
            }
            n = (n / 2).max(1);
        }
    }

    fn bc1_decode(b: &[u8; 8]) -> [[i32; 4]; 16] {
        let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
        let wide = |c: u16| {
            let (r, g, b) = (i32::from(c >> 11), i32::from(c >> 5 & 63), i32::from(c & 31));
            [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2, 255]
        };
        let (e0, e1) = (wide(c0), wide(c1));
        let mut palette = [e0, e1, [0, 0, 0, 255], [0, 0, 0, 255]];
        for c in 0..3 {
            if c0 > c1 {
                palette[2][c] = (2 * e0[c] + e1[c]) / 3;
                palette[3][c] = (e0[c] + 2 * e1[c]) / 3;
            } else {
                palette[2][c] = (e0[c] + e1[c]) / 2;
                palette[3] = [0, 0, 0, 0];
            }
        }
        let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        std::array::from_fn(|k| palette[(bits >> (2 * k) & 3) as usize])
    }

    #[test]
    fn bc1_keeps_the_colours_close() {
        for seed in 0..200 {
            let mut px = sample(seed);
            for p in px.iter_mut() {
                p[3] = 255;
            }
            let got = bc1_decode(&bc1(&px));
            for (p, g) in px.iter().zip(&got) {
                assert_eq!(g[3], 255, "seed {seed}");
                for c in 0..3 {
                    assert!((i32::from(p[c]) - g[c]).abs() <= 40, "seed {seed}: {p:?} -> {g:?}");
                }
            }
        }
        // One colour, and clear pixels kept clear.
        let flat = [[200u8, 40, 90, 255]; 16];
        assert!(bc1_decode(&bc1(&flat)).iter().all(|g| (g[0] - 200).abs() <= 8 && (g[1] - 40).abs() <= 4 && (g[2] - 90).abs() <= 8 && g[3] == 255));
        let mut holes = flat;
        holes[3][3] = 0;
        holes[9][3] = 0;
        let got = bc1_decode(&bc1(&holes));
        assert!(got.iter().enumerate().all(|(k, g)| (g[3] == 0) == (k == 3 || k == 9)));
        assert_eq!(bc1(&[[0u8; 4]; 16])[4..8], [0xff; 4]);
    }

    #[test]
    fn pieces_are_found() {
        assert_eq!(ours(0x2c13_d200, 0x11b6, 0x4000), Some((1, 0x4000)));
        assert_eq!(ours(0x2c13_d200, 0x1200, 0x4000), Some((1, 0x4000)));
        assert_eq!(ours(0x2c13_d200, 0x11b7, 0x4000), None);
        assert_eq!(ours(0x32a5_6c00, 0x3400, 0x8000), Some((6, 0)));
        assert_eq!(ours(0x24f4_3d00, 0xebc, 0x4000), Some((0, 0x4000)));
        for s in &SLOTS {
            assert_eq!(s.pieces.iter().map(|p| p.3 as usize).sum::<usize>(), STRIP.size, "{}", s.slot);
            assert!(s.pieces.iter().all(|p| p.1 <= p.2), "{}", s.slot);
        }
        assert_eq!(entries(FRONT_LIST), [0xc422_3a48]);
        assert_eq!(entries(REAR_LIST).len(), 6);
    }
}

/// Test only: `STICKER_IN` (raw RGBA, 256x64) -> `STICKER_OUT` (texture bytes).
#[cfg(test)]
#[test]
#[ignore]
fn build_a_file() {
    let (Some(i), Some(o)) = (std::env::var_os("STICKER_IN"), std::env::var_os("STICKER_OUT")) else { return };
    let rgba = std::fs::read(i).unwrap();
    let shape = match std::env::var("STICKER_SHEET").as_deref() {
        Ok("bc1") => &PICTURE,
        Ok(_) => &SHEET,
        Err(_) => &STRIP,
    };
    std::fs::write(o, build(shape, &rgba)).unwrap();
}
