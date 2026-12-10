//! Performance figures of the player's car, from its body's velocity (the real speed, see `body_speed`):
//! the time from a standstill to 100 km/h and to 60 mph (the last run and the best), the top speed, and
//! the G force (horizontal acceleration, smoothed) with its peak. Kept until reset from the menu; written
//! for the display to `Larp\logs\manual6-perf.txt` by the HUD thread.

use std::sync::Mutex;

/// Below this the car stands (km/h): a run starts when it moves off.
const STANDING: f32 = 0.3;
/// 100 km/h, and 60 mph in km/h.
const KMH_100: f32 = 100.0;
const MPH_60: f32 = 96.56064;
/// A run is given up when the car slows this much below its run's best (km/h), or takes longer than this.
const GIVE_UP_DROP: f32 = 5.0;
const GIVE_UP_AFTER: f64 = 60.0;
/// The G force's smoothing (seconds) and the standard gravity.
const G_SMOOTH: f64 = 0.15;
const GRAVITY: f64 = 9.80665;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    /// The run going on now: seconds since it started (None: no run).
    pub live: Option<f64>,
    pub last_100: Option<f64>,
    pub best_100: Option<f64>,
    pub last_60: Option<f64>,
    pub best_60: Option<f64>,
    /// km/h.
    pub top: f32,
    pub g: f32,
    pub g_peak: f32,
}

#[derive(Default)]
struct State {
    fig: Figures,
    /// Standing still at the last sample, and when that was: the run starts from there when it moves off.
    armed: bool,
    stood_at: f64,
    /// The run: when it started, its best speed, the times it already has.
    start: Option<f64>,
    run_best: f32,
    got_100: bool,
    got_60: bool,
    /// The last sample (time, velocity) for the G force, and the car it was of.
    last: Option<(f64, [f32; 3])>,
    car: u64,
    g_smooth: f64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(State::default))
}

impl State {
    fn sample(&mut self, car: u64, t: f64, v: [f32; 3]) {
        if car != self.car {
            // Another car: its run starts afresh (the records stay).
            self.car = car;
            self.start = None;
            self.armed = false;
            self.last = None;
            self.g_smooth = 0.0;
        }
        let kmh = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * 3.6;
        if !kmh.is_finite() {
            return;
        }
        self.fig.top = self.fig.top.max(kmh);

        // G: the horizontal velocity's change (x, y; z is up), smoothed. A gap (pause, loading) starts it again.
        if let Some((t0, v0)) = self.last
            && t > t0
            && t - t0 < 0.25
        {
            let dt = t - t0;
            let (ax, ay) = (f64::from(v[0] - v0[0]) / dt, f64::from(v[1] - v0[1]) / dt);
            let g = ((ax * ax + ay * ay).sqrt() / GRAVITY).min(5.0);
            self.g_smooth += (g - self.g_smooth) * (1.0 - (-dt / G_SMOOTH).exp());
            self.fig.g = self.g_smooth as f32;
            self.fig.g_peak = self.fig.g_peak.max(self.fig.g);
        } else if self.last.is_some_and(|(t0, _)| t - t0 >= 0.25) {
            self.g_smooth = 0.0;
            self.fig.g = 0.0;
        }
        self.last = Some((t, v));

        // The run: from standing to 100 km/h (60 mph on the way).
        if kmh < STANDING {
            self.armed = true;
            self.stood_at = t;
            self.start = None;
            self.fig.live = None;
            return;
        }
        if self.armed && self.start.is_none() {
            tracing::info!("manual6: performance run started");
            self.armed = false;
            self.start = Some(self.stood_at);
            self.run_best = kmh;
            self.got_100 = false;
            self.got_60 = false;
        }
        let Some(start) = self.start else { return };
        let took = t - start;
        self.run_best = self.run_best.max(kmh);
        if took > GIVE_UP_AFTER || kmh < self.run_best - GIVE_UP_DROP {
            tracing::info!(after = took, best_kmh = self.run_best, "manual6: performance run given up");
            self.start = None;
            self.fig.live = None;
            return;
        }
        self.fig.live = Some(took);
        if !self.got_60 && kmh >= MPH_60 {
            self.got_60 = true;
            self.fig.last_60 = Some(took);
            self.fig.best_60 = Some(self.fig.best_60.map_or(took, |b| b.min(took)));
        }
        if !self.got_100 && kmh >= KMH_100 {
            self.got_100 = true;
            self.fig.last_100 = Some(took);
            self.fig.best_100 = Some(self.fig.best_100.map_or(took, |b| b.min(took)));
        }
        if self.got_60 && self.got_100 {
            tracing::info!(
                to_100 = self.fig.last_100,
                to_60_mph = self.fig.last_60,
                best_100 = self.fig.best_100,
                top_kmh = self.fig.top,
                g_peak = self.fig.g_peak,
                "manual6: performance run"
            );
            self.start = None;
            self.fig.live = None;
        }
    }
}

/// One reading of the player's car (`car`: its body, to tell cars apart; `t` seconds; velocity m/s).
pub fn sample(car: u64, t: f64, v: [f32; 3]) {
    with(|s| s.sample(car, t, v));
}

/// Clears the records (the menu).
pub fn reset() {
    with(|s| {
        s.fig = Figures::default();
        s.start = None;
        s.armed = false;
    });
}

pub fn figures() -> Figures {
    with(|s| s.fig)
}

/// The display's file: `key=value` lines, times in seconds (-1: none), speed in km/h.
pub fn text() -> String {
    let f = figures();
    let t = |v: Option<f64>| v.map_or("-1".to_owned(), |v| format!("{v:.2}"));
    format!(
        "live={}\r\nlast100={}\r\nbest100={}\r\nlast60={}\r\nbest60={}\r\ntop={:.0}\r\ng={:.2}\r\ngpeak={:.2}\r\n",
        t(f.live),
        t(f.last_100),
        t(f.best_100),
        t(f.last_60),
        t(f.best_60),
        f.top,
        f.g,
        f.g_peak
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straight along x at `kmh`.
    fn along(kmh: f32) -> [f32; 3] {
        [kmh / 3.6, 0.0, 0.0]
    }

    #[test]
    fn a_run_from_standing_times_60_mph_and_100() {
        let mut s = State::default();
        s.sample(1, 0.0, along(0.0));
        // 10 km/h a second: 1 m/s² ≈ 0.28 g.
        let mut t = 0.0;
        while t <= 12.0 {
            s.sample(1, 1.0 + t, along(10.0 * t as f32));
            t += 0.01;
        }
        let f = s.fig;
        assert!((f.last_60.unwrap() - 9.66).abs() < 0.05, "{f:?}");
        assert!((f.last_100.unwrap() - 10.0).abs() < 0.05, "{f:?}");
        assert_eq!(f.best_100, f.last_100);
        assert_eq!(f.live, None, "done");
        assert!(f.top > 119.0);
        assert!((f.g - 0.283).abs() < 0.01, "{f:?}");
    }

    #[test]
    fn rolling_starts_and_slowing_down_do_not_count() {
        let mut s = State::default();
        // Already moving when first seen: no run.
        for i in 0..2000 {
            s.sample(1, f64::from(i) * 0.01, along(30.0 + i as f32 * 0.1));
        }
        assert_eq!(s.fig.last_100, None);
        // From standing, then braking before 100: given up.
        s.sample(1, 30.0, along(0.0));
        for i in 0..300 {
            s.sample(1, 30.01 + f64::from(i) * 0.01, along(i as f32 * 0.2));
        }
        assert!(s.fig.live.is_some());
        s.sample(1, 33.1, along(40.0));
        assert_eq!(s.fig.live, None);
        assert_eq!(s.fig.last_100, None);
    }

    #[test]
    fn the_best_stays_and_reset_clears() {
        let mut s = State::default();
        for (run, rate) in [(0.0, 20.0_f32), (100.0, 10.0)] {
            s.sample(1, run, along(0.0));
            for i in 0..1300 {
                s.sample(1, run + 0.01 + f64::from(i) * 0.01, along(rate * i as f32 * 0.01));
            }
        }
        let f = s.fig;
        assert!((f.best_100.unwrap() - 5.0).abs() < 0.03 && (f.last_100.unwrap() - 10.0).abs() < 0.05, "{f:?}");
        *STATE.lock().unwrap() = Some(s);
        reset();
        assert_eq!(figures(), Figures::default());
        assert!(text().starts_with("live=-1\r\nlast100=-1"));
    }
}
