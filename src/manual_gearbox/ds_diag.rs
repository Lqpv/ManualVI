//! Test only (feature `shop-diag`): every DirectStorage read the game asks for, logged to
//! `logs\manual6-ds.txt` (offset, sizes, options, destination), as [`super::stickers`] sees them.

use std::io::Write;
use std::sync::Mutex;

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub(crate) fn request(req: *const u8) {
    // SAFETY: the game's 0x48-byte request, as the caller has it.
    let (options, dest, dsize, source, offset, ssize) = unsafe {
        (
            (req as *const u64).read_unaligned(),
            (req.add(8) as *const u64).read_unaligned(),
            (req.add(0x18) as *const u32).read_unaligned(),
            (req.add(0x20) as *const u64).read_unaligned(),
            (req.add(0x28) as *const u64).read_unaligned(),
            (req.add(0x30) as *const u32).read_unaligned(),
        )
    };
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut g = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = std::fs::File::create(super::shop_diag::logs().join("manual6-ds.txt")).ok();
    }
    if let Some(f) = g.as_mut() {
        let _ = writeln!(f, "{ms} src={source:x} off={offset:x} ssize={ssize:x} dst={dest:x}+{dsize:x} opt={options:x}");
    }
}

/// Test only: other bytes for a read. `logs\manual6-swap.txt` has lines `<file offset hex> <size hex>
/// <place hex> <file>`: a read of that offset and size gets the file's bytes from that place on. The list is
/// read again when it changes (the old bytes are kept: a read may still be using them).
pub(crate) fn swap(offset: u64, size: u32) -> Option<&'static [u8]> {
    type List = Vec<(u64, u32, &'static [u8])>;
    static SWAPS: Mutex<Option<(std::time::SystemTime, List)>> = Mutex::new(None);
    let path = super::shop_diag::logs().join("manual6-swap.txt");
    let stamp = std::fs::metadata(&path).ok()?.modified().ok()?;
    let mut g = SWAPS.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().map(|s| s.0) != Some(stamp) {
        let mut list = List::new();
        let mut files: Vec<(String, &'static [u8])> = Vec::new();
        for line in std::fs::read_to_string(&path).unwrap_or_default().lines() {
            let mut w = line.splitn(4, ' ');
            let (Some(o), Some(s), Some(p), Some(f)) = (w.next(), w.next(), w.next(), w.next()) else { continue };
            let (Ok(o), Ok(s), Ok(p)) = (u64::from_str_radix(o, 16), u32::from_str_radix(s, 16), usize::from_str_radix(p, 16)) else { continue };
            let f = f.trim();
            let bytes = match files.iter().find(|x| x.0 == f) {
                Some(x) => x.1,
                None => {
                    let Ok(b) = std::fs::read(f) else { continue };
                    let b: &'static [u8] = Box::leak(b.into_boxed_slice());
                    files.push((f.to_owned(), b));
                    b
                }
            };
            if p + s as usize <= bytes.len() {
                list.push((o, s, &bytes[p..]));
            }
        }
        tracing::info!(pieces = list.len(), "ds diag: swap list read");
        *g = Some((stamp, list));
    }
    let hit = g.as_ref()?.1.iter().find(|x| x.0 == offset && x.1 == size).map(|x| x.2);
    if hit.is_some() {
        tracing::info!(offset = format_args!("{offset:#x}"), size = format_args!("{size:#x}"), "ds diag: a read swapped");
    }
    hit
}
