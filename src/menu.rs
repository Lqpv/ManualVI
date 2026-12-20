//! The in-game menu. Home or R1 + Left open and close it (`MANUAL6_MENU_KEY`: another virtual-key code);
//! while it is open the arrow keys or the D-pad pick a row and change it, Enter or A changes it too, and
//! Escape, Backspace or B close it. Neither the keys nor the pad's buttons the menu uses reach the game
//! while it is open (larp turns the arrows into the D-pad, whose Up is the phone), nor after it closed while
//! they are still held.
//!
//! The menu's state goes to `Larp\logs\manual6-menu.txt` for the display (Menu.cs draws it, in the app's
//! language); the gauge's settings to `%LOCALAPPDATA%\ManualVI\gauge.ini`, which ManualVI.exe writes too.
//!
//! Three pages: the main one (driving, the garage, rows that open the others: Enter, Right or A, and the
//! language last), the gauge's (with the performance panel's rows) and the menu's own (its place and size, in
//! `%LOCALAPPDATA%\ManualVI\menu.ini`). Escape, Backspace or B go back from those.
//!
//! New rows: a variant in [`Row`], its place in [`MAIN`] or [`GAUGE`], what Left / Right do in [`Menu::change`], its
//! value in [`Menu::write_state`], and its label and values in Menu.cs.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::manual_gearbox;
use crate::manual_gearbox::drive;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Drive,
    Manual,
    /// Quick shift (menu.ini `quickshift=1`): in manual the press shifts, the gear is in at once, and any gear
    /// goes in at any speed.
    QuickShift,
    /// Traction control's level (menu.ini `tc=`, 0 off to 3 high).
    Tc,
    /// Launch control's revs (menu.ini `launch=`, percent of the top; 0 off).
    Launch,
    /// All that helps a slide backwards (menu.ini `slide=0`: off, the game's own way).
    SlideAid,
    /// Every style's options and the drift setup in any garage (menu.ini `kits=0`: the game's own lists).
    Kits,
    /// Nothing to pay in a garage (menu.ini `free=1`; off unless asked).
    Free,
    /// Garages take any vehicle, police and army ones too (menu.ini `anycar=0`: only those the game lets in).
    AnyCar,
    /// The garage's ride height row and the heights set (menu.ini `height=0`: off, the cars' own heights).
    Height,
    /// The garage's wheel position row and the positions set (menu.ini `wheelpos=0`: off, the cars' own).
    WheelPos,
    /// The performance panel on / off, its power and torque on / off, and a reset of the figures: on the gauge's page.
    PerfShow,
    /// The engine's power and torque in the panel (gauge.ini `power=0`: hidden).
    PerfPower,
    PerfReset,
    /// The game's garage tuning menu where the car stands (experimental; locked until the game is ready).
    Garage,
    /// Opens the gauge's page.
    Gauge,
    /// Opens the menu's own page.
    Menu,
    MenuLang,
    /// The garage's rows of this mod in Arabic (menu.ini `garagear=1`; needs an Arabic translation mod's font).
    GarageAr,
    MenuPlace,
    MenuSize,
    Show,
    Style,
    Theme,
    Size,
    Opacity,
    Place,
    /// Small moves from the place: right (+) / left, up (+) / down, in steps of [`NUDGE`].
    GaugeX,
    GaugeY,
    Units,
    MenuX,
    MenuY,
}

const MAIN: [Row; 15] = [
    Row::Drive,
    Row::Manual,
    Row::QuickShift,
    Row::Tc,
    Row::Launch,
    Row::SlideAid,
    Row::Garage,
    Row::Kits,
    Row::Free,
    Row::AnyCar,
    Row::Height,
    Row::WheelPos,
    Row::Gauge,
    Row::Menu,
    Row::MenuLang,
];
const MENU_ROWS: [Row; 5] = [Row::MenuSize, Row::MenuPlace, Row::MenuX, Row::MenuY, Row::GarageAr];
/// The moves' range in steps; a step is half a percent of the screen (Gauges.cs, Menu.cs).
const NUDGE: i32 = 80;
const GAUGE: [Row; 12] = [
    Row::Show,
    Row::Style,
    Row::Theme,
    Row::Size,
    Row::Opacity,
    Row::Units,
    Row::PerfShow,
    Row::PerfPower,
    Row::PerfReset,
    Row::Place,
    Row::GaugeX,
    Row::GaugeY,
];

const STYLES: [&str; 5] = ["dual", "round", "digital", "sport", "minimal"];
const THEMES: [&str; 6] = ["purple", "blue", "red", "green", "white", "gold"];
const PLACES: [&str; 6] = ["br", "bl", "tr", "tl", "bc", "tc"];
const UNITS: [&str; 2] = ["kmh", "mph"];
/// Size and opacity in percent, steps of 10.
const SIZE: (i32, i32) = (50, 160);
const OPACITY: (i32, i32) = (30, 100);
const LANGS: [&str; 2] = ["ar", "en"];
/// The menu's place: left, middle, right of the screen.
const MENU_PLACES: [&str; 3] = ["left", "center", "right"];
const MENU_SIZE: (i32, i32) = (70, 150);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Main,
    Gauge,
    Menu,
}

/// A settings file of ManualVI's (gauge.ini, menu.ini) as read: its lines kept (comments and keys we do not
/// know), ours changed in place.
struct Ini {
    name: &'static str,
    lines: Vec<String>,
}

fn app_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ManualVI"))
}

impl Ini {
    fn path(&self) -> Option<PathBuf> {
        app_dir().map(|d| d.join(self.name))
    }

    fn load(name: &'static str) -> Self {
        let mut ini = Self { name, lines: Vec::new() };
        let text = ini.path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        ini.lines = text.trim_start_matches('\u{feff}').lines().map(str::to_owned).collect();
        ini
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.lines.iter().rev().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
        })
    }

    fn set(&mut self, key: &str, value: &str) {
        let line = format!("{key}={value}");
        match self.lines.iter_mut().find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))) {
            Some(l) => *l = line,
            None => self.lines.push(line),
        }
    }

    /// A move (`dx`, `dy`): one step that way, or back to 0 (`reset`: Enter / A).
    fn nudge(&mut self, key: &str, dir: i32, reset: bool) {
        let v = if reset { 0 } else { (self.steps(key) + dir).clamp(-NUDGE, NUDGE) };
        self.set(key, &v.to_string());
    }

    fn steps(&self, key: &str) -> i32 {
        self.get(key).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(-NUDGE, NUDGE)
    }

    fn pick(&self, key: &str, from: &[&str], default: usize) -> usize {
        self.get(key).and_then(|v| from.iter().position(|x| *x == v)).unwrap_or(default)
    }

    fn percent(&self, key: &str, range: (i32, i32), default: i32) -> i32 {
        let v = self.get(key).and_then(|v| v.parse::<f32>().ok()).map_or(default, |f| (f * 100.0).round() as i32);
        v.clamp(range.0, range.1)
    }

    /// Where the gauge is: a corner or edge's index, or `None` for a place dragged in the app.
    fn place(&self) -> Option<usize> {
        match self.get("place") {
            Some("custom") => None,
            Some(p) => Some(PLACES.iter().position(|x| *x == p).unwrap_or(0)),
            // Before "place": a dragged gauge kept its X and Y.
            None => {
                let xy = |k| self.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(-1.0);
                if xy("x") >= 0.0 && xy("y") >= 0.0 { None } else { Some(0) }
            }
        }
    }

    fn save(&self) {
        let Some(path) = self.path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut text = self.lines.join("\r\n");
        text.push_str("\r\n");
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

struct Menu {
    open: bool,
    sel: usize,
    /// On the gauge's page.
    page: Page,
    gauge: Ini,
    /// menu.ini.
    look: Ini,
    /// Something to write: the menu's file, gauge.ini, menu.ini.
    state_dirty: bool,
    gauge_dirty: bool,
    look_dirty: bool,
}

/// The app's language (settings.txt `Lang=`): the menu's until it is given one.
fn app_lang() -> &'static str {
    let text = app_dir().and_then(|d| std::fs::read_to_string(d.join("settings.txt")).ok()).unwrap_or_default();
    let en = text.lines().any(|l| l.trim_start_matches('\u{feff}').trim() == "Lang=en");
    if en { "en" } else { "ar" }
}

static MENU: Mutex<Option<Menu>> = Mutex::new(None);
/// Open, for the pad filter (no lock while closed).
static OPEN: AtomicBool = AtomicBool::new(false);

fn cycle(i: usize, n: usize, dir: i32) -> usize {
    (i as i32 + dir).rem_euclid(n as i32) as usize
}

impl Menu {
    fn new() -> Self {
        let m = Self::with(Ini::load("gauge.ini"), Ini::load("menu.ini"));
        manual_gearbox::tc::LEVEL.store(m.tc_level(), Relaxed);
        manual_gearbox::launch::PERCENT.store(m.launch(), Relaxed);
        manual_gearbox::set_quick_shift(m.quick_shift());
        manual_gearbox::set_slide_aid(m.slide_aid());
        manual_gearbox::kits::set_on(m.kits());
        manual_gearbox::free::set_on(m.free());
        manual_gearbox::free::set_any_car(m.any_car());
        manual_gearbox::susp::set_on(m.height(), m.wheel_pos());
        manual_gearbox::arabic::set_on(m.garage_ar());
        manual_gearbox::susp::apply_language();
        m
    }

    /// The garage's rows in Arabic (off unless menu.ini says `garagear=1`).
    fn garage_ar(&self) -> bool {
        self.look.get("garagear") == Some("1")
    }

    /// The garage's ride height (on unless menu.ini says `height=0`).
    fn height(&self) -> bool {
        self.look.get("height") != Some("0")
    }

    /// The garage's wheel position (on unless menu.ini says `wheelpos=0`).
    fn wheel_pos(&self) -> bool {
        self.look.get("wheelpos") != Some("0")
    }

    /// The backward slide's helpers on (on unless menu.ini says `slide=0`).
    fn slide_aid(&self) -> bool {
        self.look.get("slide") != Some("0")
    }

    /// Nothing to pay in a garage (off unless menu.ini says `free=1`).
    fn free(&self) -> bool {
        self.look.get("free") == Some("1")
    }

    /// Garages take any vehicle (on unless menu.ini says `anycar=0`).
    fn any_car(&self) -> bool {
        self.look.get("anycar") != Some("0")
    }

    /// Every garage option open (on unless menu.ini says `kits=0`).
    fn kits(&self) -> bool {
        self.look.get("kits") != Some("0")
    }

    /// Quick shift on (off unless menu.ini says `quickshift=1`).
    fn quick_shift(&self) -> bool {
        self.look.get("quickshift") == Some("1")
    }

    /// Launch control's revs in percent of the top (one of its steps; 0 off).
    fn launch(&self) -> u8 {
        let v = self.look.get("launch").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
        if manual_gearbox::launch::STEPS.contains(&v) { v } else { 0 }
    }

    fn tc_level(&self) -> u8 {
        self.look.get("tc").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(manual_gearbox::tc::MAX_LEVEL)
    }

    fn with(gauge: Ini, look: Ini) -> Self {
        Self { open: false, sel: 0, page: Page::Main, gauge, look, state_dirty: true, gauge_dirty: false, look_dirty: false }
    }

    fn rows(&self) -> &'static [Row] {
        match self.page {
            Page::Main => &MAIN,
            Page::Gauge => &GAUGE,
            Page::Menu => &MENU_ROWS,
        }
    }

    fn press(&mut self, nav: Nav) {
        let rows = self.rows();
        let row = rows[self.sel.min(rows.len() - 1)];
        let opens = match row {
            Row::Gauge => Some(Page::Gauge),
            Row::Menu => Some(Page::Menu),
            _ => None,
        };
        match nav {
            Nav::Toggle if !self.open => {
                // gauge.ini may have changed since (ManualVI.exe, a hand edit).
                self.gauge = Ini::load("gauge.ini");
                self.open = true;
                self.page = Page::Main;
                self.sel = 0;
            }
            Nav::Back if self.open && self.page != Page::Main => {
                let from = if self.page == Page::Gauge { Row::Gauge } else { Row::Menu };
                self.page = Page::Main;
                self.sel = MAIN.iter().position(|r| *r == from).unwrap_or(0);
            }
            Nav::Toggle | Nav::Back => self.open = false,
            _ if !self.open => return,
            Nav::Up => self.sel = cycle(self.sel, rows.len(), -1),
            Nav::Down => self.sel = cycle(self.sel, rows.len(), 1),
            Nav::Right | Nav::Ok if opens.is_some() => {
                self.page = opens.unwrap_or(Page::Main);
                self.sel = 0;
            }
            Nav::Left if opens.is_some() => {}
            Nav::Left => self.change(row, -1, false),
            Nav::Right => self.change(row, 1, false),
            Nav::Ok => self.change(row, 1, true),
        }
        OPEN.store(self.open, Relaxed);
        self.state_dirty = true;
    }

    fn lang(&self) -> &'static str {
        self.look.get("lang").and_then(|l| LANGS.iter().find(|x| **x == l).copied()).unwrap_or_else(app_lang)
    }

    /// One step of a row's value; `wrap`: past the end starts again (Enter / A), else it stops there.
    fn change(&mut self, row: Row, dir: i32, wrap: bool) {
        let step = |v: i32, range: (i32, i32)| {
            let n = v + 10 * dir;
            if n > range.1 && wrap { range.0 } else { n.clamp(range.0, range.1) }
        };
        if matches!(row, Row::Show | Row::Style | Row::Theme | Row::Units | Row::Size | Row::Opacity | Row::Place | Row::GaugeX | Row::GaugeY) {
            self.change_gauge(row, dir, wrap, step);
            self.gauge_dirty = true;
            return;
        }
        match row {
            Row::Drive => {
                let next = drive::step(drive::WANTED.load(Relaxed), dir, drive::OWN.load(Relaxed));
                drive::WANTED.store(next, Relaxed);
                tracing::info!(wanted = drive::name(next), "manual6: drive layout asked (menu)");
                return;
            }
            Row::Manual => {
                manual_gearbox::set_manual(!manual_gearbox::manual_on());
                return;
            }
            Row::QuickShift => {
                let on = !self.quick_shift();
                self.look.set("quickshift", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::set_quick_shift(on);
                tracing::info!(on, "manual6: quick shift (menu)");
                return;
            }
            Row::SlideAid => {
                let on = !self.slide_aid();
                self.look.set("slide", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::set_slide_aid(on);
                tracing::info!(on, "manual6: backward slide helpers (menu)");
                return;
            }
            Row::Kits => {
                let on = !self.kits();
                self.look.set("kits", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::kits::set_on(on);
                tracing::info!(on, "manual6: every garage option open (menu)");
                return;
            }
            Row::Free => {
                let on = !self.free();
                self.look.set("free", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::free::set_on(on);
                tracing::info!(on, "manual6: nothing to pay in a garage (menu)");
                return;
            }
            Row::AnyCar => {
                let on = !self.any_car();
                self.look.set("anycar", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::free::set_any_car(on);
                tracing::info!(on, "manual6: garages take any vehicle (menu)");
                return;
            }
            Row::Height | Row::WheelPos => {
                let key = if row == Row::Height { "height" } else { "wheelpos" };
                let on = self.look.get(key) == Some("0");
                self.look.set(key, if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::susp::set_on(self.height(), self.wheel_pos());
                tracing::info!(on, key, "manual6: a garage row of ours (menu)");
                return;
            }
            Row::Gauge | Row::Menu => return,
            Row::Launch => {
                let steps = &manual_gearbox::launch::STEPS;
                let i = steps.iter().position(|s| *s == self.launch()).unwrap_or(0) as i32;
                let n = steps.len() as i32;
                let next = if wrap && i + dir >= n { 0 } else { (i + dir).clamp(0, n - 1) };
                let v = steps[next as usize];
                self.look.set("launch", &v.to_string());
                self.look_dirty = true;
                manual_gearbox::launch::PERCENT.store(v, Relaxed);
                tracing::info!(percent = v, "manual6: launch control (menu)");
                return;
            }
            Row::Tc => {
                let (now, max) = (i32::from(self.tc_level()), i32::from(manual_gearbox::tc::MAX_LEVEL));
                let next = if wrap && now + dir > max { 0 } else { (now + dir).clamp(0, max) };
                self.look.set("tc", &next.to_string());
                self.look_dirty = true;
                manual_gearbox::tc::LEVEL.store(next as u8, Relaxed);
                tracing::info!(level = next, "manual6: traction control (menu)");
                return;
            }
            Row::PerfShow => {
                let on = self.gauge.get("perf") != Some("0");
                self.gauge.set("perf", if on { "0" } else { "1" });
                self.gauge_dirty = true;
                return;
            }
            Row::PerfPower => {
                let on = self.gauge.get("power") != Some("0");
                self.gauge.set("power", if on { "0" } else { "1" });
                self.gauge_dirty = true;
                return;
            }
            Row::Garage => {
                match manual_gearbox::shop::status() {
                    // Opened: this menu goes, so the garage's gets the pad.
                    1 | 5 | 6 => {
                        manual_gearbox::shop::open();
                        self.open = false;
                    }
                    2 | 3 => manual_gearbox::shop::cancel(),
                    _ => {}
                }
                return;
            }
            Row::PerfReset => {
                manual_gearbox::perf::reset();
                tracing::info!("manual6: performance figures reset (menu)");
                return;
            }
            Row::GarageAr => {
                let on = !self.garage_ar();
                self.look.set("garagear", if on { "1" } else { "0" });
                self.look_dirty = true;
                manual_gearbox::arabic::set_on(on);
                manual_gearbox::susp::apply_language();
                return;
            }
            Row::MenuLang => {
                let next = LANGS[cycle(LANGS.iter().position(|l| *l == self.lang()).unwrap_or(0), LANGS.len(), dir)];
                self.look.set("lang", next);
                self.look_dirty = true;
                return;
            }
            Row::MenuPlace => {
                let l = &mut self.look;
                l.set("place", MENU_PLACES[cycle(l.pick("place", &MENU_PLACES, 0), MENU_PLACES.len(), dir)]);
                // The moves were from the last place.
                l.set("dx", "0");
                l.set("dy", "0");
                self.look_dirty = true;
                return;
            }
            Row::MenuX | Row::MenuY => {
                self.look.nudge(if row == Row::MenuX { "dx" } else { "dy" }, dir, wrap);
                self.look_dirty = true;
                return;
            }
            Row::MenuSize => {
                let v = step(self.look.percent("size", MENU_SIZE, 100), MENU_SIZE);
                self.look.set("size", &format!("{:.1}", v as f32 / 100.0));
                self.look_dirty = true;
                return;
            }
            _ => {}
        }
    }

    fn change_gauge(&mut self, row: Row, dir: i32, wrap: bool, step: impl Fn(i32, (i32, i32)) -> i32) {
        let g = &mut self.gauge;
        match row {
            Row::Show => {
                let on = g.get("show") != Some("0");
                g.set("show", if on { "0" } else { "1" });
            }
            Row::Style => g.set("style", STYLES[cycle(g.pick("style", &STYLES, 0), STYLES.len(), dir)]),
            Row::Theme => g.set("theme", THEMES[cycle(g.pick("theme", &THEMES, 0), THEMES.len(), dir)]),
            Row::Units => g.set("units", UNITS[cycle(g.pick("units", &UNITS, 0), UNITS.len(), dir)]),
            Row::Size => {
                let v = step(g.percent("size", SIZE, 100), SIZE);
                g.set("size", &format!("{:.1}", v as f32 / 100.0));
            }
            Row::Opacity => {
                let v = step(g.percent("opacity", OPACITY, 100), OPACITY);
                g.set("opacity", &format!("{:.1}", v as f32 / 100.0));
            }
            Row::Place => {
                // From a dragged place, Right goes to the first corner, Left to the last.
                let next = match g.place() {
                    Some(i) => cycle(i, PLACES.len(), dir),
                    None if dir > 0 => 0,
                    None => PLACES.len() - 1,
                };
                g.set("place", PLACES[next]);
                g.set("dx", "0");
                g.set("dy", "0");
            }
            Row::GaugeX => g.nudge("dx", dir, wrap),
            Row::GaugeY => g.nudge("dy", dir, wrap),
            _ => {}
        }
    }

    /// The menu's file for the display: `key=value` lines. Gauge rows are read from gauge.ini there.
    fn write_state(&self) {
        let (wanted, own) = (drive::WANTED.load(Relaxed), drive::OWN.load(Relaxed));
        let text = format!(
            "open={}\r\npage={}\r\nsel={}\r\nrows={}\r\ndrive={}\r\ncar={}\r\nmanual={}\r\nquickshift={}\r\ntc={}\r\nlaunch={}\r\nslide={}\r\nkits={}\r\nfree={}\r\nanycar={}\r\nheight={}\r\nwheelpos={}\r\nplace={}\r\nlang={}\r\nmenuplace={}\r\nmenusize={}\r\nmenudx={}\r\nmenudy={}\r\ngarage={}\r\ngaragear={}\r\n",
            u8::from(self.open),
            format!("{:?}", self.page).to_lowercase(),
            self.sel,
            self.rows().iter().map(|r| format!("{r:?}").to_lowercase()).collect::<Vec<_>>().join(","),
            // The car's own layout asked for is stock.
            if wanted == own { drive::STOCK } else { wanted },
            drive::name(own),
            u8::from(manual_gearbox::manual_on()),
            u8::from(self.quick_shift()),
            self.tc_level(),
            self.launch(),
            u8::from(self.slide_aid()),
            u8::from(self.kits()),
            u8::from(self.free()),
            u8::from(self.any_car()),
            u8::from(self.height()),
            u8::from(self.wheel_pos()),
            self.gauge.place().map_or("custom", |i| PLACES[i]),
            self.lang(),
            MENU_PLACES[self.look.pick("place", &MENU_PLACES, 0)],
            self.look.percent("size", MENU_SIZE, 100),
            self.look.steps("dx"),
            self.look.steps("dy"),
            manual_gearbox::shop::status(),
            u8::from(self.garage_ar()),
        );
        let path = menu_file();
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn with_menu<T>(f: impl FnOnce(&mut Menu) -> T) -> T {
    let mut m = MENU.lock().unwrap_or_else(|e| e.into_inner());
    f(m.get_or_insert_with(Menu::new))
}

pub fn menu_file() -> PathBuf {
    crate::root().join("logs").join("manual6-menu.txt")
}

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

// ---- The pad --------------------------------------------------------------------------------------------
/// The pad's buttons as the gearbox has them (larp's bits).
const A: u32 = 0x4;
const B: u32 = 0x8;
const UP: u32 = 0x40;
const DOWN: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;
const RB: u32 = 0x800;
/// Hidden from the game while the menu is open.
const OURS: u32 = A | B | UP | DOWN | LEFT | RIGHT | RB;
/// Opens and closes the menu: R1 + Left.
const COMBO: u32 = RB | LEFT;

/// Held D-pad directions repeat after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(120);

struct PadState {
    last: u32,
    /// Since when each direction is held, and its last repeat.
    held: [Option<(Instant, Instant)>; 4],
    /// Buttons held when the menu closed: kept from the game until let go.
    swallow: u32,
    /// Buttons held when the menu opened: no navigation until let go.
    ignore: u32,
    /// When R1 + Left last opened or closed it: a second press of it this soon is not taken (another mod's
    /// reading of the same pad can come between ours, without the buttons).
    toggled: Option<Instant>,
}

static PAD: Mutex<PadState> = Mutex::new(PadState { last: 0, held: [None; 4], swallow: 0, ignore: 0, toggled: None });
const TOGGLE_AGAIN: Duration = Duration::from_millis(400);

/// One pad reading: works the menu and returns the buttons the game must not get.
pub fn pad(bits: u32, now: Instant) -> u32 {
    let mut p = PAD.lock().unwrap_or_else(|e| e.into_inner());
    let pressed = bits & !p.last;
    p.last = bits;
    p.swallow &= bits;
    p.ignore &= bits;
    let mut navs = Vec::new();
    if bits & COMBO == COMBO && pressed & COMBO != 0 {
        if p.toggled.is_none_or(|t| now.duration_since(t) >= TOGGLE_AGAIN) {
            navs.push(Nav::Toggle);
            p.toggled = Some(now);
        }
        p.ignore = bits;
        p.held = [None; 4];
    } else if is_open() {
        let (bits, pressed) = (bits & !p.ignore, pressed & !p.ignore);
        for (i, (bit, nav)) in [(UP, Nav::Up), (DOWN, Nav::Down), (LEFT, Nav::Left), (RIGHT, Nav::Right)].into_iter().enumerate() {
            if pressed & bit != 0 {
                p.held[i] = Some((now, now));
                navs.push(nav);
            } else if bits & bit == 0 {
                p.held[i] = None;
            } else if let Some((since, last)) = p.held[i]
                && now.duration_since(since) >= REPEAT_AFTER
                && now.duration_since(last) >= REPEAT_EVERY
            {
                p.held[i] = Some((since, now));
                navs.push(nav);
            }
        }
        if pressed & A != 0 {
            navs.push(Nav::Ok);
        }
        if pressed & B != 0 {
            navs.push(Nav::Back);
        }
    } else {
        p.held = [None; 4];
    }
    if !navs.is_empty() {
        let open = with_menu(|m| {
            for nav in navs {
                m.press(nav);
            }
            m.open
        });
        if !open {
            p.swallow = bits & OURS;
        }
    }
    if is_open() { OURS | p.swallow } else { p.swallow }
}

// ---- Keys kept from the game ----------------------------------------------------------------------------
/// The menu's keys: the one that opens it, then VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE, VK_BACK.
static TOGGLE_KEY: AtomicI32 = AtomicI32::new(0x24);
const KEYS: [(i32, Nav); 7] =
    [(0x26, Nav::Up), (0x28, Nav::Down), (0x25, Nav::Left), (0x27, Nav::Right), (0x0D, Nav::Ok), (0x1B, Nav::Back), (0x08, Nav::Back)];
/// Menu keys still held since it was open (bit i: `KEYS[i]`).
static KEYS_HELD: AtomicU32 = AtomicU32::new(0);

/// Whether larp must read this key as up: the menu's key always, the others while the menu is open or
/// since, while still held.
pub fn hides_key(vk: i32) -> bool {
    if vk == TOGGLE_KEY.load(Relaxed) {
        return true;
    }
    KEYS.iter().position(|&(k, _)| k == vk).is_some_and(|i| is_open() || KEYS_HELD.load(Relaxed) & (1 << i) != 0)
}

// ---- The keyboard, and the files ------------------------------------------------------------------------
/// Polls the keyboard while the game's window is in front, and writes what changed.
pub fn start() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let toggle = std::env::var("MANUAL6_MENU_KEY")
        .or_else(|_| std::env::var("MANUAL6_DRIVE_KEY"))
        .ok()
        .and_then(|v| {
            let v = v.trim().to_owned();
            v.strip_prefix("0x").map_or_else(|| v.parse().ok(), |h| i32::from_str_radix(h, 16).ok())
        })
        .unwrap_or(0x24);
    TOGGLE_KEY.store(toggle, Relaxed);
    // menu.ini's settings for the mod (traction control) from the start, before the menu is ever opened.
    with_menu(|m| tracing::info!(level = m.tc_level(), "manual6: traction control"));
    tracing::info!(key = format_args!("{toggle:#x}"), "manual6: menu key (and R1 + Left on the pad)");
    let keys = KEYS;
    let _ = std::thread::Builder::new().name("manual6-menu".into()).spawn(move || {
        with_menu(|m| m.write_state());
        let mut was_toggle = false;
        let mut height_line = String::new();
        let mut held: [Option<(Instant, Instant)>; 7] = [None; 7];
        loop {
            std::thread::sleep(Duration::from_millis(30));
            #[cfg(feature = "garage-test")]
            manual_gearbox::garage::install();
            // The garage menu's hooks (they learn from the first real visit).
            #[cfg(not(feature = "garage-test"))]
            manual_gearbox::shop::install();
            // Every style's options in any garage, and the drift setup.
            manual_gearbox::kits::install();
            // Nothing to pay in a garage (when its switch is on).
            manual_gearbox::free::install();
            // A livery of the user's over the car's own paint.
            manual_gearbox::livery::install();
            // Ride height from the garage's list.
            manual_gearbox::susp::install();
            let now = Instant::now();
            // SAFETY: plain queries.
            let front = unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
                pid == std::process::id()
            };
            // Our own import: larp's is ours (`key_state` in lib.rs) and reads these keys as up.
            let raw = |k: i32| unsafe { GetAsyncKeyState(k) } as u16 & 0x8000 != 0;
            let down = |k: i32| front && raw(k);
            // While open, the keys held now stay hidden after it closes, until let go.
            let held_now = keys.iter().enumerate().filter(|&(_, &(k, _))| raw(k)).fold(0u32, |all, (i, _)| all | 1 << i);
            if is_open() {
                KEYS_HELD.store(held_now, Relaxed);
            } else {
                KEYS_HELD.fetch_and(held_now, Relaxed);
            }
            // The ride height's entries in the garage: up, down, Enter or Shift (set), and the keys that leave them.
            if !is_open() {
                manual_gearbox::susp::keys(down(0x26), down(0x28), down(0x0D) || down(0x10), down(0x52) || down(0x1B) || down(0x08));
            }
            let height = manual_gearbox::susp::state_line();
            if height != height_line {
                let path = crate::root().join("logs").join("manual6-height.txt");
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, &height).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                    height_line = height;
                }
            }
            let mut navs = Vec::new();
            let t = down(toggle);
            if t && !was_toggle {
                navs.push(Nav::Toggle);
            }
            was_toggle = t;
            for (i, &(k, nav)) in keys.iter().enumerate() {
                if !down(k) {
                    held[i] = None;
                    continue;
                }
                let repeats = matches!(nav, Nav::Up | Nav::Down | Nav::Left | Nav::Right);
                match held[i] {
                    None => {
                        held[i] = Some((now, now));
                        navs.push(nav);
                    }
                    Some((since, last)) if repeats && now.duration_since(since) >= REPEAT_AFTER && now.duration_since(last) >= REPEAT_EVERY => {
                        held[i] = Some((since, now));
                        navs.push(nav);
                    }
                    Some(_) => {}
                }
            }
            with_menu(|m| {
                for nav in navs {
                    m.press(nav);
                }
                if m.gauge_dirty {
                    m.gauge_dirty = false;
                    m.gauge.save();
                }
                if m.look_dirty {
                    m.look_dirty = false;
                    m.look.save();
                }
                // While open, the car's layout and the gearbox may change from elsewhere: kept fresh.
                if m.state_dirty || m.open {
                    m.state_dirty = false;
                    m.write_state();
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that open and close a menu share its flag (OPEN): one at a time.
    fn turn() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn gauge(text: &str) -> Ini {
        Ini { name: "gauge.ini", lines: text.lines().map(str::to_owned).collect() }
    }

    fn menu(open: bool, page: Page, g: &str) -> Menu {
        let mut m = Menu::with(gauge(g), Ini { name: "menu.ini", lines: vec!["lang=ar".into()] });
        (m.open, m.page, m.state_dirty) = (open, page, false);
        m
    }

    #[test]
    fn gauge_ini_keeps_what_it_does_not_know() {
        let _turn = turn();
        let mut g = gauge("; a comment\nstyle=round\nx=0.3\ny=0.4\nsize=1.2\nopacity=0.7");
        assert_eq!(g.pick("style", &STYLES, 0), 1);
        assert_eq!(g.percent("size", SIZE, 100), 120);
        assert_eq!(g.percent("opacity", OPACITY, 100), 70);
        assert_eq!(g.place(), None, "an old file with a dragged place");
        g.set("place", "tl");
        g.set("style", "sport");
        assert_eq!(g.lines, ["; a comment", "style=sport", "x=0.3", "y=0.4", "size=1.2", "opacity=0.7", "place=tl"]);
        assert_eq!(g.place(), Some(3));
        assert_eq!(gauge("x=-1\ny=-1").place(), Some(0));
    }

    #[test]
    fn rows_change_and_stop_at_their_ends() {
        let _turn = turn();
        let mut m = menu(true, Page::Gauge, "size=1.5\nopacity=0.3\nstyle=minimal");
        m.change(Row::Size, 1, false);
        m.change(Row::Size, 1, false);
        assert_eq!(m.gauge.get("size"), Some("1.6"));
        m.change(Row::Size, 1, true);
        assert_eq!(m.gauge.get("size"), Some("0.5"), "Enter starts again past the end");
        m.change(Row::Opacity, -1, false);
        assert_eq!(m.gauge.get("opacity"), Some("0.3"));
        m.change(Row::Style, 1, false);
        assert_eq!(m.gauge.get("style"), Some("dual"));
        m.change(Row::Show, 1, true);
        assert_eq!(m.gauge.get("show"), Some("0"));
        m.change(Row::GaugeX, 1, false);
        m.change(Row::GaugeY, -1, false);
        assert_eq!((m.gauge.get("dx"), m.gauge.get("dy")), (Some("1"), Some("-1")));
        m.change(Row::Place, -1, false);
        assert_eq!(m.gauge.get("place"), Some("tc"));
        assert_eq!(m.gauge.get("dx"), Some("0"), "a new place starts without moves");
        for _ in 0..200 {
            m.change(Row::GaugeY, 1, false);
        }
        assert_eq!(m.gauge.get("dy"), Some("80"));
        assert!(m.gauge_dirty);
    }

    #[test]
    fn r1_and_left_open_and_close_and_keep_their_buttons() {
        let _turn = turn();
        // Another test may have left the shared flag open (its menu's press sets it).
        OPEN.store(false, Relaxed);
        *MENU.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(pad(RB, at(0)), 0, "R1 alone reaches the game");
        assert_eq!(pad(RB | LEFT, at(10)) & (RB | LEFT), RB | LEFT, "the combo opens it");
        assert!(is_open());
        // Left still held: no change before it is let go, even past the repeat.
        assert_eq!(pad(RB | LEFT, at(900)) & UP, UP, "the D-pad is hidden while open");
        assert_eq!(with_menu(|m| m.sel), 0);
        pad(0, at(950));
        pad(DOWN, at(1000));
        assert_eq!(with_menu(|m| m.sel), 1);
        pad(0, at(1050));
        assert_eq!(pad(B, at(1100)), B, "B closes, and is kept from the game");
        assert!(!is_open());
        assert_eq!(pad(B, at(1150)), B, "still held");
        assert_eq!(pad(0, at(1200)), 0);
        assert_eq!(pad(UP, at(1250)), 0, "closed: the D-pad is the game's");
        assert!(hides_key(0x24) && !hides_key(0x26));
    }

    #[test]
    fn the_cars_own_layout_is_not_offered() {
        let _turn = turn();
        use drive::{ALL, FRONT, REAR, STOCK, step};
        assert_eq!(step(STOCK, 1, REAR), ALL);
        assert_eq!(step(ALL, 1, REAR), FRONT);
        assert_eq!(step(FRONT, 1, REAR), STOCK);
        assert_eq!(step(STOCK, -1, FRONT), REAR);
        assert_eq!(step(REAR, 1, REAR), ALL, "the car's own, asked before, counts as stock");
        assert_eq!(step(FRONT, 1, STOCK), STOCK, "a car not seen yet: all four");
    }

    #[test]
    fn the_selection_wraps_and_the_gauge_has_its_page() {
        let _turn = turn();
        let mut m = menu(false, Page::Main, "");
        m.press(Nav::Down);
        assert_eq!(m.sel, 0, "closed: nothing moves");
        m.press(Nav::Toggle);
        m.press(Nav::Up);
        assert_eq!(m.sel, MAIN.len() - 1);
        assert_eq!(MAIN[m.sel], Row::MenuLang, "the language is the last row of the main page");
        m.press(Nav::Ok);
        assert_eq!(m.lang(), "en");
        m.press(Nav::Left);
        assert_eq!(m.lang(), "ar");
        m.press(Nav::Up);
        assert_eq!(MAIN[m.sel], Row::Menu);
        m.press(Nav::Up);
        assert_eq!(MAIN[m.sel], Row::Gauge);
        m.press(Nav::Left);
        assert_eq!(m.page, Page::Main, "Left does not open it");
        m.press(Nav::Ok);
        assert!(m.page == Page::Gauge && m.sel == 0);
        m.press(Nav::Up);
        assert_eq!(m.sel, GAUGE.len() - 1);
        m.press(Nav::Back);
        assert!(m.open && m.page == Page::Main, "Back from the gauge's page: the main one");
        assert_eq!(MAIN[m.sel], Row::Gauge);
        m.press(Nav::Back);
        assert!(!m.open);
        m.page = Page::Gauge;
        m.press(Nav::Toggle);
        assert!(m.open && m.page == Page::Main, "opens on the main page");
        // The menu's page: size, place, moves.
        m.press(Nav::Up);
        m.press(Nav::Up);
        assert_eq!(MAIN[m.sel], Row::Menu);
        m.press(Nav::Right);
        assert_eq!(m.page, Page::Menu);
        m.press(Nav::Right);
        assert_eq!(m.look.get("size"), Some("1.1"));
        m.press(Nav::Down);
        m.press(Nav::Left);
        assert_eq!(m.look.get("place"), Some("right"));
        m.press(Nav::Down);
        m.press(Nav::Left);
        m.press(Nav::Left);
        assert_eq!(m.look.get("dx"), Some("-2"));
        m.press(Nav::Down);
        m.press(Nav::Right);
        assert_eq!(m.look.get("dy"), Some("1"));
        m.press(Nav::Ok);
        assert_eq!(m.look.get("dy"), Some("0"), "Enter / A: back to 0");
        assert!(m.look_dirty && !m.gauge_dirty);
        m.press(Nav::Back);
        assert_eq!(MAIN[m.sel], Row::Menu);
    }
}
