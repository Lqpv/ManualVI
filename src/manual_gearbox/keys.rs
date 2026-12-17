//! The keyboard's gas and brake. The player's car is told from the others by its throttle following the
//! pad's right trigger; a driver on the keyboard has no trigger, so the gauge and the performance figures
//! never found their car. The runner (larp, VODKA) turns keys into the pad the game sees by its
//! `bindings.ini`: the keys of `RT` and `LT`, and with `KeyboardDriving` on (anything but 0) those of
//! `MoveUp` (the gas in a vehicle) and `MoveDown` (the brake). The same keys are read here: one held is a
//! trigger pressed. The file is looked for where the runner keeps it and read again when it changes; with no
//! file, the runner's defaults.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::time::SystemTime;

/// The keys read at most this often (ms), and the file looked at this often (ms).
const POLL_MS: u64 = 4;
const FILE_MS: u64 = 3_000;

struct Keys {
    gas: Vec<i32>,
    brake: Vec<i32>,
    file: Option<PathBuf>,
    stamp: Option<SystemTime>,
    looked: u64,
    loaded: bool,
}

static KEYS: Mutex<Option<Keys>> = Mutex::new(None);
/// Bit 0 the gas, bit 1 the brake, as last read; when they were read, and when they last changed (ms).
static HELD: AtomicU8 = AtomicU8::new(0);
static POLLED: AtomicU64 = AtomicU64::new(0);
static CHANGED: AtomicU64 = AtomicU64::new(0);

/// A key's virtual-key code by the name the bindings file gives it.
fn vk(name: &str) -> Option<i32> {
    let n = name.trim().to_ascii_lowercase();
    let one = n.as_bytes();
    if one.len() == 1 && (one[0].is_ascii_lowercase() || one[0].is_ascii_digit()) {
        return Some(i32::from(one[0].to_ascii_uppercase()));
    }
    if let Some(hex) = n.strip_prefix("0x") {
        return i32::from_str_radix(hex, 16).ok().filter(|v| (1..256).contains(v));
    }
    if let Some(f) = n.strip_prefix('f').and_then(|d| d.parse::<i32>().ok()).filter(|f| (1..=24).contains(f)) {
        return Some(0x6f + f);
    }
    if let Some(d) = n.strip_prefix("num").and_then(|d| d.parse::<i32>().ok()).filter(|d| (0..=9).contains(d)) {
        return Some(0x60 + d);
    }
    Some(match n.as_str() {
        "mouse1" | "lmb" => 0x01,
        "mouse2" | "rmb" => 0x02,
        "mouse3" | "mmb" => 0x04,
        "mouse4" => 0x05,
        "mouse5" => 0x06,
        "backspace" => 0x08,
        "tab" => 0x09,
        "enter" | "return" => 0x0d,
        "shift" => 0x10,
        "ctrl" | "control" => 0x11,
        "alt" => 0x12,
        "capslock" => 0x14,
        "esc" | "escape" => 0x1b,
        "space" => 0x20,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "insert" => 0x2d,
        "delete" => 0x2e,
        _ => return None,
    })
}

/// The gas keys and the brake keys of a bindings file's text.
fn parse(text: &str) -> (Vec<i32>, Vec<i32>) {
    let (mut rt, mut lt, mut up, mut down) = (None, None, None, None);
    let mut driving = true;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let Some((key, value)) = line.split_once('=') else { continue };
        let list = || value.split(',').filter_map(vk).collect::<Vec<i32>>();
        match key.trim().to_ascii_lowercase().as_str() {
            "rt" => rt = Some(list()),
            "lt" => lt = Some(list()),
            "moveup" => up = Some(list()),
            "movedown" => down = Some(list()),
            "keyboarddriving" => driving = value.trim() != "0",
            _ => {}
        }
    }
    // What the runner takes when a line is missing.
    let mut gas = rt.unwrap_or_else(|| vec![0x01]);
    let mut brake = lt.unwrap_or_else(|| vec![0x02]);
    if driving {
        gas.extend(up.unwrap_or_else(|| vec![i32::from(b'W')]));
        brake.extend(down.unwrap_or_else(|| vec![i32::from(b'S')]));
    }
    (gas, brake)
}

/// The runner's bindings file: where its settings say (a variable whose name ends in `_MNK_BINDINGS` or
/// `_CONTROLS_INI`, whatever the runner's prefix), else beside the runner, in its folder or one above, or in
/// the folder of the user's local application data named as the runner's program.
fn file() -> Option<PathBuf> {
    let named = std::env::vars_os()
        .filter(|(name, value)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            !value.is_empty() && (name.ends_with("_MNK_BINDINGS") || name.ends_with("_CONTROLS_INI"))
        })
        .map(|(_, value)| PathBuf::from(value));
    let root = crate::root();
    let exe = std::env::current_exe().ok();
    let beside = exe.as_ref().and_then(|e| e.parent().map(|p| p.join("bindings.ini")));
    let local = exe.as_ref().and_then(|e| e.file_stem()).and_then(|stem| std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(stem).join("bindings.ini")));
    let near = [Some(root.join("bindings.ini")), root.parent().map(|p| p.join("bindings.ini")), beside, local].into_iter().flatten();
    named.chain(near).find(|p| p.is_file())
}

fn read(keys: &mut Keys, now: u64) {
    keys.looked = now;
    if keys.file.as_ref().is_none_or(|f| !f.is_file()) {
        keys.file = file();
    }
    let stamp = keys.file.as_ref().and_then(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
    if stamp == keys.stamp && keys.loaded {
        return;
    }
    keys.stamp = stamp;
    keys.loaded = true;
    let text = keys.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    (keys.gas, keys.brake) = parse(&text);
    tracing::info!(file = ?keys.file.as_ref().map(|f| f.file_name()), gas = ?keys.gas, brake = ?keys.brake, "manual6: keyboard gas and brake keys");
}

/// The first keyboard keys of the pad's `LB` and `RB` (the garage menu's tab before and tab after).
fn tabs(text: &str) -> (Option<u16>, Option<u16>) {
    let (mut lb, mut rb) = (Some(0x09), Some(u16::from(b'Q')));
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let Some((key, value)) = line.split_once('=') else { continue };
        // (Not a mouse button: those are below 8.)
        let first = || value.split(',').filter_map(vk).find(|k| *k >= 8).map(|k| k as u16);
        match key.trim().to_ascii_lowercase().as_str() {
            "lb" => lb = first(),
            "rb" => rb = first(),
            _ => {}
        }
    }
    (lb, rb)
}

/// The key of the tab before (`after`: of the tab after) pressed and let go, as the keyboard's; only while
/// the game's window is the one in front. Whether it was sent.
pub(crate) fn tap_tab(after: bool) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let (lb, rb) = tabs(&file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default());
    let Some(key) = (if after { rb } else { lb }) else { return false };
    let send = |up: u32| {
        // SAFETY: plain calls; one keyboard event.
        unsafe {
            let ki = KEYBDINPUT { wVk: key, wScan: MapVirtualKeyW(u32::from(key), 0) as u16, dwFlags: up, time: 0, dwExtraInfo: 0 };
            SendInput(1, &INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }, std::mem::size_of::<INPUT>() as i32) == 1
        }
    };
    let mut pid = 0u32;
    // SAFETY: plain calls.
    let front = unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == std::process::id()
    };
    if !front || !send(0) {
        return false;
    }
    std::thread::sleep(std::time::Duration::from_millis(60));
    send(KEYEVENTF_KEYUP)
}

/// Whether a gas key and a brake key are held now, and when either last changed (`now`, and that, in ms).
pub(crate) fn held(now: u64) -> (bool, bool, u64) {
    let cached = || {
        let bits = HELD.load(Relaxed);
        (bits & 1 != 0, bits & 2 != 0, CHANGED.load(Relaxed))
    };
    if now.saturating_sub(POLLED.load(Relaxed)) < POLL_MS {
        return cached();
    }
    // Many cars are updated at once: one of them reads, the others take what was read last.
    let Ok(mut guard) = KEYS.try_lock() else { return cached() };
    POLLED.store(now, Relaxed);
    let keys = guard.get_or_insert_with(|| Keys { gas: Vec::new(), brake: Vec::new(), file: None, stamp: None, looked: 0, loaded: false });
    if !keys.loaded || now.saturating_sub(keys.looked) >= FILE_MS {
        read(keys, now);
    }
    // Keys pressed in another window are not the game's.
    // SAFETY: plain reads of the window in front and of the keys' state.
    let front = unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == std::process::id()
    };
    let down = |k: &i32| front && unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(*k) } as u16 & 0x8000 != 0;
    let bits = u8::from(keys.gas.iter().any(down)) | u8::from(keys.brake.iter().any(down)) << 1;
    if HELD.swap(bits, Relaxed) != bits {
        CHANGED.store(now, Relaxed);
    }
    cached()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_as_the_bindings_file_names_them() {
        assert_eq!(vk("W"), Some(0x57));
        assert_eq!(vk(" s "), Some(0x53));
        assert_eq!(vk("Mouse1"), Some(1));
        assert_eq!(vk("Mouse5"), Some(6));
        assert_eq!(vk("Up"), Some(0x26));
        assert_eq!(vk("F10"), Some(0x79));
        assert_eq!(vk("Num4"), Some(0x64));
        assert_eq!(vk("0x41"), Some(0x41));
        assert_eq!(vk("none"), None);
        assert_eq!(vk(""), None);
    }

    #[test]
    fn the_tab_keys_are_the_first_keyboard_keys_of_lb_and_rb() {
        assert_eq!(tabs("LB = Tab\nRB = Q, Mouse5\n"), (Some(0x09), Some(0x51)));
        assert_eq!(tabs("LB = Mouse4, Z\nRB = none\n"), (Some(0x5a), None));
        assert_eq!(tabs(""), (Some(0x09), Some(0x51)));
    }

    #[test]
    fn the_gas_is_rt_and_forward_and_the_brake_lt_and_back() {
        let text = "# comment\nKeyboardDriving = 1\nMoveUp = W, Up\nMoveDown = S\nRT = Mouse1\nLT = Mouse2\nA = Shift, Enter\n";
        assert_eq!(parse(text), (vec![1, 0x57, 0x26], vec![2, 0x53]));
        // Keyboard driving off: forward and back walk only.
        assert_eq!(parse("KeyboardDriving = 0\nMoveUp = W\nRT = O\n"), (vec![0x4f], vec![2]));
        // A key cleared.
        assert_eq!(parse("RT = none\nLT = none\nMoveUp = I\nMoveDown = K\n"), (vec![0x49], vec![0x4b]));
        // No file: the runner's defaults.
        assert_eq!(parse(""), (vec![1, 0x57], vec![2, 0x53]));
    }
}
