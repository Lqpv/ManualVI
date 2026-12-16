//! Test builds only: which code reads or writes eight bytes of memory. A data breakpoint of the processor's
//! is set on every thread of the process; each place it fires from is written once to `logs\manual6-watch.txt`
//! (the code's offset in its module, and the callers found on the stack).

use std::ffi::c_void;
use std::io::Write;
use std::sync::Mutex;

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
    context: *mut u8,
}

#[repr(C)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    thread: u32,
    process: u32,
    base_pri: i32,
    delta_pri: i32,
    flags: u32,
}

/// CONTEXT (x64), 16-aligned: ContextFlags 0x30, Dr0 0x48, Dr6 0x68, Dr7 0x70, Rsp 0x98, Rip 0xf8.
#[repr(C, align(16))]
struct Context([u8; 0x4d0]);

unsafe extern "system" {
    fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*const Pointers) -> i32) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut usize) -> i32;
    fn GetModuleFileNameW(module: usize, name: *mut u16, size: u32) -> u32;
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcessId() -> u32;
    fn IsBadReadPtr(at: *const c_void, size: usize) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> isize;
    fn Thread32First(snapshot: isize, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: isize, entry: *mut ThreadEntry) -> i32;
    fn OpenThread(access: u32, inherit: i32, thread: u32) -> isize;
    fn SuspendThread(thread: isize) -> u32;
    fn ResumeThread(thread: isize) -> u32;
    fn GetThreadContext(thread: isize, context: *mut Context) -> i32;
    fn SetThreadContext(thread: isize, context: *const Context) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

static SEEN: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
static STARTED: std::sync::Once = std::sync::Once::new();

unsafe fn place(at: usize) -> Option<String> {
    let mut module = 0usize;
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
        if r.code != 0x8000_0004 {
            return 0;
        }
        let context = (*p).context;
        let dr6 = (context.add(0x68) as *const usize).read_unaligned();
        if dr6 & 1 == 0 {
            return 0;
        }
        (context.add(0x68) as *mut usize).write_unaligned(0);
        let rsp = (context.add(0x98) as *const usize).read_unaligned();
        let rip = (context.add(0xf8) as *const usize).read_unaligned();
        let first = match SEEN.try_lock() {
            Ok(mut s) => {
                if let Some(k) = s.iter().position(|e| e.0 == rip) {
                    s[k].1 += 1;
                    false
                } else if s.len() < 200 {
                    s.push((rip, 1));
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        };
        if first {
            let mut text = format!("hit after rip={:?} thread={}", place(rip), GetCurrentThreadId());
            let mut found = 0;
            for i in 0..400 {
                let at = rsp + 8 * i;
                if IsBadReadPtr(at as *const c_void, 8) != 0 || found >= 10 {
                    break;
                }
                let v = (at as *const usize).read_unaligned();
                if let Some(w) = place(v) {
                    if w.starts_with("larp-image") {
                        text += &format!(" <{}", w.rsplit('+').next().unwrap_or(""));
                        found += 1;
                    }
                }
            }
            text.push('\n');
            let path = crate::root().join("logs").join("manual6-watch.txt");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = f.write_all(text.as_bytes());
            }
        }
    }
    // Carry on where it was.
    -1
}

/// Watches the eight bytes at `at` on every thread there is now (0: watches nothing).
pub(crate) fn set(at: usize) {
    // SAFETY: a handler of the right shape, kept for the life of the process.
    STARTED.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, seen);
    });
    if let Ok(mut s) = SEEN.lock() {
        s.clear();
    }
    let mut done = 0;
    // SAFETY: the process's own threads, each held still while its debug registers are set.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(4, 0);
        if snapshot == -1 {
            return;
        }
        let mut e = ThreadEntry { size: size_of::<ThreadEntry>() as u32, usage: 0, thread: 0, process: 0, base_pri: 0, delta_pri: 0, flags: 0 };
        let (me, pid) = (GetCurrentThreadId(), GetCurrentProcessId());
        let mut more = Thread32First(snapshot, &mut e) != 0;
        while more {
            if e.process == pid && e.thread != me {
                // GET_CONTEXT | SET_CONTEXT | SUSPEND_RESUME
                let t = OpenThread(0x8 | 0x10 | 0x2, 0, e.thread);
                if t != 0 {
                    if SuspendThread(t) != u32::MAX {
                        let mut c = Context([0; 0x4d0]);
                        // CONTEXT_AMD64 | DEBUG_REGISTERS
                        (c.0.as_mut_ptr().add(0x30) as *mut u32).write_unaligned(0x10_0010);
                        if GetThreadContext(t, &mut c) != 0 {
                            (c.0.as_mut_ptr().add(0x48) as *mut usize).write_unaligned(at);
                            (c.0.as_mut_ptr().add(0x68) as *mut usize).write_unaligned(0);
                            // Local enable 0; read or write (11), eight bytes long (10).
                            let dr7: usize = if at == 0 { 0 } else { 1 | 0b11 << 16 | 0b10 << 18 };
                            (c.0.as_mut_ptr().add(0x70) as *mut usize).write_unaligned(dr7);
                            (c.0.as_mut_ptr().add(0x30) as *mut u32).write_unaligned(0x10_0010);
                            if SetThreadContext(t, &c) != 0 {
                                done += 1;
                            }
                        }
                        ResumeThread(t);
                    }
                    CloseHandle(t);
                }
            }
            more = Thread32Next(snapshot, &mut e) != 0;
        }
        CloseHandle(snapshot);
    }
    tracing::info!(at = format_args!("{at:#x}"), threads = done, "watch: set");
}

/// What fired so far: each place and how often.
pub(crate) fn report() {
    let Ok(s) = SEEN.lock() else { return };
    for (rip, n) in s.iter() {
        // SAFETY: a module lookup only.
        tracing::info!(after = ?unsafe { place(*rip) }, times = n, "watch: place");
    }
}
