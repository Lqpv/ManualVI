//! Test only (feature `shop-diag`), never in a release: the drivetrain of the player's car, step by step, in
//! `logs\manual6-torque.txt`, to see where the engine's torque goes while the car slides (wheels spinning,
//! the car going the other way). One line per drivetrain step while RT or LT is held.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

use super::{peek, Box_};

/// What the gearbox update saw this step (f32 bits, i32 as u32), read back at the engine's step.
static G: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];
static G_FLAGS: AtomicU32 = AtomicU32::new(0);
static OUT: Mutex<Option<(BufWriter<File>, u64, u64)>> = Mutex::new(None);
static LINES: AtomicU64 = AtomicU64::new(0);
const MAX_BYTES: u64 = 120 << 20;

const HEADER: &str = "ms dt gear wanted own_state state cut share flags rt lt thr drive revs_arg idle top hold \
x1 x2 x3 r334 r338 idx d1074 d107c d1098 ratio \
e30 e34 e38 e3c e40 e44 e48b e94b ec8 ed0 eecb e11cb \
g54 g5c g60 g64 g68 g9c ga4 gc0 kmh \
w0 w1 w2 w3";

/// At the gearbox update of the player's car.
#[allow(clippy::too_many_arguments)]
pub(super) fn gearbox(b: &Box_, own_state: i32, throttle: f32, drive: f32, revs: f32, idle: f32, top: f32, triggers: [f32; 2], flags: u32) {
    let v = [
        b.engaged as u32,
        b.wanted as u32,
        own_state as u32,
        throttle.to_bits(),
        drive.to_bits(),
        revs.to_bits(),
        idle.to_bits(),
        top.to_bits(),
        triggers[0].to_bits(),
        triggers[1].to_bits(),
        0,
        0,
    ];
    for (slot, v) in G.iter().zip(v) {
        slot.store(v, Relaxed);
    }
    G_FLAGS.store(flags, Relaxed);
}

fn f(at: u64) -> f32 {
    peek::<f32>(at).unwrap_or(f32::NAN)
}

fn byte(at: u64) -> u8 {
    peek::<u8>(at).unwrap_or(255)
}

/// At the engine's step of the player's car: `x` the saved xmm1..3, `hold` the slipping clutch's revs,
/// `slip` whether our clutch slips.
#[allow(clippy::too_many_arguments)]
pub fn engine(now: u64, dt: f32, drivetrain: u64, data: u64, gb: u64, engine: u64, x: [f32; 3], hold: f32, kmh: f32) {
    let g = |i: usize| G[i].load(Relaxed);
    let gf = |i: usize| f32::from_bits(G[i].load(Relaxed));
    let (lt, rt) = (gf(8), gf(9));
    if rt < 0.05 && lt < 0.05 {
        // Let go: what is left goes to the file now (the game may be closed next).
        if let Ok(mut out) = OUT.try_lock()
            && let Some((w, _, flushed)) = out.as_mut()
            && now.saturating_sub(*flushed) >= 200
        {
            *flushed = now;
            let _ = w.flush();
        }
        return;
    }
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    if out.is_none() {
        let path = crate::root().join("logs").join("manual6-torque.txt");
        let Ok(file) = File::create(path) else { return };
        let mut w = BufWriter::with_capacity(1 << 16, file);
        let _ = writeln!(w, "{HEADER}");
        *out = Some((w, 0, now));
    }
    let Some((w, bytes, flushed)) = out.as_mut() else { return };
    if *bytes > MAX_BYTES {
        return;
    }
    let idx = peek::<i32>(data + 0x33c).unwrap_or(0).clamp(0, 2) as u64;
    let ratio = f(gb + 0x84);
    // The wheels: `d` driven, spin times radius (m/s), the road along it (m/s), contacts.
    let mut wheels = String::new();
    let holder: u64 = peek(drivetrain + 8).unwrap_or(0);
    let count = peek::<i32>(holder + 0x64).unwrap_or(0).clamp(0, 4) as u64;
    for i in 0..4u64 {
        if i >= count {
            wheels.push_str(" -");
            continue;
        }
        let wheel: u64 = peek(holder + 0x2e8 + 8 * i).unwrap_or(0);
        let driven = byte(wheel + 0x1198) & 0x10 != 0;
        let spin = f(wheel + 0x14) * f(wheel + 0x1290);
        let road = f(wheel + 0xb94);
        let contacts = peek::<u32>(wheel + 0xa0).unwrap_or(99);
        wheels.push_str(&format!(" {}{:.2}/{:.2}/{}", if driven { "d" } else { "f" }, spin, road, contacts));
    }
    let line = format!(
        "{now} {dt:.5} {} {} {} {} {} {:.3} {:x} {rt:.2} {lt:.2} {:.3} {:.2} {:.2} {:.1} {:.1} {hold:.1} \
{:.3} {:.3} {:.4} {:.3} {:.3} {idx} {:.3} {:.4} {:.3} {ratio:.4} \
{:.3} {:.2} {:.3} {:.3} {:.3} {:.3} {} {} {:.3} {:.3} {} {} \
{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} {kmh:.1}{wheels}\n",
        g(0) as i32,
        g(1) as i32,
        g(2) as i32,
        peek::<i32>(gb + 0x50).unwrap_or(-9),
        byte(gb + 0x6c),
        f(gb + 0x58),
        G_FLAGS.load(Relaxed),
        gf(3),
        gf(4),
        gf(5),
        gf(6),
        gf(7),
        x[0],
        x[1],
        x[2],
        f(data + 0x334),
        f(data + 0x338),
        f(data + 0x1074 + idx * 0x34),
        f(data + 0x107c + idx * 0x34),
        f(data + 0x1098 + idx * 0x34),
        f(engine + 0x30),
        f(engine + 0x34),
        f(engine + 0x38),
        f(engine + 0x3c),
        f(engine + 0x40),
        f(engine + 0x44),
        byte(engine + 0x48),
        byte(engine + 0x94),
        f(engine + 0xc8),
        f(engine + 0xd0),
        byte(engine + 0xec),
        byte(engine + 0x11c),
        f(gb + 0x54),
        f(gb + 0x5c),
        f(gb + 0x60),
        f(gb + 0x64),
        f(gb + 0x68),
        f(gb + 0x9c),
        f(gb + 0xa4),
        f(gb + 0xc0),
    );
    if w.write_all(line.as_bytes()).is_ok() {
        *bytes += line.len() as u64;
    }
    LINES.fetch_add(1, Relaxed);
    if now.saturating_sub(*flushed) >= 500 {
        *flushed = now;
        let _ = w.flush();
    }
}
