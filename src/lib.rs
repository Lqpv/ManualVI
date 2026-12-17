//! Manual 6 (gearbox, clutch, no forced brake, torque fixes) as a larp mod DLL.
//!
//! larp loads every `.dll` in `Larp\mods` before it maps the game. This DLL then:
//! - asks Windows to tell it of each module loaded (`LdrRegisterDllNotification`): the game image is one
//!   (larp maps it with `LoadLibraryExW`, entry point and imports removed), recognised by the gearbox
//!   update's bytes at its RVA, and the hooks go in at once, before any game code runs;
//! - takes the pad readings larp asks XInput for (`XInputGetState` in larp.exe's import table) through the
//!   gearbox's `filter_pad`, so the shift taps, the switch and the clutch never reach the game;
//! - keeps the gear display's line in `Larp\logs\manual6-hud.txt` and starts `mods\manual6\Gear-Overlay.ps1`
//!   (a see-through, click-through window drawn over the game).
//! Logs go to `Larp\logs\manual6.log`.
//! Every runner of larp's family (its forks, whatever their names) loads it the same way, from its own mods
//! folder; nothing here goes by the runner's name. A runner that reads the pads through SDL3 instead of
//! XInput is filtered there: see [`sdl`].
//! License: see LICENSE (Copyright (c) 2026 Lqpv).

#![allow(clippy::missing_safety_doc)]

#[cfg(feature = "shop-diag")]
mod crashlog;
#[cfg(feature = "shop-diag")]
mod watch;
mod manual_gearbox;
mod menu;
mod sdl;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Win32::Foundation::{HMODULE, MAX_PATH};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE;

static OWN: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static ROOT: OnceLock<PathBuf> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        OWN.store(module as usize, Relaxed);
        if !std::env::var("MANUAL6").is_ok_and(|v| v == "0" || v == "off") {
            start();
        }
    }
    1
}

/// `Larp` (the folder above `mods`).
pub(crate) fn root() -> &'static Path {
    ROOT.get_or_init(|| {
        let mut buf = [0u16; MAX_PATH as usize * 4];
        // SAFETY: our own module handle and a buffer of that many characters.
        let n = unsafe { GetModuleFileNameW(OWN.load(Relaxed) as HMODULE, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let dll = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        // ...\Larp\mods\manual6.dll -> ...\Larp
        dll.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
    })
}

fn start() {
    logging();
    #[cfg(feature = "shop-diag")]
    crashlog::start();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), root = %root().display(), "manual6.dll loaded");
    // SAFETY: the runner's own import table, patched once (before its input starts).
    unsafe { hook_xinput() };
    // SAFETY: as above, for the pads it reads through SDL.
    unsafe { sdl::hook() };
    // SAFETY: a notification callback of the right shape, kept for the life of the process.
    unsafe { watch_modules() };
    let _ = std::thread::Builder::new().name("manual6-start".into()).spawn(|| {
        // In case the game was mapped before this DLL (not the case with larp's mods folder).
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if INSTALLED.load(Relaxed) {
                break;
            }
            // SAFETY: modules of this process, checked before they are read.
            unsafe { scan_modules() };
        }
        if !INSTALLED.load(Relaxed) {
            tracing::warn!("manual6: the game image was not found (another game build?): nothing hooked");
            return;
        }
        menu::start();
        overlay();
    });
}

// ---- Log file -----------------------------------------------------------------------------------------

struct LogFile(Mutex<std::fs::File>);

impl std::io::Write for &LogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

fn logging() {
    let dir = root().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let Ok(file) = std::fs::File::create(dir.join("manual6.log")) else { return };
    let file: &'static LogFile = Box::leak(Box::new(LogFile(Mutex::new(file))));
    let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(move || file).try_init();
}

// ---- The game image -----------------------------------------------------------------------------------

/// The game image's bytes at the gearbox update: this build's, else not the game.
unsafe fn is_game(base: usize, size: usize) -> bool {
    let at = manual_gearbox::UPDATE;
    let want = &manual_gearbox::UPDATE_PROLOGUE;
    if base == 0 || size < at + want.len() {
        return false;
    }
    // SAFETY: inside the mapped image (`size` bytes from `base`).
    let have = unsafe { std::slice::from_raw_parts((base + at) as *const u8, want.len()) };
    have == want
}

unsafe fn found(base: usize, size: usize) {
    // SAFETY: as the callers say: a mapped image of `size` bytes.
    if INSTALLED.load(Relaxed) || !unsafe { is_game(base, size) } {
        return;
    }
    if INSTALLED.swap(true, Relaxed) {
        return;
    }
    tracing::info!(base = format_args!("{base:#x}"), "manual6: game image found, hooking");
    manual_gearbox::hud_thread(hud_file());
    // SAFETY: the game's image, just mapped; its code has not run (larp maps it, then runs it later).
    unsafe { manual_gearbox::install(base) };
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum: u16,
    buffer: *const u16,
}

#[repr(C)]
struct LoadedData {
    flags: u32,
    full_name: *const UnicodeString,
    base_name: *const UnicodeString,
    base: *mut c_void,
    size: u32,
}

const LDR_LOADED: u32 = 1;

unsafe extern "system" fn notified(reason: u32, data: *const LoadedData, _ctx: *mut c_void) {
    if reason != LDR_LOADED || data.is_null() {
        return;
    }
    // SAFETY: the loader's notification data, valid for this call.
    let (base, size) = unsafe { ((*data).base as usize, (*data).size as usize) };
    // SAFETY: the module just mapped, `size` bytes.
    unsafe { found(base, size) };
}

type Register = unsafe extern "system" fn(
    u32,
    unsafe extern "system" fn(u32, *const LoadedData, *mut c_void),
    *mut c_void,
    *mut *mut c_void,
) -> i32;

unsafe fn watch_modules() {
    let ntdll: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: NUL-terminated names; ntdll is always loaded.
    let register = unsafe {
        let module = GetModuleHandleW(ntdll.as_ptr());
        GetProcAddress(module, c"LdrRegisterDllNotification".as_ptr().cast())
    };
    let Some(register) = register else {
        tracing::warn!("manual6: no LdrRegisterDllNotification");
        return;
    };
    // SAFETY: the documented signature.
    let register: Register = unsafe { std::mem::transmute(register) };
    let mut cookie = std::ptr::null_mut();
    // SAFETY: as above; the cookie is never used to unregister.
    let status = unsafe { register(0, notified, std::ptr::null_mut(), &mut cookie) };
    if status != 0 {
        tracing::warn!(status = format_args!("{status:#x}"), "manual6: module notification not registered");
    }
}

unsafe fn scan_modules() {
    use windows_sys::Win32::System::ProcessStatus::{K32EnumProcessModules, K32GetModuleInformation, MODULEINFO};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut modules = vec![std::ptr::null_mut(); 1024];
    let mut needed = 0u32;
    // SAFETY: room for that many handles.
    let ok = unsafe {
        K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), (modules.len() * size_of::<HMODULE>()) as u32, &mut needed)
    };
    if ok == 0 {
        return;
    }
    let count = (needed as usize / size_of::<HMODULE>()).min(modules.len());
    for &module in &modules[..count] {
        let mut info: MODULEINFO = unsafe { std::mem::zeroed() };
        // SAFETY: a module of this process.
        if unsafe { K32GetModuleInformation(GetCurrentProcess(), module, &mut info, size_of::<MODULEINFO>() as u32) } != 0 {
            // SAFETY: a loaded module of `SizeOfImage` bytes.
            unsafe { found(info.lpBaseOfDll as usize, info.SizeOfImage as usize) };
        }
    }
}

// ---- The pad (larp's XInput reads) --------------------------------------------------------------------

type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The slot the driver uses (the last one with anything pressed): the gearbox keeps one pad's state.
static ACTIVE: AtomicI32 = AtomicI32::new(-1);

/// XInput's buttons and the gearbox's (larp's GameInput bits).
const BUTTONS: [(u16, u32); 14] = [
    (0x0010, 0x1),    // START -> MENU
    (0x0020, 0x2),    // BACK -> VIEW
    (0x1000, 0x4),    // A
    (0x2000, 0x8),    // B
    (0x4000, 0x10),   // X
    (0x8000, 0x20),   // Y
    (0x0001, 0x40),   // UP
    (0x0002, 0x80),   // DOWN
    (0x0004, 0x100),  // LEFT
    (0x0008, 0x200),  // RIGHT
    (0x0100, 0x400),  // LB
    (0x0200, 0x800),  // RB
    (0x0040, 0x1000), // LS
    (0x0080, 0x2000), // RS
];

fn to_bits(w: u16) -> u32 {
    BUTTONS.iter().filter(|(x, _)| w & x != 0).fold(0, |a, (_, b)| a | b)
}

fn to_xinput(bits: u32) -> u16 {
    BUTTONS.iter().filter(|(_, b)| bits & b != 0).fold(0, |a, (x, _)| a | x)
}

/// The real XInputGetState (what the import held before anyone's hook).
static REAL: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Inside our reading on this thread: a call back into it is another mod's hook calling the import.
    static IN_GET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// larp's pad readings. Another mod may hook the same import after us (the Meerab phone does): we are put
/// back in front of it ([`keep_xinput`]), and if its hook calls the import again, that call gets the real one.
unsafe extern "system" fn get_state(slot: u32, state: *mut XINPUT_STATE) -> u32 {
    if IN_GET.with(|g| g.replace(true)) {
        // SAFETY: the real XInputGetState, kept when the import was first hooked.
        let real: GetState = unsafe { std::mem::transmute(REAL.load(Relaxed)) };
        return unsafe { real(slot, state) };
    }
    // SAFETY: larp's own arguments.
    let result = unsafe { read_state(slot, state) };
    IN_GET.with(|g| g.set(false));
    result
}

/// Our part of a reading: the one before us (the real XInputGetState, or another mod's hook), then the
/// gearbox's and the menu's filter.
unsafe fn read_state(slot: u32, state: *mut XINPUT_STATE) -> u32 {
    // SAFETY: the original XInputGetState, saved before the import was redirected here.
    let original: GetState = unsafe { std::mem::transmute(ORIGINAL.load(Relaxed)) };
    // SAFETY: larp's own arguments.
    #[allow(unused_mut)]
    let mut result = unsafe { original(slot, state) };
    // A runner that reads its pads through SDL asks XInput only on the side (is a pad there, its battery):
    // the pad is filtered where it is read ([`sdl`]), not a second time here.
    if sdl::active() {
        return result;
    }
    // Test builds: buttons pressed from a file, on the first pad (there or not).
    #[cfg(feature = "shop-diag")]
    if slot == 0 && !state.is_null() {
        let held = manual_gearbox::shop_diag::press();
        let (lt, rt) = manual_gearbox::shop_diag::press_triggers();
        let stick = manual_gearbox::shop_diag::press_stick();
        // (A pad that is not there is also made up while the mod itself presses a button, so that can be tried.)
        if held != 0 || lt != 0 || rt != 0 || stick != 0 || manual_gearbox::susp::pad_tap() != 0 {
            // SAFETY: larp's own state block.
            unsafe {
                if result != 0 {
                    std::ptr::write_bytes(state, 0, 1);
                    result = 0;
                }
                (*state).Gamepad.wButtons |= held;
                (*state).Gamepad.bLeftTrigger = (*state).Gamepad.bLeftTrigger.max(lt);
                (*state).Gamepad.bRightTrigger = (*state).Gamepad.bRightTrigger.max(rt);
                if stick != 0 {
                    (*state).Gamepad.sThumbLX = stick;
                }
                (*state).dwPacketNumber = (*state).dwPacketNumber.wrapping_add(u32::from(held) + u32::from(lt) + u32::from(rt) + u32::from(stick.unsigned_abs()));
            }
        }
    }
    // The mod's own presses in the garage menu, on the first pad (there or not: one is made up meanwhile).
    let tap = if slot == 0 && !state.is_null() && INSTALLED.load(Relaxed) { manual_gearbox::shop::pad_tap() } else { 0 };
    if tap != 0 {
        // SAFETY: larp's own state block.
        unsafe {
            if result != 0 {
                std::ptr::write_bytes(state, 0, 1);
                result = 0;
            }
            (*state).Gamepad.wButtons |= tap;
            (*state).dwPacketNumber = (*state).dwPacketNumber.wrapping_add(u32::from(tap));
        }
    }
    if result != 0 || state.is_null() || !INSTALLED.load(Relaxed) {
        return result;
    }
    // SAFETY: XInput just filled it.
    let pad = unsafe { &mut (*state).Gamepad };
    let bits = to_bits(pad.wButtons);
    let (lt, rt) = (f32::from(pad.bLeftTrigger) / 255.0, f32::from(pad.bRightTrigger) / 255.0);
    let lx = f32::from(pad.sThumbLX) / 32767.0;
    let Some((out, lt_out, rt_out)) = filter(slot as i32, bits, lt, rt, lx) else { return result };
    if rt_out < rt {
        pad.bRightTrigger = (rt_out * 255.0).round() as u8;
    }
    if lt_out < lt {
        pad.bLeftTrigger = (lt_out * 255.0).round() as u8;
    }
    let taken = to_xinput(bits & !out);
    let given = to_xinput(out & !bits);
    pad.wButtons = (pad.wButtons & !taken) | given;
    if given != 0 {
        // A button the pad does not hold: a reading of its own, for a reader that goes by the number.
        // SAFETY: XInput just filled it.
        unsafe { (*state).dwPacketNumber = (*state).dwPacketNumber.wrapping_add(1) };
    }
    result
}

/// Points larp.exe's imports named `name` (from a DLL whose name starts with `dll`) at `to`; returns the
/// original function (the first entry's), or 0 when none was found.
unsafe fn hook_import(dll: &str, name: &[u8], to: usize, keep: &AtomicUsize) -> usize {
    // SAFETY: the main module, a PE image in memory.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    // SAFETY: as the caller's.
    unsafe { hook_import_in(base, dll, name, to, keep) }
}

/// The same, in the import table of the module loaded at `base`.
pub(crate) unsafe fn hook_import_in(base: usize, dll: &str, name: &[u8], to: usize, keep: &AtomicUsize) -> usize {
    let rd32 = |at: usize| unsafe { (at as *const u32).read_unaligned() };
    let rd64 = |at: usize| unsafe { (at as *const u64).read_unaligned() };
    let nt = base + rd32(base + 0x3c) as usize;
    // PE32+: the data directories start at optional header + 0x70; imports are entry 1.
    let imports_rva = rd32(nt + 0x18 + 0x70 + 8) as usize;
    if imports_rva == 0 {
        return 0;
    }
    let mut desc = base + imports_rva;
    let mut original = 0;
    loop {
        let (names, name_rva, thunks) = (rd32(desc) as usize, rd32(desc + 12) as usize, rd32(desc + 16) as usize);
        if name_rva == 0 {
            break;
        }
        // SAFETY: a NUL-terminated name inside the image.
        let module = unsafe { std::ffi::CStr::from_ptr((base + name_rva) as *const _) }.to_string_lossy().to_ascii_lowercase();
        if module.starts_with(dll) {
            let names = if names != 0 { names } else { thunks };
            for i in 0.. {
                let entry = rd64(base + names + 8 * i);
                if entry == 0 {
                    break;
                }
                if entry >> 63 != 0 {
                    continue; // by ordinal
                }
                // SAFETY: IMAGE_IMPORT_BY_NAME: a hint, then the name.
                let found = unsafe { std::ffi::CStr::from_ptr((base + entry as usize + 2) as *const _) };
                if found.to_bytes() != name {
                    continue;
                }
                let slot = (base + thunks + 8 * i) as *mut usize;
                let mut old = 0;
                // SAFETY: the import address table entry, made writable for the store.
                unsafe {
                    if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
                        continue;
                    }
                    if original == 0 {
                        original = slot.read();
                        // Kept before the import points at ours: a call through it may come at once.
                        keep.store(original, Relaxed);
                    }
                    slot.write(to);
                    VirtualProtect(slot.cast(), 8, old, &mut old);
                }
            }
        }
        desc += 20;
    }
    original
}

unsafe fn hook_xinput() {
    // SAFETY: our function has XInputGetState's signature.
    let original = unsafe { hook_import("xinput", b"XInputGetState", get_state as *const () as usize, &ORIGINAL) };
    if original != 0 {
        REAL.store(original, Relaxed);
        tracing::info!("manual6: pad input hooked (XInputGetState)");
    } else {
        tracing::info!("manual6: XInputGetState not imported by the runner");
    }
    // SAFETY: as above, for the PlayStation pads larp reads itself (HID).
    unsafe { sony::hook() };
    let _ = std::thread::Builder::new().name("manual6-pad-keep".into()).spawn(keep_imports);
    // SAFETY: our function has GetAsyncKeyState's signature.
    let keys = unsafe { hook_import("user32", b"GetAsyncKeyState", key_state as *const () as usize, &KEY_STATE) };
    if keys == 0 {
        tracing::warn!("manual6: GetAsyncKeyState not imported by the runner (the menu's keys reach the game)");
    }
}

/// Every second: if another mod (Menyoo's controller support, the Meerab phone) has pointed one of larp's pad
/// imports at its own hook without going through ours, ours goes back in front of it (its hook becomes the
/// one we call), so the gearbox and the menu still see the pad.
fn keep_imports() {
    let mut taken = [0u32; 5];
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let mut list: Vec<(&str, &[u8], usize, &AtomicUsize)> = vec![("xinput", b"XInputGetState", get_state as *const () as usize, &ORIGINAL)];
        list.extend(sony::imports());
        for (i, (dll, name, ours, keep)) in list.into_iter().enumerate() {
            if ORIGINAL.load(Relaxed) == 0 && i == 0 {
                continue;
            }
            // SAFETY: the main module's import table, read where `hook_import_in` reads it.
            let now = unsafe { import_value(dll, name) };
            if now == 0 || now == ours {
                continue;
            }
            // SAFETY: as when first hooked; what we call becomes the other mod's hook.
            unsafe { hook_import(dll, name, ours, keep) };
            let n = &mut taken[i.min(4)];
            *n += 1;
            if *n <= 3 || n.is_power_of_two() {
                tracing::info!(
                    import = %String::from_utf8_lossy(name),
                    theirs = format_args!("{now:#x}"),
                    times = *n,
                    "manual6: another mod hooked the pad input past ours; ours is in front again"
                );
            }
        }
    }
}

/// What larp.exe's first import named `name` (from a DLL whose name starts with `dll`) points at now.
unsafe fn import_value(dll: &str, name: &[u8]) -> usize {
    // SAFETY: the main module, a PE image in memory.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let rd32 = |at: usize| unsafe { (at as *const u32).read_unaligned() };
    let rd64 = |at: usize| unsafe { (at as *const u64).read_unaligned() };
    let nt = base + rd32(base + 0x3c) as usize;
    let imports_rva = rd32(nt + 0x18 + 0x70 + 8) as usize;
    if imports_rva == 0 {
        return 0;
    }
    let mut desc = base + imports_rva;
    loop {
        let (names, name_rva, thunks) = (rd32(desc) as usize, rd32(desc + 12) as usize, rd32(desc + 16) as usize);
        if name_rva == 0 {
            return 0;
        }
        // SAFETY: a NUL-terminated name inside the image.
        let module = unsafe { std::ffi::CStr::from_ptr((base + name_rva) as *const _) }.to_string_lossy().to_ascii_lowercase();
        if module.starts_with(dll) {
            let names = if names != 0 { names } else { thunks };
            for i in 0.. {
                let entry = rd64(base + names + 8 * i);
                if entry == 0 {
                    break;
                }
                if entry >> 63 != 0 {
                    continue;
                }
                // SAFETY: IMAGE_IMPORT_BY_NAME: a hint, then the name.
                let found = unsafe { std::ffi::CStr::from_ptr((base + entry as usize + 2) as *const _) };
                if found.to_bytes() == name {
                    return rd64(base + thunks + 8 * i) as usize;
                }
            }
        }
        desc += 20;
    }
}

static KEY_STATE: AtomicUsize = AtomicUsize::new(0);

/// larp's keyboard reads: the menu's keys read as up while it has them.
unsafe extern "system" fn key_state(vk: i32) -> i16 {
    if menu::hides_key(vk) {
        return 0;
    }
    // SAFETY: the original GetAsyncKeyState, stored before the import pointed here.
    let original: unsafe extern "system" fn(i32) -> i16 = unsafe { std::mem::transmute(KEY_STATE.load(Relaxed)) };
    unsafe { original(vk) }
}

/// The gearbox's filter for one pad's reading (`source`: an XInput slot, or 100 + a PlayStation pad):
/// only the pad used last counts. Returns the buttons the game gets and its LT and RT (launch control's and
/// traction control's).
fn filter(source: i32, bits: u32, lt: f32, rt: f32, lx: f32) -> Option<(u32, f32, f32)> {
    note_source(source, bits);
    let busy = bits != 0 || lt > 0.03 || rt > 0.03;
    let active = ACTIVE.load(Relaxed);
    if busy && active != source {
        ACTIVE.store(source, Relaxed);
        SWITCHES.fetch_add(1, Relaxed);
    } else if active >= 0 && active != source {
        return None;
    }
    manual_gearbox::set_stick(lx);
    let now = Instant::now();
    // The menu's buttons while it is open: neither the gearbox nor the game gets them.
    let hidden = menu::pad(bits, now);
    // Traction control eases RT back while the driven wheels spin (never more than the driver's); the
    // gearbox sees what the game gets.
    // Launch control first: while it holds the revs the game gets no LT and an RT that keeps them.
    let (lt, rt) = manual_gearbox::launch_triggers(lt, rt);
    // LT held with it is a burnout: traction control steps aside then.
    manual_gearbox::tc::BRAKE_HELD.store(lt > manual_gearbox::tc::BRAKE_AT, Relaxed);
    let rt = rt * manual_gearbox::throttle_share();
    // The ride height's buttons while its entry is shown in the garage: the gearbox leaves them alone.
    let height = manual_gearbox::susp::pad(bits & !hidden) & !hidden;
    Some(((manual_gearbox::filter_pad(bits & !hidden & !height, lt, rt, now) & !hidden) | (bits & height) | manual_gearbox::susp::pad_tap(), lt, rt))
}

/// The pads' readings that came (XInput slots 0..3, PlayStation pads 100 +), each logged once; and how often
/// the pad in use changed, logged every 10 s while it changes often (two readings of one pad).
static SOURCES: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static SWITCHES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static SWITCHES_SINCE: Mutex<Option<Instant>> = Mutex::new(None);
/// R1 (larp's bit 0x800) with Left (0x100): the menu's buttons, logged when they come.
const MENU_BITS: u32 = 0x800 | 0x100;
static MENU_SEEN: AtomicU32Bits = AtomicU32Bits::new(0);
type AtomicU32Bits = std::sync::atomic::AtomicU32;

fn note_source(source: i32, bits: u32) {
    let name = || match source {
        s if s >= sdl::SOURCE => format!("SDL pad {}", s - sdl::SOURCE),
        s if s >= 100 => format!("PlayStation pad {}", s - 100),
        s => format!("XInput slot {s}"),
    };
    if bits != 0
        && let Ok(mut seen) = SOURCES.lock()
        && !seen.contains(&source)
    {
        seen.push(source);
        tracing::info!(pad = %name(), "manual6: pad readings with buttons come from");
    }
    // R1 + Left, per pad: each time they are pressed together.
    let held = u32::from(bits & MENU_BITS == MENU_BITS) << (source.rem_euclid(32) as u32);
    let was = MENU_SEEN.load(Relaxed);
    let bit = 1u32 << (source.rem_euclid(32) as u32);
    if held != 0 && was & bit == 0 {
        tracing::info!(pad = %name(), open = menu::is_open(), "manual6: R1 + Left seen");
    }
    MENU_SEEN.store((was & !bit) | held, Relaxed);
    let now = Instant::now();
    if let Ok(mut since) = SWITCHES_SINCE.lock() {
        let start = *since.get_or_insert(now);
        if now.duration_since(start).as_secs() >= 10 {
            let n = SWITCHES.swap(0, Relaxed);
            if n > 6 {
                tracing::warn!(switches = n, "manual6: the pad in use changed often in 10 s (one pad read twice?)");
            }
            *since = Some(now);
        }
    }
}

/// larp reads DualSense / DualShock 4 pads itself, from their HID reports (`CreateFileW` on the pad,
/// overlapped `ReadFile`, then `GetOverlappedResultEx`). The report is changed in place once the read is
/// done, before larp parses it: the gearbox's buttons taken out (or given back), as with XInput.
mod sony {
    use super::*;
    use windows_sys::Win32::Foundation::HANDLE;

    type CreateFileW = unsafe extern "system" fn(*const u16, u32, u32, *const c_void, u32, u32, HANDLE) -> HANDLE;
    type ReadFile = unsafe extern "system" fn(HANDLE, *mut u8, u32, *mut u32, *mut c_void) -> i32;
    type GetResultEx = unsafe extern "system" fn(HANDLE, *const c_void, *mut u32, u32, i32) -> i32;
    type GetResult = unsafe extern "system" fn(HANDLE, *const c_void, *mut u32, i32) -> i32;
    type HidAttributes = unsafe extern "system" fn(HANDLE, *mut [u16; 6]) -> u8;

    static CREATE: AtomicUsize = AtomicUsize::new(0);
    static READ: AtomicUsize = AtomicUsize::new(0);
    static RESULT: AtomicUsize = AtomicUsize::new(0);
    static RESULT_PLAIN: AtomicUsize = AtomicUsize::new(0);
    /// kernel32's own functions: called when another mod's hook, called by ours, calls the import again.
    static REAL: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    thread_local! {
        /// Which of ours (bit per function) this thread is inside.
        static INSIDE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }

    /// Runs `f` unless this thread is already inside our function `which`: then `None` (call the real one).
    fn once<T>(which: u8, f: impl FnOnce() -> T) -> Option<T> {
        let bit = 1 << which;
        if INSIDE.with(|c| c.get()) & bit != 0 {
            return None;
        }
        INSIDE.with(|c| c.set(c.get() | bit));
        let out = f();
        INSIDE.with(|c| c.set(c.get() & !bit));
        Some(out)
    }

    fn real(which: usize) -> usize {
        REAL[which].load(Relaxed)
    }

    /// Our hooks of larp's HID imports, to be kept in front (see `keep_imports`).
    pub(super) fn imports() -> [(&'static str, &'static [u8], usize, &'static AtomicUsize); 4] {
        [
            ("kernel32", b"CreateFileW", create as *const () as usize, &CREATE),
            ("kernel32", b"ReadFile", read as *const () as usize, &READ),
            ("kernel32", b"GetOverlappedResultEx", result as *const () as usize, &RESULT),
            ("kernel32", b"GetOverlappedResult", result_plain as *const () as usize, &RESULT_PLAIN),
        ]
    }

    /// Handles already asked about (not a PlayStation pad), so each is asked once.
    static CHECKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    /// A handle larp reads that we did not see opened (another mod's hook opened it past ours): a Sony pad?
    fn learn(handle: HANDLE) -> Option<usize> {
        let h = handle as usize;
        let mut checked = CHECKED.lock().ok()?;
        if checked.contains(&h) {
            return None;
        }
        if checked.len() >= 512 {
            checked.clear();
        }
        checked.push(h);
        // SAFETY: hid.dll's export, larp's handle.
        let attributes = unsafe {
            let hid = GetModuleHandleW([104u16, 105, 100, 46, 100, 108, 108, 0].as_ptr());
            if hid.is_null() {
                return None;
            }
            let f = GetProcAddress(hid, b"HidD_GetAttributes\0".as_ptr())?;
            let f: HidAttributes = std::mem::transmute(f);
            // HIDD_ATTRIBUTES: size (u32), vendor, product, version.
            let mut a = [0u16; 6];
            a[0] = 12;
            (f(handle, &mut a) != 0).then_some(a)?
        };
        let (vendor, product) = (attributes[2], attributes[3]);
        if vendor != 0x054C {
            return None;
        }
        let dualsense = matches!(product, 0x0CE6 | 0x0DF2);
        let i = (0..PADS).find(|&i| HANDLES[i].compare_exchange(0, h, Relaxed, Relaxed).is_ok())?;
        KINDS[i].store(usize::from(dualsense), Relaxed);
        tracing::info!(dualsense, product = format_args!("{product:#06x}"), "manual6: PlayStation pad found by its reads");
        Some(i)
    }

    const PADS: usize = 8;
    /// The Sony pads' handles, and per pad: bit 0 DualSense (else DualShock 4), bit 1 Bluetooth.
    static HANDLES: [AtomicUsize; PADS] = [const { AtomicUsize::new(0) }; PADS];
    static KINDS: [AtomicUsize; PADS] = [const { AtomicUsize::new(0) }; PADS];
    /// The read under way per pad: its OVERLAPPED and its buffer.
    static OVERLAPPED: [AtomicUsize; PADS] = [const { AtomicUsize::new(0) }; PADS];
    static BUFFER: [AtomicUsize; PADS] = [const { AtomicUsize::new(0) }; PADS];
    static SEEN: AtomicBool = AtomicBool::new(false);

    fn pad_of(handle: HANDLE) -> Option<usize> {
        let h = handle as usize;
        (h != 0).then(|| (0..PADS).find(|&i| HANDLES[i].load(Relaxed) == h)).flatten()
    }

    unsafe extern "system" fn create(
        name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: HANDLE,
    ) -> HANDLE {
        let Some(handle) = once(0, || {
            // SAFETY: the original, with larp's arguments.
            let original: CreateFileW = unsafe { std::mem::transmute(CREATE.load(Relaxed)) };
            unsafe { original(name, access, share, security, disposition, flags, template) }
        }) else {
            // SAFETY: kernel32's own, with the same arguments.
            let real: CreateFileW = unsafe { std::mem::transmute(real(0)) };
            return unsafe { real(name, access, share, security, disposition, flags, template) };
        };
        if name.is_null() || handle as isize == -1 || handle.is_null() {
            return handle;
        }
        // SAFETY: a NUL-terminated wide string.
        let len = (0..32768).find(|&i| unsafe { *name.add(i) } == 0).unwrap_or(0);
        let path = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, len) }).to_ascii_lowercase();
        if !path.contains("hid#") || !path.contains("054c") {
            return handle;
        }
        let dualsense = path.contains("0ce6") || path.contains("0df2");
        let bluetooth = path.contains("{00001124-") || path.contains("&0002054c");
        if let Some(i) = (0..PADS).find(|&i| HANDLES[i].compare_exchange(0, handle as usize, Relaxed, Relaxed).is_ok()) {
            KINDS[i].store(usize::from(dualsense) | usize::from(bluetooth) << 1, Relaxed);
            tracing::info!(dualsense, bluetooth, "manual6: PlayStation pad opened by larp");
        }
        handle
    }

    unsafe extern "system" fn read(handle: HANDLE, buffer: *mut u8, len: u32, got: *mut u32, overlapped: *mut c_void) -> i32 {
        let r = once(1, || {
            let pad = pad_of(handle).or_else(|| if overlapped.is_null() { None } else { learn(handle) });
            if let Some(i) = pad {
                OVERLAPPED[i].store(overlapped as usize, Relaxed);
                BUFFER[i].store(buffer as usize, Relaxed);
            }
            // SAFETY: the original, with larp's arguments.
            let original: ReadFile = unsafe { std::mem::transmute(READ.load(Relaxed)) };
            unsafe { original(handle, buffer, len, got, overlapped) }
        });
        r.unwrap_or_else(|| {
            // SAFETY: kernel32's own, with the same arguments.
            let real: ReadFile = unsafe { std::mem::transmute(real(1)) };
            unsafe { real(handle, buffer, len, got, overlapped) }
        })
    }

    unsafe extern "system" fn result(handle: HANDLE, overlapped: *const c_void, got: *mut u32, ms: u32, alertable: i32) -> i32 {
        let Some(done) = once(2, || {
            // SAFETY: the original, with larp's arguments.
            let original: GetResultEx = unsafe { std::mem::transmute(RESULT.load(Relaxed)) };
            unsafe { original(handle, overlapped, got, ms, alertable) }
        }) else {
            // SAFETY: kernel32's own, with the same arguments.
            let real: GetResultEx = unsafe { std::mem::transmute(real(2)) };
            return unsafe { real(handle, overlapped, got, ms, alertable) };
        };
        finished(handle, overlapped, got, done)
    }

    unsafe extern "system" fn result_plain(handle: HANDLE, overlapped: *const c_void, got: *mut u32, wait: i32) -> i32 {
        let Some(done) = once(3, || {
            // SAFETY: the original, with larp's arguments.
            let original: GetResult = unsafe { std::mem::transmute(RESULT_PLAIN.load(Relaxed)) };
            unsafe { original(handle, overlapped, got, wait) }
        }) else {
            // SAFETY: kernel32's own, with the same arguments.
            let real: GetResult = unsafe { std::mem::transmute(real(3)) };
            return unsafe { real(handle, overlapped, got, wait) };
        };
        finished(handle, overlapped, got, done)
    }

    /// A read of larp's finished: if it was a Sony pad's report, it goes through the gearbox and the menu.
    fn finished(handle: HANDLE, overlapped: *const c_void, got: *mut u32, done: i32) -> i32 {
        if done == 0 || got.is_null() || !INSTALLED.load(Relaxed) {
            return done;
        }
        if let Some(i) = pad_of(handle)
            && OVERLAPPED[i].load(Relaxed) == overlapped as usize
        {
            let buffer = BUFFER[i].load(Relaxed);
            // SAFETY: the read just finished filling `got` bytes of larp's buffer.
            let n = unsafe { *got } as usize;
            if buffer != 0 && n > 0 {
                let report = unsafe { std::slice::from_raw_parts_mut(buffer as *mut u8, n) };
                edit(i, report);
            }
        }
        done
    }

    /// Face buttons in the first button byte, shoulders and the rest in the second (larp's table).
    const BUTTONS: [(usize, u8, u32); 10] = [
        (0, 0x10, 0x10),  // square -> X
        (0, 0x20, 0x4),   // cross -> A
        (0, 0x40, 0x8),   // circle -> B
        (0, 0x80, 0x20),  // triangle -> Y
        (1, 0x01, 0x400), // L1 -> LB
        (1, 0x02, 0x800), // R1 -> RB
        (1, 0x10, 0x2),   // create -> VIEW
        (1, 0x20, 0x1),   // options -> MENU
        (1, 0x40, 0x1000),
        (1, 0x80, 0x2000),
    ];

    /// The last report's filtering: when, the buttons held, the buttons the game got, and the most LT and RT
    /// it may get (1 when they were left as held).
    static LAST: Mutex<Option<(Instant, u32, u32, f32, f32)>> = Mutex::new(None);

    /// The filtering of a PlayStation pad's report in the last quarter second (the buttons held, those the
    /// game got, the most LT and RT): the pad's copy in SDL gets the same ([`sdl`]).
    pub(super) fn last(now: Instant) -> Option<(u32, u32, f32, f32)> {
        let (at, seen, out, lt, rt) = (*LAST.lock().ok()?)?;
        (now.saturating_duration_since(at).as_millis() < 250).then_some((seen, out, lt, rt))
    }

    fn edit(pad: usize, report: &mut [u8]) {
        let kind = KINDS[pad].load(Relaxed);
        let dualsense = kind & 1 != 0;
        // A DualSense's report 1 is 64 bytes by USB, 10 by Bluetooth (a DualShock 4's report 1 reads the same both ways).
        let bluetooth = if dualsense && report.first() == Some(&0x01) { report.len() < 64 } else { kind & 2 != 0 };
        let Some(&id) = report.first() else { return };
        // (triggers, buttons) as larp's `report_offsets`.
        // The left stick's X byte comes first of the sticks (128 the middle).
        let (triggers, buttons, stick) = match (dualsense, id, bluetooth) {
            (true, 0x01, false) => (5, 8, 1),
            (true, 0x31, true) => (6, 9, 2),
            (true, 0x01, true) => (8, 5, 1),
            (false, 0x01, _) => (8, 5, 1),
            (false, 0x11, _) => (10, 7, 3),
            _ => return,
        };
        if report.len() < buttons + 3 || report.len() < triggers + 2 {
            return;
        }
        if !SEEN.swap(true, Relaxed) {
            tracing::info!(dualsense, bluetooth, report = id, "manual6: PlayStation pad reports seen");
        }
        // Test builds: buttons and triggers pressed from a file, on this pad too.
        #[cfg(feature = "shop-diag")]
        {
            let held = manual_gearbox::shop_diag::press();
            let (lt, rt) = manual_gearbox::shop_diag::press_triggers();
            for (x, byte, mask) in [(0x1000u16, 0, 0x20u8), (0x2000, 0, 0x40), (0x4000, 0, 0x10), (0x8000, 0, 0x80), (0x0010, 1, 0x20), (0x0100, 1, 0x01), (0x0200, 1, 0x02)] {
                if held & x != 0 {
                    report[buttons + byte] |= mask;
                }
            }
            // The D-pad of the press file: up, down, left, right as the hat.
            if let Some(hat) = [(0x1u16, 0u8), (0x2, 4), (0x4, 6), (0x8, 2)].iter().find(|(x, _)| held & x != 0).map(|&(_, h)| h) {
                report[buttons] = (report[buttons] & 0xF0) | hat;
            }
            report[triggers] = report[triggers].max(lt);
            report[triggers + 1] = report[triggers + 1].max(rt);
        }
        // The mod's own presses in the garage menu (L1, R1), on this pad too.
        let tap = manual_gearbox::shop::pad_tap();
        for (x, mask) in [(0x0100u16, 0x01u8), (0x0200, 0x02)] {
            if tap & x != 0 {
                report[buttons + 1] |= mask;
            }
        }
        let mut bits = BUTTONS
            .iter()
            .filter(|&&(byte, mask, _)| report[buttons + byte] & mask != 0)
            .fold(0, |all, &(_, _, bit)| all | bit);
        // The D-pad: a hat in the first button byte's low half (0 up, then clockwise; 8 none).
        const DPAD: u32 = 0x40 | 0x80 | 0x100 | 0x200;
        const HAT: [u32; 8] = [0x40, 0x40 | 0x200, 0x200, 0x80 | 0x200, 0x80, 0x80 | 0x100, 0x100, 0x40 | 0x100];
        bits |= HAT.get(usize::from(report[buttons] & 0x0F)).copied().unwrap_or(0);
        let (lt, rt) = (f32::from(report[triggers]) / 255.0, f32::from(report[triggers + 1]) / 255.0);
        let lx = (f32::from(report[stick]) - 128.0) / 127.0;
        let Some((out, lt_out, rt_out)) = filter(100 + pad as i32, bits, lt, rt, lx) else { return };
        if let Ok(mut last) = LAST.lock() {
            *last = Some((Instant::now(), bits, out, if lt_out < lt { lt_out } else { 1.0 }, if rt_out < rt { rt_out } else { 1.0 }));
        }
        if rt_out < rt {
            report[triggers + 1] = (rt_out * 255.0).round() as u8;
        }
        if lt_out < lt {
            report[triggers] = (lt_out * 255.0).round() as u8;
        }
        let (taken, given) = (bits & !out, out & !bits);
        if taken & DPAD != 0 {
            report[buttons] = (report[buttons] & 0xF0) | 8;
        }
        // A direction given (the ride height's look at the next entry): as the hat.
        if let Some(&(_, hat)) = [(0x40u32, 0u8), (0x200, 2), (0x80, 4), (0x100, 6)].iter().find(|(bit, _)| given & bit != 0) {
            report[buttons] = (report[buttons] & 0xF0) | hat;
        }
        for &(byte, mask, bit) in &BUTTONS {
            if taken & bit != 0 {
                report[buttons + byte] &= !mask;
            }
            if given & bit != 0 {
                report[buttons + byte] |= mask;
            }
        }
    }

    pub(super) unsafe fn hook() {
        // SAFETY: each of ours has the signature of the function it replaces; the originals are stored
        // before the import points at ours (no call can come in between on another thread that matters:
        // a read started before has no entry here and is left alone).
        unsafe {
            let kernel32 = GetModuleHandleW([107u16, 101, 114, 110, 101, 108, 51, 50, 46, 100, 108, 108, 0].as_ptr());
            for (i, name) in [&b"CreateFileW\0"[..], b"ReadFile\0", b"GetOverlappedResultEx\0", b"GetOverlappedResult\0"].into_iter().enumerate() {
                if let Some(f) = GetProcAddress(kernel32, name.as_ptr()) {
                    REAL[i].store(f as usize, Relaxed);
                }
            }
            let c = hook_import("kernel32", b"CreateFileW", create as *const () as usize, &CREATE);
            let r = hook_import("kernel32", b"ReadFile", read as *const () as usize, &READ);
            let g = hook_import("kernel32", b"GetOverlappedResultEx", result as *const () as usize, &RESULT);
            hook_import("kernel32", b"GetOverlappedResult", result_plain as *const () as usize, &RESULT_PLAIN);
            if c == 0 || r == 0 || g == 0 {
                tracing::warn!(create = c != 0, read = r != 0, result = g != 0, "manual6: PlayStation pad hooks incomplete");
            } else {
                tracing::info!("manual6: PlayStation pad input hooked (HID reads)");
            }
        }
    }
}

// ---- Gear display -------------------------------------------------------------------------------------

fn hud_file() -> PathBuf {
    root().join("logs").join("manual6-hud.txt")
}

/// Starts the gear display window (`MANUAL6_OVERLAY=0`: not).
fn overlay() {
    if std::env::var("MANUAL6_OVERLAY").is_ok_and(|v| v == "0" || v == "off") {
        return;
    }
    let script = root().join("mods").join("manual6").join("Gear-Overlay.ps1");
    if !script.is_file() {
        tracing::warn!(script = %script.display(), "manual6: gear display script missing");
        return;
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&script)
        .arg("-File")
        .arg(hud_file())
        .arg("-GamePid")
        .arg(std::process::id().to_string());
    // With its own version the display asks GitHub once for the latest release, and says so on the screen
    // when that one is newer (Update.cs).
    if !std::env::var("MANUAL6_UPDATE_CHECK").is_ok_and(|v| v == "0" || v == "off") {
        command.arg("-Version").arg(env!("CARGO_PKG_VERSION"));
    }
    let started = command.creation_flags(CREATE_NO_WINDOW).spawn();
    match started {
        Ok(child) => tracing::info!(pid = child.id(), "manual6: gear display started"),
        Err(e) => tracing::warn!(error = %e, "manual6: gear display not started"),
    }
}
