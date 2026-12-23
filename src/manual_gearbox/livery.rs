//! The user's own liveries (GTA VI Xbox 1.0.2.1): a car's "Mystery Paint Job", the one item of the garage's
//! "Willie's Creations" row, drawn with the user's picture.
//!
//! That item's look is a full-colour picture, 2048x2048 BC1, in the vehicles' texture databases. The app
//! (its Liveries page) keeps the user's picture for a car as `liveries\cache\<car>.rgba` and writes
//! `liveries\cache\list.txt`: one line for each piece of the game's picture in its database file,
//!
//! `car  mod key  file offset  compressed bytes  unpacked bytes  place in the texture`
//!
//! (numbers in hex, the place in decimal). A picture is four pieces: its small mips, then the 512, 1024 and
//! 2048 ones. A read of such a piece is answered with the same piece of the user's picture ([`piece`], from
//! the storage hook in `stickers.rs`).
//!
//! The picture is read when the row is entered and then kept by the game: a changed livery shows after the
//! game is started again.
//!
//! **Stickers on the car's own paint.** The item's look draws its picture where its mask says so: the mask's
//! red is 0 where the car's paint is left alone and 255 where the picture covers it (the game's own liveries
//! of logos on a painted van do the same). The item's stock mask is a 4x4 texture of plain 255: the picture
//! everywhere. For a picture with clear pixels the app also writes `liveries\cache\masks.txt`:
//!
//! `car look <look key> <stock mask's hash> <lent texture's hash>` and
//! `car piece <file offset> <compressed bytes> <unpacked bytes> <place in the texture>`
//!
//! The lent texture is another full-colour picture of the game's (2048x2048 BC1, the same four pieces): its
//! reads are answered with the mask made from the picture's alpha, and the car's look record is pointed at it
//! ([`patch`]). The picture's own colours are spread under its clear pixels first, so that its small mips
//! do not darken the stickers' edges.

use super::peek;
use super::stickers::{build, text_object, PICTURE, SHEET};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::SystemTime;

/// The shop liveries' category (the lists of a car's liveries).
pub(crate) const CATEGORY: u32 = 0x805d_8f10;
/// The text keys of the item's name ("Mystery Paint Job") and of its line of description.
const NAME: u32 = 0x4707_ecef;
const ABOUT: u32 = 0x697d_aabe;

struct Piece {
    offset: u64,
    compressed: u32,
    bytes: &'static [u8],
}

/// A car's livery as last read: its picture file's size and time, and the texture made from it (kept for
/// good: a read may still copy from an old one).
struct Car {
    name: String,
    stamp: (u64, SystemTime),
    /// Whether a mask was wanted when it was made (then `tex` is the picture spread out, with `mask`).
    masked: bool,
    tex: &'static [u8],
    mask: Option<&'static [u8]>,
}

/// A look record to point at its car's mask: the look's key, the stock mask's hash (the record is touched
/// only while it has that one) and the lent texture's hash.
struct Look {
    key: u32,
    stock: u64,
    lent: u64,
}

/// The mask's green and blue, as in the game's stock mask (255, 128, 8): the picture's layer.
const MASK_GREEN: u8 = 128;
const MASK_BLUE: u8 = 8;

static PIECES: Mutex<Vec<Piece>> = Mutex::new(Vec::new());
/// The mods (each car's bad-paint livery) that have a picture of the user's.
static MODS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static CARS: Mutex<Vec<Car>> = Mutex::new(Vec::new());
/// A car added beside the game's cars has its livery item under a name of its own, which the garage cannot
/// show (its shop item belongs to the game car's): (the car's own item, the game car's item).
static PAIRS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static LIST: Mutex<[Option<(u64, SystemTime)>; 2]> = Mutex::new([None; 2]);
static LOOKS: Mutex<Vec<Look>> = Mutex::new(Vec::new());
/// Whether the looks are pointed at their masks (a test build can be told not to).
static PATCH: AtomicBool = AtomicBool::new(true);
/// The game's reader of a look's mask (the texture's name, as the look is put on a car): `(entry, other, out)`
/// with the look record at `entry + 0x10`; and the calls of it.
const MASK_NAME: u64 = 0xD8_9EF0;
const MASK_CALLS: [u64; 5] = [0x381_499C, 0x381_49F9, 0x381_4A1F, 0xD8_9CB3, 0x205_6BA7];
/// 0 not tried, 1 hooked, 2 failed.
static HOOKED: AtomicU8 = AtomicU8::new(0);
/// The livery mod of the car in the garage, while the user has a picture for it.
static CURRENT: AtomicU32 = AtomicU32::new(0);
/// The item's name and description: English, then Arabic.
static TEXTS: Mutex<Option<[&'static [u64; 2]; 4]>> = Mutex::new(None);

fn cache_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ManualVI").join("liveries").join("cache"))
}

fn stamp(path: &std::path::Path) -> Option<(u64, SystemTime)> {
    std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
}

/// Reads the list and the pictures that are new or changed (the stickers' worker, every two seconds).
pub(crate) fn refresh() {
    let Some(dir) = cache_dir() else { return };
    if super::base() == 0 {
        return;
    }
    if let Ok(mut t) = TEXTS.lock() {
        if t.is_none() {
            *t = Some([
                text_object("My Livery"),
                text_object("Your own livery, made in the ManualVI app."),
                text_object(&super::arabic::shape("تلبيستي")),
                text_object(&super::arabic::shape("تلبيستك الخاصة من برنامج مانيوال")),
            ]);
        }
    }
    let list = dir.join("list.txt");
    let masks = dir.join("masks.txt");
    let now = [stamp(&list), stamp(&masks)];
    let text = std::fs::read_to_string(&list).unwrap_or_default();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.len() >= 6).collect();
    let mask_text = std::fs::read_to_string(&masks).unwrap_or_default();
    let mask_lines: Vec<Vec<&str>> = mask_text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.len() >= 5).collect();
    let hex = |s: &str| u64::from_str_radix(s, 16).ok();
    let mut names: Vec<&str> = lines.iter().map(|w| w[0]).collect();
    names.dedup();
    let Ok(mut cars) = CARS.lock() else { return };
    let Ok(mut seen) = LIST.lock() else { return };
    let changed = *seen != now
        || names.iter().any(|n| stamp(&dir.join(format!("{n}.rgba"))) != cars.iter().find(|c| c.name == *n).map(|c| c.stamp));
    if !changed {
        return;
    }
    *seen = now;
    // 2048 x 2048, four bytes a pixel.
    let want: u64 = 2048 * 2048 * 4;
    let mut pieces = Vec::new();
    let mut mods = Vec::new();
    let mut looks = Vec::new();
    let mut pairs = Vec::new();
    for name in names {
        let path = dir.join(format!("{name}.rgba"));
        let Some(at) = stamp(&path) else { continue };
        if at.0 != want {
            tracing::warn!(car = name, size = at.0, want, "liveries: picture of the wrong size, left out");
            continue;
        }
        // The car's look to point at a mask, if the app gave one: (key, stock mask, lent texture).
        let look = mask_lines
            .iter()
            .find(|w| w[0] == name && w[1] == "look")
            .and_then(|w| Some((hex(w[2])? as u32, hex(w[3])?, hex(w[4])?)));
        let (tex, mask) = match cars.iter().find(|c| c.name == name && c.stamp == at && c.masked == look.is_some()) {
            Some(c) => (c.tex, c.mask),
            None => {
                let Ok(mut rgba) = std::fs::read(&path) else { continue };
                if rgba.len() as u64 != want {
                    continue;
                }
                // A mask only for a picture that has clear pixels (else the picture covers the car, as ever).
                let mask = if look.is_some() && rgba.chunks_exact(4).any(|p| p[3] < 255) {
                    let m = mask_of(&rgba);
                    spread(&mut rgba, 2048, 2048);
                    Some(&*Box::leak(build(&PICTURE, &m).into_boxed_slice()))
                } else {
                    None
                };
                // (A car whose own picture is the larger kind has a piece of that kind's largest size.)
                let large = lines.iter().any(|w| w[0] == name && hex(w[4]) == Some(0x40_0000));
                let tex: &'static [u8] = Box::leak(build(if large { &SHEET } else { &PICTURE }, &rgba).into_boxed_slice());
                cars.retain(|c| c.name != name);
                cars.push(Car { name: name.to_string(), stamp: at, masked: look.is_some(), tex, mask });
                tracing::info!(car = name, mask = mask.is_some(), "liveries: picture ready");
                (tex, mask)
            }
        };
        // A piece is a whole stretch of the texture (the small mips, or one of the three big ones).
        let cut = |tex: &'static [u8], place: i64, size: u64| usize::try_from(place).ok().and_then(|from| tex.get(from..from.checked_add(size as usize)?));
        for w in lines.iter().filter(|w| w[0] == name) {
            let (Some(key), Some(offset), Some(compressed), Some(size), Ok(place)) = (hex(w[1]), hex(w[2]), hex(w[3]), hex(w[4]), w[5].parse::<i64>()) else {
                continue;
            };
            let Some(bytes) = cut(tex, place, size) else { continue };
            pieces.push(Piece { offset, compressed: compressed as u32, bytes });
            if !mods.contains(&(key as u32)) {
                mods.push(key as u32);
            }
        }
        // (The car's lines under two names: its own first, then its game car's.)
        let mut own: Vec<u32> = lines.iter().filter(|w| w[0] == name).filter_map(|w| hex(w[1])).map(|k| k as u32).collect();
        own.dedup();
        if own.len() == 2 {
            pairs.push((own[0], own[1]));
        }
        let (Some(mask), Some((key, stock, lent))) = (mask, look) else { continue };
        let before = pieces.len();
        for w in mask_lines.iter().filter(|w| w[0] == name && w[1] == "piece" && w.len() >= 6) {
            let (Some(offset), Some(compressed), Some(size), Ok(place)) = (hex(w[2]), hex(w[3]), hex(w[4]), w[5].parse::<i64>()) else {
                continue;
            };
            let Some(bytes) = cut(mask, place, size) else { continue };
            pieces.push(Piece { offset, compressed: compressed as u32, bytes });
        }
        // (A mask with a piece missing would leave the lent picture half shown: then the look stays as it is.)
        if pieces.len() - before == 4 {
            looks.push(Look { key, stock, lent });
        } else {
            pieces.truncate(before);
            tracing::warn!(car = name, "liveries: the mask's pieces are not four; the picture covers the car");
        }
    }
    tracing::info!(cars = mods.len(), pieces = pieces.len(), masks = looks.len(), "liveries: list read");
    if let Ok(mut p) = PIECES.lock() {
        *p = pieces;
    }
    if let Ok(mut m) = MODS.lock() {
        *m = mods;
    }
    if let Ok(mut p) = PAIRS.lock() {
        *p = pairs;
    }
    if let Ok(mut l) = LOOKS.lock() {
        *l = looks;
    }
}

/// The mask of a picture: red = the picture's alpha, green and blue as the game's stock mask has them.
fn mask_of(rgba: &[u8]) -> Vec<u8> {
    let mut m = vec![0u8; rgba.len()];
    for (o, p) in m.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        o.copy_from_slice(&[p[3], MASK_GREEN, MASK_BLUE, 255]);
    }
    m
}

/// Spreads the picture's colours under its clear pixels and makes every pixel solid (the mask says where the
/// picture shows): each clear pixel takes the mean of what is drawn around it, from the nearest size at
/// which something is. A pixel partly clear keeps its own colour.
fn spread(rgba: &mut [u8], w: usize, h: usize) {
    // The sizes below, each pixel the alpha-weighted sum of its four: (r, g, b, weight).
    let mut levels: Vec<(usize, usize, Vec<[u32; 4]>)> = Vec::new();
    let first: Vec<[u32; 4]> = rgba
        .chunks_exact(4)
        .map(|p| {
            let a = u32::from(p[3]);
            [u32::from(p[0]) * a, u32::from(p[1]) * a, u32::from(p[2]) * a, a]
        })
        .collect();
    levels.push((w, h, first));
    while let Some((lw, lh, last)) = levels.last() {
        if *lw <= 1 && *lh <= 1 {
            break;
        }
        let (nw, nh) = ((*lw / 2).max(1), (*lh / 2).max(1));
        let mut next = vec![[0u32; 4]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut s = [0u64; 4];
                for (sx, sy) in [(2 * x, 2 * y), (2 * x + 1, 2 * y), (2 * x, 2 * y + 1), (2 * x + 1, 2 * y + 1)] {
                    let p = last[sy.min(*lh - 1) * *lw + sx.min(*lw - 1)];
                    for c in 0..4 {
                        s[c] += u64::from(p[c]);
                    }
                }
                // Kept small: the weight to at most 255 a pixel again.
                let k = (s[3] / 255).max(1);
                next[y * nw + x] = [(s[0] / k) as u32, (s[1] / k) as u32, (s[2] / k) as u32, (s[3] / k) as u32];
            }
        }
        levels.push((nw, nh, next));
    }
    // Downwards again: a pixel with nothing drawn takes the colour of the size above it.
    let mut colour: Vec<[u8; 3]> = vec![[0; 3]; 1];
    for i in (0..levels.len()).rev() {
        let (lw, lh, level) = &levels[i];
        let (pw, ph) = levels.get(i + 1).map_or((1, 1), |l| (l.0, l.1));
        let mut now = vec![[0u8; 3]; lw * lh];
        for y in 0..*lh {
            for x in 0..*lw {
                let p = level[y * lw + x];
                now[y * lw + x] = if p[3] > 0 {
                    // (The sums were brought down each on its own: a quotient may come out a little over.)
                    [(p[0] / p[3]).min(255) as u8, (p[1] / p[3]).min(255) as u8, (p[2] / p[3]).min(255) as u8]
                } else {
                    colour[(y / 2).min(ph - 1) * pw + (x / 2).min(pw - 1)]
                };
            }
        }
        colour = now;
    }
    for (p, c) in rgba.chunks_exact_mut(4).zip(&colour) {
        p.copy_from_slice(&[c[0], c[1], c[2], 255]);
    }
}

/// The game's calls that read a look's mask come to us first ([`on_mask`]): a look of ours is pointed at
/// its mask right before it is put on a car, however soon after its loading that is. (Without the hook the
/// worker's [`patch`] alone does it, within two seconds of the loading.)
pub(crate) fn install() {
    let b = super::base();
    if b == 0 || HOOKED.load(Relaxed) != 0 {
        return;
    }
    let mut done = 0;
    for site in MASK_CALLS {
        // SAFETY: the game's mapped code, changed only where it is that call.
        match unsafe { super::hook::redirect_call((b + site) as usize, (b + MASK_NAME) as usize, on_mask) } {
            Ok(()) => done += 1,
            Err(e) => tracing::warn!(error = %e, "liveries: a reader of the looks' masks is not hooked"),
        }
    }
    HOOKED.store(if done == MASK_CALLS.len() { 1 } else { 2 }, Relaxed);
    tracing::info!(done, of = MASK_CALLS.len(), "liveries: the looks' masks are watched");
}

/// Before the game reads a look's mask: ours gets its own.
unsafe extern "C" fn on_mask(regs: *mut super::hook::Regs) {
    // SAFETY: the trampoline's saved registers.
    let entry = unsafe { (*regs).rcx };
    if entry == 0 || !PATCH.load(Relaxed) {
        return;
    }
    let Some(at) = super::peek::<u64>(entry + 0x10).filter(|&p| super::pointer_ok(p)) else { return };
    let Some(key) = super::peek::<u32>(at + 8) else { return };
    let Ok(looks) = LOOKS.lock() else { return };
    let Some(l) = looks.iter().find(|l| l.key == key) else { return };
    if super::peek::<u64>(at + 0x10) == Some(l.stock) && write(at + 0x10, l.lent) {
        tracing::info!(look = format_args!("{key:08x}"), at = format_args!("{at:#x}"), "liveries: the look takes its mask as it is put on");
    }
}

/// Points the cars' look records at their masks. A record is in its car's own data, loaded with the car and
/// gone with it: it is asked of the game's map of looks each time, and touched only while it has its stock
/// mask (a look loaded anew has it again).
pub(crate) fn patch() {
    if !PATCH.load(Relaxed) {
        return;
    }
    let Ok(looks) = LOOKS.lock() else { return };
    for l in looks.iter() {
        let Some(at) = record(l.key) else { continue };
        if super::peek::<u64>(at + 0x10) == Some(l.stock) && write(at + 0x10, l.lent) {
            tracing::info!(look = format_args!("{:08x}", l.key), at = format_args!("{at:#x}"), "liveries: the look takes its mask");
        }
    }
}

/// The loaded look record with `key` (its key at +8, its mask's hash at +0x10, its picture's at +0x20).
fn record(key: u32) -> Option<u64> {
    let at = super::peek::<u64>(super::kits::find_look(key)? + 0x10).filter(|&p| super::pointer_ok(p))?;
    (super::peek::<u32>(at + 8) == Some(key)).then_some(at)
}

/// Eight bytes written into the game's data, or not at all.
fn write(at: u64, value: u64) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut done = 0usize;
    // SAFETY: a write that fails instead of faulting, of our own eight bytes.
    unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, (&raw const value).cast(), 8, &mut done) != 0 && done == 8 }
}

/// Test builds: where the two words `first`, `second` stand together (8-aligned) in the game's own data: the
/// memory the game took for itself, read in stretches that may fail (memory that goes away meanwhile) without
/// harm. (The check of [`record`] against the memory itself.)
#[cfg(feature = "shop-diag")]
fn scan(first: u64, second: u64) -> Option<u64> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const STRETCH: usize = 1 << 20;
    let mut buffer = vec![0u64; STRETCH / 8 + 1];
    let (mut at, end) = (0x1_0000u64, 0x7fff_0000_0000u64);
    while at < end {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query only.
        if unsafe { VirtualQuery(at as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (start, stop) = (mbi.BaseAddress as u64, mbi.BaseAddress as u64 + mbi.RegionSize as u64);
        if mbi.State == MEM_COMMIT && mbi.Type == MEM_PRIVATE && mbi.Protect == PAGE_READWRITE {
            let mut from = start.max(at) & !7;
            while from < stop {
                // (One word more than the stretch, so that a pair across two stretches is seen.)
                let bytes = ((stop - from) as usize).min(STRETCH + 8);
                let mut got = 0usize;
                // SAFETY: into our own buffer, at most its size.
                let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), from as *const _, buffer.as_mut_ptr().cast(), bytes, &mut got) };
                if ok != 0 && got >= 16 {
                    if let Some(k) = buffer[..got / 8].windows(2).position(|w| w[0] == first && w[1] == second) {
                        return Some(from + 8 * k as u64);
                    }
                }
                from += STRETCH as u64;
            }
        }
        at = stop.max(at + 0x1000);
    }
    None
}

/// Test builds: whether the looks are pointed at their masks, and where each look stands now: as the game's
/// map tells it, and as the memory itself shows it (the record's address is 8 before the key's).
#[cfg(feature = "shop-diag")]
pub(crate) fn test_patch(on: bool) {
    PATCH.store(on, Relaxed);
    let Ok(looks) = LOOKS.lock() else { return };
    for l in looks.iter() {
        let by_map = record(l.key);
        let mask = by_map.and_then(|at| super::peek::<u64>(at + 0x10));
        let started = std::time::Instant::now();
        let stock = scan(u64::from(l.key), l.stock).map(|a| a - 8);
        let lent = scan(u64::from(l.key), l.lent).map(|a| a - 8);
        tracing::info!(on, look = format_args!("{:08x}", l.key), map = format_args!("{:x}", by_map.unwrap_or(0)), mask = format_args!("{:x}", mask.unwrap_or(0)),
            stock = format_args!("{:x}", stock.unwrap_or(0)), lent = format_args!("{:x}", lent.unwrap_or(0)), ms = started.elapsed().as_millis() as u64, "liveries: looks in memory");
    }
}

/// The piece of the user's picture a read asks for, if it is one of a livery's: (name, place, bytes).
pub(crate) fn piece(offset: u64, compressed: u32, size: u32) -> Option<(&'static str, u32, &'static [u8])> {
    let pieces = PIECES.lock().ok()?;
    // (The read's size: the compressed bytes, exact or rounded up, at most to the next piece.)
    let p = pieces.iter().find(|p| {
        p.offset == offset && p.bytes.len() == size as usize && compressed <= p.compressed && compressed + 0x1000 > p.compressed
    })?;
    Some(("livery", 0, p.bytes))
}

/// The liveries the garage found for the car in it: whether one is the user's.
pub(crate) fn listed(keys: &[u32]) {
    let ours = MODS.lock().ok().and_then(|m| keys.iter().copied().find(|k| m.contains(k))).unwrap_or(0);
    let pair = PAIRS.lock().ok().and_then(|p| p.iter().copied().find(|(own, _)| keys.contains(own)));
    if let Ok(mut g) = IN_GARAGE.lock() {
        *g = pair;
    }
    if CURRENT.swap(ours, Relaxed) != ours {
        tracing::info!(livery = format_args!("{ours:08x}"), "liveries: the car in the garage");
    }
}

/// The native that gives the items a row of the garage's menu may show: `(row)` -> (item keys, count).
const MEMBERS: u32 = 0x4A8_4790;
/// The added car in the garage: (its own livery item, its game car's).
static IN_GARAGE: Mutex<Option<(u32, u32)>> = Mutex::new(None);

/// After a native call of the garage's script. The menu shows only the items its row names, and an added
/// car's own livery item is not one of them: while that car is in the garage its item stands in the row's
/// list where its game car's item is, and any other time the game car's item is back.
pub(crate) fn native_post(handler: u32, ret: u64, retc: u32) {
    if handler != MEMBERS || ret == 0 || retc < 2 {
        return;
    }
    let (Some(at), Some(count)) = (peek::<u64>(ret), peek::<u32>(ret + 8)) else { return };
    if count == 0 || count > 0x2000 || !super::pointer_ok(at) || peek::<u32>(at + 4 * u64::from(count - 1)).is_none() {
        return;
    }
    let Ok(pairs) = PAIRS.lock() else { return };
    if pairs.is_empty() {
        return;
    }
    let here = IN_GARAGE.lock().ok().and_then(|g| *g);
    for i in 0..u64::from(count) {
        let Some(key) = peek::<u32>(at + 4 * i) else { return };
        let to = match here {
            Some((own, game)) if key == game || key == own => own,
            _ => match pairs.iter().find(|p| p.0 == key) {
                Some(p) => p.1,
                None => continue,
            },
        };
        if to != key {
            // SAFETY: an element of the row's own list, inside its count; a key for a key.
            unsafe { ((at + 4 * i) as *mut u32).write_unaligned(to) };
            tracing::info!(was = format_args!("{key:08x}"), now = format_args!("{to:08x}"), "liveries: the row's list is set for the car in the garage");
        }
    }
}

/// The text object for the item's name or description, while the car in the garage has the user's livery.
pub(crate) fn label(key: u32) -> Option<u64> {
    if (key != NAME && key != ABOUT) || CURRENT.load(Relaxed) == 0 {
        return None;
    }
    let texts = (*TEXTS.lock().ok()?)?;
    let i = usize::from(key == ABOUT) + if super::arabic::on() { 2 } else { 0 };
    Some(texts[i].as_ptr() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_fills_clear_pixels_from_what_is_drawn() {
        // 8x8: a red square of 2x2 at (1,1), a half-clear blue pixel at (6,6), the rest clear.
        let (w, h) = (8usize, 8usize);
        let mut p = vec![0u8; w * h * 4];
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
            p[(y * w + x) * 4..][..4].copy_from_slice(&[200, 10, 20, 255]);
        }
        p[(6 * w + 6) * 4..][..4].copy_from_slice(&[0, 0, 250, 128]);
        let mask = mask_of(&p);
        spread(&mut p, w, h);
        let at = |x: usize, y: usize| [p[(y * w + x) * 4], p[(y * w + x) * 4 + 1], p[(y * w + x) * 4 + 2], p[(y * w + x) * 4 + 3]];
        // Every pixel solid; drawn ones as they were; a clear one beside the red square red, beside the blue one blue.
        assert!(p.chunks_exact(4).all(|c| c[3] == 255));
        assert_eq!(at(1, 1), [200, 10, 20, 255]);
        assert_eq!(at(6, 6), [0, 0, 250, 255]);
        assert_eq!(at(0, 0), [200, 10, 20, 255]);
        assert_eq!(at(3, 3), [200, 10, 20, 255]);
        assert_eq!(at(7, 7), [0, 0, 250, 255]);
        // The mask: the picture's alpha in red.
        assert_eq!(&mask[(w + 1) * 4..][..4], &[255, MASK_GREEN, MASK_BLUE, 255]);
        assert_eq!(&mask[..4], &[0, MASK_GREEN, MASK_BLUE, 255]);
        assert_eq!(mask[(6 * w + 6) * 4], 128);
    }

    /// `LIVERY_RGBA=<a sheet's .rgba> LIVERY_OUT=<file>`: the sheet spread out, written as it goes to the encoder.
    #[test]
    #[ignore]
    fn dump_spread() {
        let mut p = std::fs::read(std::env::var("LIVERY_RGBA").unwrap()).unwrap();
        spread(&mut p, 2048, 2048);
        std::fs::write(std::env::var("LIVERY_OUT").unwrap(), &p).unwrap();
    }
}
