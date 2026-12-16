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

use super::stickers::{build, text_object, PICTURE};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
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
    tex: &'static [u8],
}

static PIECES: Mutex<Vec<Piece>> = Mutex::new(Vec::new());
/// The mods (each car's bad-paint livery) that have a picture of the user's.
static MODS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static CARS: Mutex<Vec<Car>> = Mutex::new(Vec::new());
static LIST: Mutex<Option<(u64, SystemTime)>> = Mutex::new(None);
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
    let now = stamp(&list);
    let text = std::fs::read_to_string(&list).unwrap_or_default();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.len() >= 6).collect();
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
    for name in names {
        let path = dir.join(format!("{name}.rgba"));
        let Some(at) = stamp(&path) else { continue };
        if at.0 != want {
            tracing::warn!(car = name, size = at.0, want, "liveries: picture of the wrong size, left out");
            continue;
        }
        let tex = match cars.iter().find(|c| c.name == name && c.stamp == at) {
            Some(c) => c.tex,
            None => {
                let Ok(rgba) = std::fs::read(&path) else { continue };
                if rgba.len() as u64 != want {
                    continue;
                }
                let tex: &'static [u8] = Box::leak(build(&PICTURE, &rgba).into_boxed_slice());
                cars.retain(|c| c.name != name);
                cars.push(Car { name: name.to_string(), stamp: at, tex });
                tracing::info!(car = name, "liveries: picture ready");
                tex
            }
        };
        for w in lines.iter().filter(|w| w[0] == name) {
            let hex = |s: &str| u64::from_str_radix(s, 16).ok();
            let (Some(key), Some(offset), Some(compressed), Some(size), Ok(place)) = (hex(w[1]), hex(w[2]), hex(w[3]), hex(w[4]), w[5].parse::<i64>()) else {
                continue;
            };
            // A piece is a whole stretch of the texture (the small mips, or one of the three big ones).
            let Some(bytes) = usize::try_from(place).ok().and_then(|from| tex.get(from..from.checked_add(size as usize)?)) else {
                continue;
            };
            pieces.push(Piece { offset, compressed: compressed as u32, bytes });
            if !mods.contains(&(key as u32)) {
                mods.push(key as u32);
            }
        }
    }
    tracing::info!(cars = mods.len(), pieces = pieces.len(), "liveries: list read");
    if let Ok(mut p) = PIECES.lock() {
        *p = pieces;
    }
    if let Ok(mut m) = MODS.lock() {
        *m = mods;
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
    if CURRENT.swap(ours, Relaxed) != ours {
        tracing::info!(livery = format_args!("{ours:08x}"), "liveries: the car in the garage");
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
