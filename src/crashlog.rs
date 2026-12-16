//! Test builds only: writes down where the process was when it ran into memory that is not code (the
//! start-up crash), in `logs\manual6-crash.txt`: the thread, the address, and the stack's values with the
//! module each one points into.

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[repr(C)]
struct Record {
    code: u32,
    flags: u32,
    next: *mut Record,
    address: usize,
    count: u32,
    info: [usize; 15],
}

#[repr(C)]
struct Pointers {
    record: *const Record,
    context: *const u8,
}

unsafe extern "system" {
    fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*const Pointers) -> i32) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut usize) -> i32;
    fn GetModuleFileNameW(module: usize, name: *mut u16, size: u32) -> u32;
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentThread() -> isize;
    fn GetThreadDescription(thread: isize, text: *mut *mut u16) -> i32;
    fn IsBadReadPtr(at: *const c_void, size: usize) -> i32;
}

static SEEN: AtomicU32 = AtomicU32::new(0);

/// "module+offset" for an address inside a loaded module.
unsafe fn place(at: usize) -> Option<String> {
    let mut module = 0usize;
    // FROM_ADDRESS | UNCHANGED_REFCOUNT
    if unsafe { GetModuleHandleExW(4 | 2, at as *const u16, &mut module) } == 0 || module == 0 {
        return None;
    }
    let mut name = [0u16; 520];
    let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 520) } as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    let name = name.rsplit(['\\', '/']).next().unwrap_or("").to_owned();
    Some(format!("{name}+{:#x}", at - module))
}

unsafe extern "system" fn seen(p: *const Pointers) -> i32 {
    // SAFETY: the system's exception pointers.
    unsafe {
        let r = &*(*p).record;
        // Running memory that is not code (8).
        let wild = r.code == 0xc000_0005 && r.count >= 2 && r.info[0] == 8;
        if !wild || SEEN.fetch_add(1, Relaxed) >= 4 {
            return 0;
        }
        let context = (*p).context;
        // CONTEXT (x64): Rsp at 0x98, Rip at 0xf8.
        let rsp = (context.add(0x98) as *const usize).read_unaligned();
        let rip = (context.add(0xf8) as *const usize).read_unaligned();
        let mut text = format!("fault code={:#x} at={:#x} kind={} target={:#x} rip={:#x} rsp={:#x} thread={}", r.code, r.address, r.info[0], r.info[1], rip, rsp, GetCurrentThreadId());
        let mut name: *mut u16 = std::ptr::null_mut();
        if GetThreadDescription(GetCurrentThread(), &mut name) >= 0 && !name.is_null() {
            let mut n = 0;
            while *name.add(n) != 0 && n < 200 {
                n += 1;
            }
            text += &format!(" name={:?}", String::from_utf16_lossy(std::slice::from_raw_parts(name, n)));
        }
        text += &format!(" rip_in={:?}\n", place(rip));
        for i in 0..160 {
            let at = rsp + 8 * i;
            if IsBadReadPtr(at as *const c_void, 8) != 0 {
                break;
            }
            let v = (at as *const usize).read_unaligned();
            if let Some(w) = place(v) {
                text += &format!("  +{:#05x} {v:#x} {w}\n", 8 * i);
            }
        }
        let path = crate::root().join("logs").join("manual6-crash.txt");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(text.as_bytes());
        }
    }
    0
}

pub(crate) fn start() {
    // SAFETY: a handler of the right shape, kept for the life of the process; it only reads.
    unsafe { AddVectoredExceptionHandler(1, seen) };
}
