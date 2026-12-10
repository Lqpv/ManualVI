//! The black bars above and below the picture (letterbox): their height is worked out at `0x141914942`,
//! `vmulps xmm0, xmm2, xmm0` (`c5 e8 59 c0`). Turned into `vxorps xmm0, xmm2, xmm2` (`c5 e8 57 c2`) it is
//! always 0: no bars. Only the instruction's last two bytes differ (an aligned pair, written at once, so a
//! thread running there meets the old instruction or the new one, never half of each). Anything else
//! found there is left alone. Put back when turned off.

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU8, Ordering::Relaxed};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::peek;

const SITE: u64 = 0x1914942;
const HEAD: [u8; 2] = [0xc5, 0xe8];
/// The instruction's last two bytes (little-endian u16): with the bars, without.
const BARS: u16 = u16::from_le_bytes([0x59, 0xc0]);
const NO_BARS: u16 = u16::from_le_bytes([0x57, 0xc2]);

/// Asked for: the bars removed (the menu, menu.ini `bars=0`).
pub static REMOVE: AtomicBool = AtomicBool::new(false);
/// What the code is now: 0 not looked at, 1 bars, 2 no bars, 3 not ours to touch (unknown bytes).
static NOW: AtomicU8 = AtomicU8::new(0);

/// Brings the code in line with [`REMOVE`] (the menu's thread, often: cheap when nothing changes).
pub fn sync() {
    let base = super::base();
    if base == 0 || NOW.load(Relaxed) == 3 {
        return;
    }
    let want = if REMOVE.load(Relaxed) { 2 } else { 1 };
    if NOW.load(Relaxed) == want {
        return;
    }
    let at = base + SITE;
    let (Some(head), Some(tail)) = (peek::<[u8; 2]>(at), peek::<u16>(at + 2)) else { return };
    let found = match (head, tail) {
        (HEAD, BARS) => 1,
        (HEAD, NO_BARS) => 2,
        _ => {
            tracing::warn!(bytes = format_args!("{head:02x?} {tail:#06x}"), "manual6: letterbox code not as expected: left alone");
            NOW.store(3, Relaxed);
            return;
        }
    };
    if found != want {
        let value = if want == 2 { NO_BARS } else { BARS };
        // SAFETY: two mapped bytes of the title's code, made writable for the write; aligned, so the store is
        // one access.
        let ok = unsafe {
            let p = (at + 2) as *mut u16;
            let mut was = 0;
            if VirtualProtect(p as *const _, 2, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
                false
            } else {
                (*(p as *const AtomicU16)).store(value, Relaxed);
                let mut back = 0;
                VirtualProtect(p as *const _, 2, was, &mut back);
                FlushInstructionCache(GetCurrentProcess(), at as *const _, 4);
                true
            }
        };
        if !ok {
            tracing::warn!("manual6: letterbox code could not be changed");
            NOW.store(3, Relaxed);
            return;
        }
    }
    NOW.store(want, Relaxed);
    tracing::info!(bars = want == 1, "manual6: letterbox");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_aligned_and_the_bytes_are_the_instructions() {
        assert_eq!((SITE + 2) % 2, 0);
        assert_eq!(BARS.to_le_bytes(), [0x59, 0xc0]);
        assert_eq!(NO_BARS.to_le_bytes(), [0x57, 0xc2]);
    }
}
