//! Camber and wheel spacing: how the wheels of the player's car are tilted and how far out they sit, set
//! from two rows of the garage's ("Camber", "Wheel Spacing": `susp.rs` offers them and keeps the figures).
//!
//! A wheel is drawn, and placed for its physics, through a line of bones of the car's skeleton (wheel,
//! camber, the steering's, spacer, ... down to the chassis). The skeleton's own bones are the model's rest
//! pose; what a car really uses for the bones a wheel drives is kept in the wheel itself: a run of blocks
//! ([`BLOCKS`], each [`BLOCK`] long), each one a bone's number in the skeleton, then that bone's transform
//! as the car has it (three rows of rotation and one of position, 16 bytes each, from `+0x10`), then a copy
//! the game makes of it every frame. The game writes them when a wheel kit is put on (a kit's camber of
//! 0.03 to 0.09 radians, its spacers of a centimetre to five) and leaves them be otherwise, so what is
//! written here stays; and once the car is awake the wheel's place for its physics follows the spacer
//! (seen on the Hellion: 8 cm out on each wheel made the track 16 cm wider, drawn and driven).
//!
//! - Camber is a turn of the "camber_.." bone about the car's length. The bone's own frame is not the
//!   car's on every model (a drift build's front bones lean with the kingpin), so the turn is made in the
//!   car's frame and brought into the bone's through its parents' rest pose ([`parents`], [`turned`]).
//!   Rows are the images of the axes (a vector is multiplied from the left), as the game keeps them.
//! - Spacing moves the "spacer_sus_.." bone along the car's width, seen from that bone's parent ([`along`]).
//!
//! Both are added to what the game itself has in the block, which is kept per wheel and taken again
//! whenever the game writes a new one (another kit), as the ride height's is.

use super::{peek, pointer_ok};
use std::sync::Mutex;

pub(crate) type Rot = [[f32; 3]; 3];

const SAME: Rot = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// The wheel's blocks: the first and the last one's place in the wheel, and a block's length.
const BLOCKS: std::ops::RangeInclusive<u64> = 0xc20..=0xf80;
const BLOCK: usize = 0x90;
/// In a block: the rotation's rows, and the position.
const ROWS: u64 = 0x10;
const PLACE: u64 = 0x40;
/// How fast a tilt is brought to its figure (radians a second), and a spacing (metres a second).
const TILT_RATE: f32 = 0.7;
const SPACE_RATE: f32 = 0.5;

/// A wheel's camber bone: where its rotation is kept, its parents' rest pose, the game's own rotation,
/// the one written, and the tilt now (radians, more leans the top to the car's right).
#[derive(Clone, Copy)]
struct Camber {
    at: u64,
    parents: Rot,
    own: Rot,
    set: Rot,
    now: f32,
}

/// A wheel's spacer bone: where its position is kept, the car's width as its parent sees it, the game's
/// own position, the one written, and how far out it is now (metres to the car's right).
#[derive(Clone, Copy)]
struct Spacer {
    at: u64,
    along: [f32; 3],
    own: [f32; 3],
    set: [f32; 3],
    now: f32,
}

struct Wheel {
    wheel: u64,
    fragment: u64,
    left: bool,
    camber: Option<Camber>,
    spacer: Option<Spacer>,
}

/// The wheels looked at (those of the cars driven lately).
static WHEELS: Mutex<Vec<Wheel>> = Mutex::new(Vec::new());
static STEPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A bone's rotation as rows, from its quaternion (x, y, z, w).
pub(crate) fn rows_of([x, y, z, w]: [f32; 4]) -> Rot {
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

pub(crate) fn times(a: &Rot, b: &Rot) -> Rot {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn turned_over(a: &Rot) -> Rot {
    [[a[0][0], a[1][0], a[2][0]], [a[0][1], a[1][1], a[2][1]], [a[0][2], a[1][2], a[2][2]]]
}

/// A turn about the car's length: more leans a wheel's top to the car's right.
fn lean(angle: f32) -> Rot {
    let (s, c) = angle.sin_cos();
    [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]
}

/// The bone's rotation with the lean added: the lean is the car's, brought into the bone's parent's
/// frame (`parents`: that parent's rest pose in the car).
pub(crate) fn turned(own: &Rot, parents: &Rot, angle: f32) -> Rot {
    times(own, &times(&times(parents, &lean(angle)), &turned_over(parents)))
}

/// The car's width (its right) as seen from a bone whose rest pose in the car is `parents`.
pub(crate) fn along(parents: &Rot) -> [f32; 3] {
    [parents[0][0], parents[1][0], parents[2][0]]
}

/// The lean of a wheel for a camber in degrees (less than nothing: the top leans in).
pub(crate) fn lean_of(degrees: f32, left: bool) -> f32 {
    if left { -degrees.to_radians() } else { degrees.to_radians() }
}

fn near(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1e-5)
}

fn flat(r: &Rot) -> [f32; 9] {
    [r[0][0], r[0][1], r[0][2], r[1][0], r[1][1], r[1][2], r[2][0], r[2][1], r[2][2]]
}

/// What the game itself has: the one kept while the block still holds what was written, else the block's.
fn own_of<T: Copy>(kept: T, set: &[f32], now: T, now_flat: &[f32]) -> T {
    if near(now_flat, set) { kept } else { now }
}

fn toward(now: f32, want: f32, reach: f32) -> f32 {
    if (want - now).abs() <= reach { want } else { now + reach.copysign(want - now) }
}

/// A block's rotation, when it is one (every figure finite and no longer than an axis).
fn rotation_at(at: u64) -> Option<Rot> {
    let v = peek::<[f32; 12]>(at)?;
    let rot = [[v[0], v[1], v[2]], [v[4], v[5], v[6]], [v[8], v[9], v[10]]];
    flat(&rot).iter().all(|x| x.is_finite() && x.abs() <= 1.01).then_some(rot)
}

fn place_at(at: u64) -> Option<[f32; 3]> {
    peek::<[f32; 3]>(at).filter(|p| p.iter().all(|x| x.is_finite() && x.abs() < 20.0))
}

/// A model's skeleton: its bones (0x50 bytes each: quaternion at `+0`, name at `+0x30`, parent, an `i16`,
/// at `+0x46`) and how many.
struct Skeleton {
    bones: u64,
    count: u64,
}

impl Skeleton {
    fn of(fragment: u64) -> Option<Self> {
        let drawable = peek::<u64>(fragment + 0x18).filter(|p| pointer_ok(*p))?;
        let skeleton = peek::<u64>(drawable + 0x18).filter(|p| pointer_ok(*p))?;
        let bones = peek::<u64>(skeleton + 0x28).filter(|p| pointer_ok(*p))?;
        let count = u64::from(peek::<u16>(skeleton + 0x6c)?);
        (1..=2048).contains(&count).then_some(Self { bones, count })
    }

    /// The side letter after `prefix` in the bone's name (`l` or `r`), when its name is `prefix`, a side
    /// and an end, and no more. (A name is characters: where it starts is not a multiple of 8.)
    fn side(&self, bone: u64, prefix: &[u8]) -> Option<u8> {
        let name = peek::<u64>(self.bones + bone * 0x50 + 0x30).filter(|p| pointer_ok(*p & !7))?;
        for (i, c) in prefix.iter().enumerate() {
            if peek::<u8>(name + i as u64)? != *c {
                return None;
            }
        }
        let n = prefix.len() as u64;
        let tail = peek::<[u8; 3]>(name + n)?;
        (matches!(tail[0], b'l' | b'r') && tail[1].is_ascii_lowercase() && tail[2] == 0).then_some(tail[0])
    }

    /// The rest pose, in the car, of the bone a bone hangs from: its parents' rotations, nearest first.
    fn parents(&self, bone: u64) -> Option<Rot> {
        let mut pose = SAME;
        let mut at = bone;
        for _ in 0..64 {
            let parent = peek::<i16>(self.bones + at * 0x50 + 0x46)?;
            if parent < 0 {
                return Some(pose);
            }
            at = parent as u64;
            if at >= self.count {
                return None;
            }
            pose = times(&pose, &rows_of(peek::<[f32; 4]>(self.bones + at * 0x50)?));
        }
        None
    }
}

/// A wheel's camber and spacer blocks, by their bones' names.
fn find(wheel: u64, fragment: u64) -> Wheel {
    let mut found = Wheel { wheel, fragment, left: false, camber: None, spacer: None };
    let Some(skeleton) = Skeleton::of(fragment) else { return found };
    for block in BLOCKS.step_by(BLOCK) {
        let Some(bone) = peek::<u32>(wheel + block).map(u64::from).filter(|b| *b > 0 && *b < skeleton.count) else { continue };
        if found.camber.is_none()
            && let Some(side) = skeleton.side(bone, b"camber_")
            && let (Some(parents), Some(own)) = (skeleton.parents(bone), rotation_at(wheel + block + ROWS))
        {
            found.left = side == b'l';
            found.camber = Some(Camber { at: wheel + block + ROWS, parents, own, set: own, now: 0.0 });
        } else if found.spacer.is_none()
            && let Some(side) = skeleton.side(bone, b"spacer_sus_")
            && let (Some(parents), Some(own)) = (skeleton.parents(bone), place_at(wheel + block + PLACE))
        {
            found.left = side == b'l';
            found.spacer = Some(Spacer { at: wheel + block + PLACE, along: along(&parents), own, set: own, now: 0.0 });
        }
    }
    found
}

/// On the player's drivetrain update: the camber (degrees, front and rear; less than nothing leans the
/// tops in) and the spacing (metres out, front and rear) are added to what the car's wheels have of their
/// own. Returns whether something was written (the car is then woken).
pub(crate) fn step(first: u64, holder: u64, fragment: Option<u64>, camber: (f32, f32), spacing: (f32, f32), now_ms: u64) -> bool {
    let asked = camber != (0.0, 0.0) || spacing != (0.0, 0.0);
    let Ok(mut wheels) = WHEELS.lock() else { return false };
    // Nothing asked and nothing moved: the wheels are not looked at.
    if !asked && wheels.is_empty() {
        return false;
    }
    let Some(fragment) = fragment else { return false };
    let gap = now_ms.saturating_sub(STEPPED.swap(now_ms, std::sync::atomic::Ordering::Relaxed)).min(50) as f32 / 1000.0;
    let count = peek::<i32>(holder + 0x64).unwrap_or(0).clamp(0, 8) as u64;
    let mut written = false;
    for i in 0..count {
        let Some(wheel) = peek::<u64>(holder + 0x2e8 + 8 * i).filter(|w| pointer_ok(*w)) else { continue };
        let at = match wheels.iter().position(|w| w.wheel == wheel && w.fragment == fragment) {
            Some(at) => at,
            None if asked => {
                wheels.retain(|w| w.wheel != wheel);
                let found = find(wheel, fragment);
                if i == 0 {
                    tracing::info!(first = format_args!("{first:x}"), camber = found.camber.is_some(), spacer = found.spacer.is_some(), "camber: the car's wheel bones");
                }
                wheels.push(found);
                wheels.len() - 1
            }
            None => continue,
        };
        let ahead = peek::<f32>(wheel + 0x1204).is_some_and(|y| y > 0.0);
        let left = wheels[at].left;
        if let Some(c) = wheels[at].camber.as_mut()
            && let Some(now) = rotation_at(c.at)
        {
            let own = own_of(c.own, &flat(&c.set), now, &flat(&now));
            let angle = toward(c.now, lean_of(if ahead { camber.0 } else { camber.1 }, left), TILT_RATE * gap);
            let want = turned(&own, &c.parents, angle);
            if !near(&flat(&now), &flat(&want)) {
                for (row, to) in want.iter().zip([0u64, 0x10, 0x20]) {
                    // SAFETY: the rotation's rows of the wheel's own block, read just above (the car's
                    // data, which the game reads every frame and writes only when a kit is put on).
                    unsafe { ((c.at + to) as *mut [f32; 3]).write_unaligned(*row) };
                }
                written = true;
            }
            (c.own, c.set, c.now) = (own, want, angle);
        }
        if let Some(s) = wheels[at].spacer.as_mut()
            && let Some(now) = place_at(s.at)
        {
            let own = own_of(s.own, &s.set, now, &now);
            let out = if ahead { spacing.0 } else { spacing.1 };
            let far = toward(s.now, if left { -out } else { out }, SPACE_RATE * gap);
            let want = [own[0] + far * s.along[0], own[1] + far * s.along[1], own[2] + far * s.along[2]];
            if !near(&now, &want) {
                // SAFETY: the position of the wheel's own block, read just above.
                unsafe { (s.at as *mut [f32; 3]).write_unaligned(want) };
                written = true;
            }
            (s.own, s.set, s.now) = (own, want, far);
        }
    }
    if !asked {
        // A wheel back as the game has it is no longer followed.
        wheels.retain(|w| w.camber.is_some_and(|c| c.now != 0.0) || w.spacer.is_some_and(|s| s.now != 0.0));
    }
    while wheels.len() > 64 {
        wheels.remove(0);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &Rot, b: &Rot) -> bool {
        near(&flat(a), &flat(b))
    }

    #[test]
    fn a_quaternion_gives_the_rows_the_game_keeps() {
        assert!(close(&rows_of([0.0, 0.0, 0.0, 1.0]), &SAME));
        // Half a turn about the upright: the right and the front are turned about.
        assert!(close(&rows_of([0.0, 0.0, 1.0, 0.0]), &[[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]));
        // The drift Hellion's front drive bone (5 degrees about the width), as its block had it.
        let r = rows_of([(2.5f32).to_radians().sin(), 0.0, 0.0, (2.5f32).to_radians().cos()]);
        assert!((r[1][2] - 0.0872).abs() < 1e-3 && (r[2][1] + 0.0872).abs() < 1e-3 && (r[1][1] - 0.9962).abs() < 1e-3);
    }

    #[test]
    fn camber_less_than_nothing_leans_the_tops_in() {
        // The Hellion's rear bones are the car's frame: a kit's 0.09 radians was rows (c, 0, -s), (s, 0, c)
        // on the left wheel and the mirror of it on the right.
        let (s, c) = (0.09f32).sin_cos();
        let left = turned(&SAME, &SAME, lean_of(-(0.09f32).to_degrees(), true));
        assert!(close(&left, &[[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]));
        let right = turned(&SAME, &SAME, lean_of(-(0.09f32).to_degrees(), false));
        assert!(close(&right, &[[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]));
        // The upright's image: the left wheel's top goes to the car's right (in), the right's to its left.
        assert!(left[2][0] > 0.0 && right[2][0] < 0.0);
    }

    #[test]
    fn the_lean_is_the_cars_whatever_the_bones_frame() {
        // A parent turned a quarter about the upright: the car's length is the bone's width there, and the
        // wheel, whose own rotation undoes the parent's, still ends up leant about the car's length.
        let parents = rows_of([0.0, 0.0, (0.5f32).sqrt(), (0.5f32).sqrt()]);
        let own = turned_over(&parents);
        let in_car = times(&turned(&own, &parents, 0.2), &parents);
        assert!(close(&in_car, &lean(0.2)));
        // And it adds to a camber the game put there.
        let kit = lean(0.03);
        assert!(close(&turned(&kit, &SAME, 0.1), &lean(0.13)));
    }

    #[test]
    fn spacing_goes_along_the_cars_width_as_the_parent_sees_it() {
        assert_eq!(along(&SAME), [1.0, 0.0, 0.0]);
        // A parent turned half about the upright sees the car's right as its left.
        let a = along(&rows_of([0.0, 0.0, 1.0, 0.0]));
        assert!((a[0] + 1.0).abs() < 1e-6 && a[1].abs() < 1e-6);
    }

    #[test]
    fn the_games_own_is_kept_until_the_game_writes_another() {
        let (own, set) = ([0.0f32, 0.0, 0.0], [-0.08f32, 0.0, 0.0]);
        // Still what was written: the game's is the one kept.
        assert_eq!(own_of(own, &set, set, &set), own);
        // The game wrote a new one (a kit with spacers): that is its own now.
        let kit = [-0.05f32, 0.0, 0.0];
        assert_eq!(own_of(own, &set, kit, &kit), kit);
        assert_eq!(lean_of(-10.0, true), (10.0f32).to_radians());
        assert_eq!(lean_of(-10.0, false), -(10.0f32).to_radians());
    }
}
