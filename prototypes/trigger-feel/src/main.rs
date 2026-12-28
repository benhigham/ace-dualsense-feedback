//! PROTOTYPE, throwaway. Answers issue #9: what should the brake and throttle triggers feel like?
//! Extended for issue #15: what trigger events feel like without the unofficial mode 0x01, and
//! what the controller reports back about it (the **Probe** source). Extended for issue #18: what
//! the rev limiter feels like on the throttle trigger.
//!
//! Run `trigger-feel.exe`. It opens a page at http://127.0.0.1:8737 to tune the feel while you hold
//! the controller. `--sim` fakes a controller, so the page can be tried with no hardware (and on Linux).
//! Extended for issue #101: blind trials of the trigger effects.
//! `--port N` serves the page on another port.
//! Only `feel.rs` is meant to outlive this prototype.

mod feel;
mod report;
#[cfg(windows)]
mod win;

use feel::{Coincide, Curve, Event, Feel, Params, Steps, Style, Telemetry, WeightMode};
use report::{Input, OFF, Out, TAG, TAG_MASK};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const PRESETS_FILE: &str = "trigger-feel-presets.json";
const TRIAL_FILE: &str = "trigger-feel-trial-2.json";
const PAGE: &str = include_str!("page.html");

pub trait Controller: Send {
    /// Blocks until the next input report, about every 4 ms.
    fn read(&mut self) -> Result<Input, String>;
    fn write(&mut self, out: &Out) -> Result<(), String>;
}

// ---------- Settings ----------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Source {
    /// No game: pressing the triggers far enough makes the events happen.
    Bench,
    /// ACE's telemetry.
    Live,
    /// Issue #15: raw trigger modes, to see what the controller reports back.
    Probe,
}

/// Modes the probe can send. Never 0xFC-0xFE: they corrupt the trigger state until a reset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Raw {
    /// Official Off, 0x05.
    Off,
    /// 0x00, which pydualsense sends as Off.
    Zero,
    /// Official feedback 0x21, the same strength in every zone.
    Weight,
    /// Unofficial 0x01 from the top of the travel.
    Force,
    /// 0x01 switching between full and a fifth of the strength, at the probe rate.
    ForcePulse,
    /// 0x07, a mode no source lists, with all parameters 0. What a dropped 0x01 might look like.
    Unknown7,
    /// Official vibration 0x26 at 20 Hz.
    Vibrate,
}

impl Raw {
    fn name(self) -> &'static str {
        match self {
            Raw::Off => "off",
            Raw::Zero => "zero mode",
            Raw::Weight => "held weight",
            Raw::Force => "force mode",
            Raw::ForcePulse => "force mode pulsing",
            Raw::Unknown7 => "unknown mode seven",
            Raw::Vibrate => "vibration",
        }
    }
    fn effect(self, strength: f32, phase: f32) -> [u8; 11] {
        let s8 = ((strength * 8.0).round() as u8).clamp(1, 8);
        let s255 = (strength * 255.0).round() as u8;
        match self {
            Raw::Off => OFF,
            Raw::Zero => [0; 11],
            Raw::Weight => report::weight([s8; 10]),
            Raw::Force => report::simple_feedback(s255),
            Raw::ForcePulse => report::simple_feedback(if phase < 0.4 { s255 } else { s255 / 5 }),
            Raw::Unknown7 => [0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            Raw::Vibrate => report::vibrate([s8; 10], 20),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Probe {
    left: Raw,
    right: Raw,
    strength: f32,
    hz: f32,
}

impl Default for Probe {
    fn default() -> Self {
        Probe { left: Raw::Off, right: Raw::Off, strength: 0.6, hz: 8.0 }
    }
}

/// The scripted readback sequence: each step goes to both triggers. Covers every transition the
/// startup check needs: into and out of 0x01, and an unknown mode after each kind of effect.
const SEQUENCE: [Raw; 17] = [
    Raw::Off,
    Raw::Weight,
    Raw::Force,
    Raw::ForcePulse,
    Raw::Weight,
    Raw::Unknown7,
    Raw::Off,
    Raw::Unknown7,
    Raw::Force,
    Raw::Unknown7,
    Raw::Vibrate,
    Raw::Force,
    Raw::Zero,
    Raw::Weight,
    Raw::Zero,
    Raw::Unknown7,
    Raw::Off,
];
const STEP: Duration = Duration::from_millis(2500);

/// Made-up telemetry for the desk. Each event happens once its trigger passes `*_at` (0 to 1).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Bench {
    speed: f32,
    abs: bool,
    abs_at: f32,
    lock: bool,
    lock_at: f32,
    tc: bool,
    tc_at: f32,
    spin: bool,
    spin_at: f32,
    /// Issue #18: past `limiter_at`, the engine climbs at `climb` rpm a second into the limiter,
    /// then bounces off it `bounce_hz` times a second, as ACE's engines do.
    limiter: bool,
    limiter_at: f32,
    max_rpm: f32,
    climb: f32,
    bounce_hz: f32,
    electric: bool,
}

impl Default for Bench {
    fn default() -> Self {
        Bench {
            speed: 120.0,
            abs: true,
            // Issue #101: early enough for every event to be at full strength at 60% of the travel.
            abs_at: 0.4,
            lock: false,
            lock_at: 0.3,
            tc: false,
            tc_at: 0.4,
            spin: false,
            spin_at: 0.25,
            limiter: false,
            limiter_at: 0.9,
            max_rpm: 7000.0,
            climb: 2500.0,
            bounce_hz: 16.0,
            electric: false,
        }
    }
}

/// Issue #18: the bench's engine. Its rpm follows the throttle, and past the limiter point climbs
/// into the limiter and bounces off it.
#[derive(Default)]
struct Engine {
    rpm: f32,
    bouncing: bool,
    phase: f32,
}

impl Engine {
    fn step(&mut self, b: &Bench, r2: f32, dt: f32) {
        let max = b.max_rpm.max(1000.0);
        if b.limiter && r2 >= b.limiter_at {
            if self.bouncing {
                // From the recordings: up to about 20 over the redline, cut, down to 100 under.
                self.phase = (self.phase + dt * b.bounce_hz.max(1.0)).fract();
                self.rpm = max + 20.0 - 120.0 * self.phase;
            } else {
                self.rpm += b.climb.max(100.0) * dt;
                if self.rpm >= max + 20.0 {
                    (self.bouncing, self.phase) = (true, 0.0);
                }
            }
        } else {
            self.bouncing = false;
            let base = feel::lerp(2500.0, max - 800.0, r2);
            let fall = 4000.0 * dt;
            self.rpm = if self.rpm > base { (self.rpm - fall).max(base) } else { base };
        }
    }
}

impl Bench {
    fn telemetry(&self, l2: f32, r2: f32, engine: &Engine) -> Telemetry {
        let past = |on: bool, pos: f32, at: f32, over: f32| if on { feel::ramp(pos, at, (at + over).min(1.0)) } else { 0.0 };
        // ABS holds slip near -0.12. A lock takes slip to -1 over the next 15% of travel.
        let abs = self.abs && l2 >= self.abs_at;
        let lock = past(self.lock, l2, self.lock_at, 0.15);
        let braking = if lock > 0.0 { -feel::lerp(0.12, 1.0, lock) } else if abs { -0.12 } else { -0.03 * l2 };
        // TC holds slip near 0.1. Wheelspin climbs to 0.8 over the next 25% of travel.
        let tc = self.tc && r2 >= self.tc_at;
        let spin = past(self.spin, r2, self.spin_at, 0.25);
        let driving = if spin > 0.0 { feel::lerp(0.1, 0.8, spin) } else if tc { 0.1 } else { 0.03 * r2 };
        let slip = if l2 > 0.02 { braking } else { driving };
        Telemetry {
            speed: self.speed,
            gas: r2,
            brake: l2,
            slip: [slip; 4],
            abs,
            tc,
            rpm: engine.rpm,
            max_rpm: self.max_rpm,
            electric: self.electric,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    source: Source,
    bench: Bench,
    params: Params,
    /// Triggers off, for comparing with no feedback at all.
    release: bool,
    #[serde(default)]
    probe: Probe,
    /// Presets the mute button cycles through. Empty: all of them.
    #[serde(default)]
    cycle: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Preset {
    name: String,
    params: Params,
}

fn ev(style: Style, hz: f32, peak: f32, peak_end: f32, drop: f32, duty: f32, attack: f32, release: f32, hold: f32) -> Event {
    Event { style, hz, peak, peak_end, drop, duty, attack_ms: attack, release_ms: release, hold_ms: hold, ..Event::default() }
}

/// Issue #15: the chosen preset, with every event made by official modes only. Rates, fades and
/// thresholds stay as chosen in issue #9, so only how the beat is made changes.
fn fallback(style: Style, f: impl Fn(&mut Event)) -> Params {
    let mut p = Params::default();
    for e in [&mut p.abs, &mut p.lock, &mut p.tc, &mut p.spin, &mut p.limiter] {
        e.style = style;
        f(e);
    }
    p
}

const REFERENCE: &str = "Held weight, pulsed events";

/// Issue #18: the chosen preset, with only the limiter changed.
fn limiter(f: impl Fn(&mut Event)) -> Params {
    let mut p = Params { steps: Steps::Fine, ..Params::default() };
    f(&mut p.limiter);
    p
}

fn limiter_presets() -> Vec<Preset> {
    vec![
        Preset { name: "Limiter: pulse 28 Hz".into(), params: limiter(|_| {}) },
        Preset { name: "Limiter: slow pulse 10 Hz".into(), params: limiter(|e| (e.hz, e.peak, e.drop, e.duty) = (10.0, 0.85, 0.85, 0.35)) },
        Preset { name: "Limiter: follows the engine cut".into(), params: limiter(|e| e.style = Style::Cut) },
        Preset {
            name: "Limiter: bursts on the engine cut".into(),
            params: limiter(|e| (e.style, e.gap_ms, e.burst_hz, e.peak) = (Style::CutBurst, 15.0, 60.0, 1.0)),
        },
        Preset { name: "Limiter fallback: vibration".into(), params: limiter(|e| (e.style, e.peak, e.peak_end) = (Style::Vibrate, 0.9, 0.9)) },
        Preset {
            name: "Limiter fallback: bursts".into(),
            params: limiter(|e| (e.style, e.gap_ms, e.burst_hz, e.peak) = (Style::BurstGap, 20.0, 60.0, 1.0)),
        },
    ]
}

/// Issue #101: one blind trial. The page only shows its versions' letters until they're revealed.
#[derive(Serialize)]
struct Trial {
    /// What its presets' names start with, which the voice says.
    name: &'static str,
    title: &'static str,
    /// The events to try, by their names in `Params`.
    events: &'static [&'static str],
    /// The two places in the travel to judge.
    places: [&'static str; 2],
    /// What each letter really is.
    key: Vec<String>,
}

type Versions = Vec<(&'static str, Params)>;

/// Balanced, with the limiter that issue #18 chose.
fn standard() -> Params {
    let mut p = Params { steps: Steps::Fine, ..Params::default() };
    p.limiter.style = Style::Cut;
    p
}

fn events(p: &mut Params) -> [&mut Event; 5] {
    [&mut p.abs, &mut p.lock, &mut p.tc, &mut p.spin, &mut p.limiter]
}

/// The first trial found that every effect has to let go as far as Standard does, and that a
/// quarter of the push is a good Subtle. This asks whether that's still so with Light resistance.
fn light_versions() -> Versions {
    let light = |change: fn(&mut Params)| {
        let mut p = standard();
        (p.brake.start, p.brake.before_wall, p.brake.end) = (0.20, 0.45, 0.65);
        (p.throttle.start, p.throttle.before_wall, p.throttle.end) = (0.10, 0.30, 0.40);
        change(&mut p);
        p
    };
    /// The Light preset's own pulse forces.
    fn light_forces(p: &mut Params) {
        for (e, force) in events(p).into_iter().zip([0.55, 0.60, 0.40, 0.45, 0.55]) {
            e.peak = force;
        }
    }
    vec![
        ("The Light preset as it is now: softer pushes, and lets go less", light(|p| {
            light_forces(p);
            for (e, drop) in events(p).into_iter().zip([0.60, 0.70, 0.45, 0.55, 0.60]) {
                e.drop = drop;
            }
        })),
        ("Standard's effects, unchanged", light(|_| {})),
        ("Subtle's effects, unchanged: a quarter of the push, and lets go as far as Standard", light(|p| {
            events(p).into_iter().for_each(|e| e.push = 0.25);
        })),
        ("The Light preset's pushes, but lets go as far as Standard", light(light_forces)),
        ("A quarter of the push, and lets go further than Standard", light(|p| {
            for e in events(p) {
                (e.push, e.drop) = (0.25, 1.0 - (1.0 - e.drop) * 0.5);
            }
        })),
    ]
}

/// Past about 88% of the brake's travel, the weight is above the catch force, so only the letting
/// go is left. This asks whether letting go further there keeps ABS and wheel lock clear.
fn top_versions() -> Versions {
    let top = |change: fn(&mut Event)| {
        let mut p = standard();
        change(&mut p.abs);
        change(&mut p.lock);
        p
    };
    vec![
        ("Standard: Balanced as it is", top(|_| {})),
        ("Lets go 92% at full press, rising from the wall", top(|e| e.drop_end = Some(0.92))),
        ("Lets go completely at full press, rising from the wall", top(|e| e.drop_end = Some(1.0))),
        ("Lets go 95% everywhere", top(|e| e.drop = 0.95)),
    ]
}

/// Which version each letter is, for each trial. It's shuffled on the first run and kept in a file,
/// so that nobody knows it beforehand and restarting doesn't change it.
fn trial_orders(sizes: &[usize]) -> Vec<Vec<usize>> {
    let fits = |orders: &Vec<Vec<usize>>| {
        orders.len() == sizes.len()
            && orders.iter().zip(sizes).all(|(o, &n)| o.len() == n && (0..n).all(|i| o.contains(&i)))
    };
    let saved = std::fs::read_to_string(TRIAL_FILE).ok().and_then(|s| serde_json::from_str(&s).ok());
    if let Some(orders) = saved.filter(fits) {
        return orders;
    }
    let mut seed = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos() as u64;
    let mut shuffled = |n: usize| {
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            order.swap(i, (seed >> 33) as usize % (i + 1));
        }
        order
    };
    let orders: Vec<_> = sizes.iter().map(|&n| shuffled(n)).collect();
    if let Err(e) = std::fs::write(TRIAL_FILE, serde_json::to_string(&orders).unwrap()) {
        println!("Couldn't save {TRIAL_FILE}, so the letters will change if you restart: {e}");
    }
    orders
}

/// The trials, and all of their versions as presets.
fn trials() -> (Vec<Trial>, Vec<Preset>) {
    let mut trials = [
        (Trial {
            name: "Light",
            title: "1. Light resistance",
            events: &["abs", "lock", "tc", "spin", "limiter"],
            places: ["Part-way (about 60%)", "Fully pressed"],
            key: vec![],
        }, light_versions()),
        (Trial {
            name: "Top",
            title: "2. Near full press",
            events: &["abs", "lock"],
            places: ["Nearly full (about 90%)", "Fully pressed"],
            key: vec![],
        }, top_versions()),
    ];
    let orders = trial_orders(&trials.each_ref().map(|(_, versions)| versions.len()));
    let mut presets = vec![];
    for ((trial, versions), order) in trials.iter_mut().zip(orders) {
        for (i, letter) in order.into_iter().zip('A'..) {
            let (what, params) = &versions[i];
            presets.push(Preset { name: format!("{} {letter}", trial.name), params: params.clone() });
            trial.key.push(format!("{letter} = {what}"));
        }
    }
    (trials.into_iter().map(|(trial, _)| trial).collect(), presets)
}

fn fallback_presets() -> Vec<Preset> {
    let vib = fallback(Style::Vibrate, |e| (e.peak, e.peak_end) = (0.9, 0.9));
    let mut grips = vib.clone();
    grips.abs = ev(Style::Grips, 16.0, 0.5, 0.5, 0.0, 0.4, 30.0, 100.0, 0.0);
    vec![
        Preset { name: "Fallback: vibration".into(), params: vib },
        Preset { name: "Fallback: gaps of off".into(), params: fallback(Style::OffGap, |e| e.gap_ms = 15.0) },
        Preset {
            name: "Fallback: vibration bursts".into(),
            params: fallback(Style::BurstGap, |e| (e.gap_ms, e.burst_hz, e.peak) = (20.0, 60.0, 1.0)),
        },
        Preset { name: "Fallback: power pulses".into(), params: fallback(Style::PowerPulse, |e| (e.drop, e.duty) = (0.8, 0.5)) },
        Preset { name: "Fallback: ABS in the grips".into(), params: grips },
    ]
}

/// Starting points for the comparisons the ticket asks for. Numbers from the existing-apps research.
fn builtin_presets() -> Vec<Preset> {
    let a = Params { steps: Steps::Fine, ..Params::default() };
    let acc = Params {
        coincide: Coincide::Priority,
        brake: Curve { start: 0.375, before_wall: 0.875, wall_at: 0.78, end: 1.0, strength: 1.0 },
        throttle: Curve { start: 0.25, before_wall: 0.5, wall_at: 0.78, end: 0.625, strength: 1.0 },
        abs: ev(Style::Vibrate, 15.0, 0.3, 1.0, 0.0, 0.5, 32.0, 105.0, 0.0),
        lock: ev(Style::Vibrate, 8.0, 0.25, 0.75, 0.0, 0.5, 50.0, 135.0, 0.0),
        tc: ev(Style::Vibrate, 40.0, 0.125, 0.5, 0.0, 0.5, 10.0, 50.0, 100.0),
        spin: ev(Style::Vibrate, 7.0, 0.25, 0.625, 0.0, 0.5, 18.0, 100.0, 0.0),
        ..Params::default()
    };
    let assist = Params {
        weight_mode: WeightMode::Follow,
        steps: Steps::Fine,
        coincide: Coincide::Priority,
        brake: Curve { start: 0.0, before_wall: 0.38, wall_at: 0.88, end: 0.78, strength: 1.0 },
        throttle: Curve { start: 0.0, before_wall: 0.13, wall_at: 0.88, end: 0.19, strength: 1.0 },
        abs: ev(Style::Pulse, 16.0, 0.63, 0.63, 0.92, 0.38, 30.0, 100.0, 0.0),
        lock: ev(Style::Pulse, 16.0, 0.63, 0.63, 0.92, 0.38, 30.0, 100.0, 0.0),
        tc: ev(Style::Pulse, 20.0, 0.56, 0.56, 0.9, 0.4, 18.0, 100.0, 100.0),
        spin: ev(Style::Pulse, 20.0, 0.56, 0.56, 0.9, 0.4, 18.0, 100.0, 0.0),
        ..Params::default()
    };
    let grips = Params {
        abs: ev(Style::Grips, 0.0, 0.35, 0.35, 0.0, 0.5, 30.0, 100.0, 0.0),
        tc: ev(Style::Grips, 0.0, 0.25, 0.25, 0.0, 0.5, 10.0, 60.0, 100.0),
        ..Params::default()
    };
    vec![
        Preset { name: REFERENCE.into(), params: a },
        Preset { name: "Like the ACC app".into(), params: acc },
        Preset { name: "Like Gamepad Assist".into(), params: assist },
        Preset { name: "Weight with grip buzz".into(), params: grips },
    ]
    .into_iter()
    .chain(fallback_presets())
    .chain(limiter_presets())
    .collect()
}

// ---------- Shared state ----------

#[derive(Clone, Default, Serialize)]
struct View {
    controller: String,
    telemetry: String,
    l2: f32,
    r2: f32,
    tele: Telemetry,
    out: feel::Out,
    writes_per_s: u32,
    /// What the controller says its triggers are doing, from input byte 48.
    active: String,
    /// Input bytes 43 (L2) and 42 (R2), 48, decoded.
    readback: Readback,
    /// Peak-to-peak trigger movement over the last half second, 0-255: L2, R2.
    wobble: (u8, u8),
    /// Changes in what the controller reports, newest last.
    log: Vec<String>,
    /// The readback sequence: the step running (or None), and a line per finished step.
    sequence_step: Option<usize>,
    sequence: Vec<String>,
    other_writers: u32,
    preset: String,
    changed: bool,
    /// Bumped when settings change from outside the page (a preset loaded, mute pressed).
    version: u64,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
struct Readback {
    /// Active effect, byte 48: 0 off, 1 feedback, 2 weapon, 3 vibration.
    effect_l: u8,
    effect_r: u8,
    /// Trigger status, high nibble of bytes 43 and 42.
    status_l: u8,
    status_r: u8,
    /// Stop location, low nibble: the zone the trigger is in.
    stop_l: u8,
    stop_r: u8,
}

impl Readback {
    fn of(i: &Input) -> Self {
        Readback {
            effect_l: i.effect >> 4,
            effect_r: i.effect & 15,
            status_l: i.status_l >> 4,
            status_r: i.status_r >> 4,
            stop_l: i.status_l & 15,
            stop_r: i.status_r & 15,
        }
    }
    /// The part that says what the effect is doing, not where the trigger is.
    fn state(&self) -> String {
        format!("effect L{} R{}, status L{} R{}", self.effect_l, self.effect_r, self.status_l, self.status_r)
    }
}

struct App {
    sim: bool,
    /// When the readback sequence started, or None.
    sequence: Mutex<Option<Instant>>,
    settings: Mutex<Settings>,
    presets: Mutex<Vec<Preset>>,
    trials: Vec<Trial>,
    preset: Mutex<(String, bool)>, // name, changed since loaded
    version: AtomicU64,
    view: Mutex<View>,
    voice: Mutex<Option<std::sync::mpsc::Sender<String>>>,
}

static APP: OnceLock<App> = OnceLock::new();
fn app() -> &'static App {
    APP.get().unwrap()
}

fn say(text: &str) {
    println!("{text}");
    if let Some(v) = app().voice.lock().unwrap().as_ref() {
        let _ = v.send(text.into());
    }
}

fn load_preset(name: &str) -> bool {
    let a = app();
    let Some(p) = a.presets.lock().unwrap().iter().find(|p| p.name == name).cloned() else { return false };
    a.settings.lock().unwrap().params = p.params;
    *a.preset.lock().unwrap() = (p.name, false);
    a.version.fetch_add(1, SeqCst);
    true
}

/// The mute button: load the next preset and say its name.
fn next_preset() {
    let cycle = app().settings.lock().unwrap().cycle.clone();
    let names: Vec<String> = app()
        .presets
        .lock()
        .unwrap()
        .iter()
        .map(|p| p.name.clone())
        .filter(|n| cycle.is_empty() || cycle.contains(n))
        .collect();
    if names.is_empty() {
        return;
    }
    let current = app().preset.lock().unwrap().0.clone();
    let i = names.iter().position(|n| *n == current).map_or(0, |i| (i + 1) % names.len());
    load_preset(&names[i]);
    say(&names[i]);
}

fn save_presets() {
    let json = serde_json::to_string_pretty(&*app().presets.lock().unwrap()).unwrap();
    if let Err(e) = std::fs::write(PRESETS_FILE, json) {
        println!("Couldn't save {PRESETS_FILE}: {e}");
    }
}

// ---------- Live ACE ----------

#[derive(Default)]
struct Live {
    #[cfg(windows)]
    ace: Option<win::Ace>,
    packet: u32,
    changed: Option<Instant>,
    retry: Option<Instant>,
}

impl Live {
    /// ACE's telemetry if it is live and moving, or why not.
    #[cfg(windows)]
    fn read(&mut self) -> (Option<Telemetry>, String) {
        if self.ace.is_none() {
            if self.retry.is_some_and(|r| r.elapsed() < Duration::from_secs(1)) {
                return (None, "waiting for ACE".into());
            }
            self.retry = Some(Instant::now());
            self.ace = win::Ace::open();
            self.changed = Some(Instant::now());
            if self.ace.is_none() {
                return (None, "waiting for ACE".into());
            }
        }
        let (packet, status, t) = self.ace.as_ref().unwrap().read();
        if packet != self.packet {
            (self.packet, self.changed) = (packet, Some(Instant::now()));
        }
        let still = self.changed.map_or(Duration::ZERO, |c| c.elapsed());
        // A force-closed ACE leaves its pages open and frozen. Let go of them, so they can close.
        if still > Duration::from_secs(3) {
            self.ace = None;
            return (None, "ACE stopped sending".into());
        }
        match status {
            2 if still < Duration::from_millis(150) => (Some(t), "live".into()),
            2 => (None, "ACE stalled".into()),
            3 => (None, "ACE paused".into()),
            _ => (None, "ACE not driving".into()),
        }
    }
    #[cfg(not(windows))]
    fn read(&mut self) -> (Option<Telemetry>, String) {
        (None, "live ACE needs Windows".into())
    }
}

// ---------- Simulated controller ----------

/// Presses both triggers slowly up and down, so the page can be checked without hardware.
struct Sim {
    start: Instant,
    effect: u8,
    echo: u32,
}

impl Controller for Sim {
    fn read(&mut self) -> Result<Input, String> {
        std::thread::sleep(Duration::from_millis(4));
        let t = self.start.elapsed().as_secs_f32();
        let tri = |period: f32| 1.0 - (2.0 * (t / period).fract() - 1.0).abs();
        Ok(Input { l2: (tri(5.0) * 255.0) as u8, r2: (tri(3.0) * 255.0) as u8, mute: false, echo: self.echo, effect: self.effect, ..Default::default() })
    }
    fn write(&mut self, out: &Out) -> Result<(), String> {
        // As documented: 0x01 reads as off, and an unknown mode is assumed ignored.
        let id = |e: &[u8; 11], was: u8| match e[0] {
            0x21 => 1,
            0x25 => 2,
            0x26 => 3,
            0x01 | 0x05 | 0x00 => 0,
            _ => was,
        };
        self.effect = id(&out.left, self.effect >> 4) << 4 | id(&out.right, self.effect & 15);
        self.echo = out.tag;
        Ok(())
    }
}

fn connect() -> Option<Box<dyn Controller>> {
    if app().sim {
        return Some(Box::new(Sim { start: Instant::now(), effect: 0, echo: 0 }));
    }
    #[cfg(windows)]
    return win::connect();
    #[cfg(not(windows))]
    None
}

fn effects(b: u8) -> String {
    let name = |n: u8| match n {
        0 => "off",
        1 => "weight",
        2 => "click",
        3 => "vibration",
        _ => "?",
    };
    format!("L2 {}, R2 {}", name(b >> 4), name(b & 15))
}

// ---------- The control loop ----------

/// Runs once per input report (250 a second): read the triggers, step the feel, write on change.
fn control_loop() {
    let a = app();
    let mut feel = Feel::default();
    let mut live = Live::default();
    let mut engine = Engine::default();
    loop {
        let Some(mut pad) = connect() else {
            a.view.lock().unwrap().controller = "not found: connect the DualSense by USB".into();
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        println!("Controller connected");
        let (mut last_sent, mut last_write) = (None, Instant::now() - Duration::from_secs(10));
        let (mut last_tick, mut prev) = (Instant::now(), Input::default());
        let (mut tag, mut writes, mut second, mut rate, mut other) = (0u32, 0u32, Instant::now(), 0u32, 0u32);
        let start = Instant::now();
        let (mut log, mut last_rb, mut last_sent_modes) = (Vec::<String>::new(), None, (0u8, 0u8));
        let mut history = std::collections::VecDeque::<(u8, u8)>::new();
        let (mut probe_phase, mut seq_step, mut seq_seen, mut seq_lines) = (0.0f32, None::<usize>, Vec::<String>::new(), Vec::<String>::new());
        loop {
            let input = match pad.read() {
                Ok(i) => i,
                Err(e) => {
                    println!("Controller lost: {e}");
                    break;
                }
            };
            let dt = last_tick.elapsed().as_secs_f32().min(0.05);
            last_tick = Instant::now();
            if input.mute && !prev.mute {
                next_preset();
            }
            if input.echo != prev.echo && input.echo & TAG_MASK != TAG {
                other += 1;
            }
            prev = input;

            let s = a.settings.lock().unwrap().clone();
            let (l2, r2) = (input.l2 as f32 / 255.0, input.r2 as f32 / 255.0);
            history.push_back((input.l2, input.r2));
            if history.len() > 125 {
                history.pop_front();
            }
            let span = |f: fn(&(u8, u8)) -> u8| {
                let v = history.iter().map(f);
                v.clone().max().unwrap_or(0) - v.min().unwrap_or(0)
            };
            let wobble = (span(|h| h.0), span(|h| h.1));
            let rb = Readback::of(&input);

            // The readback sequence: each step for STEP, both triggers, announced by voice.
            let seq = if s.source == Source::Probe { *a.sequence.lock().unwrap() } else { None };
            let now_step = seq.map(|t| (t.elapsed().as_millis() / STEP.as_millis()) as usize);
            if now_step != seq_step {
                if let Some(i) = seq_step.filter(|&i| i < SEQUENCE.len()) {
                    seq_lines.push(format!(
                        "{:>2}. {:<20} end: {}; seen: {}; wobble L{} R{}",
                        i + 1,
                        SEQUENCE[i].name(),
                        rb.state(),
                        seq_seen.join(" | "),
                        wobble.0,
                        wobble.1
                    ));
                }
                seq_seen.clear();
                if now_step == Some(0) {
                    seq_lines.clear();
                }
                match now_step {
                    Some(i) if i < SEQUENCE.len() => say(SEQUENCE[i].name()),
                    Some(_) => {
                        *a.sequence.lock().unwrap() = None;
                        say("sequence done");
                    }
                    None => {}
                }
                seq_step = now_step.filter(|&i| i < SEQUENCE.len());
            }
            if seq_step.is_some() && !seq_seen.contains(&rb.state()) {
                seq_seen.push(rb.state());
            }

            let (tele, status) = match s.source {
                Source::Bench => {
                    engine.step(&s.bench, r2, dt);
                    (Some(s.bench.telemetry(l2, r2, &engine)), "bench".to_string())
                }
                Source::Live => live.read(),
                Source::Probe => (None, "probe".to_string()),
            };
            let (out, report) = match tele {
                _ if s.source == Source::Probe && !s.release => {
                    feel.reset();
                    probe_phase = (probe_phase + dt * s.probe.hz.max(0.0)).fract();
                    let (l, r) = match seq_step {
                        Some(i) => (SEQUENCE[i], SEQUENCE[i]),
                        None => (s.probe.left, s.probe.right),
                    };
                    let (le, re) = (l.effect(s.probe.strength, probe_phase), r.effect(s.probe.strength, probe_phase));
                    let o = feel::Out {
                        left: feel::TriggerOut { effect: le, kind: l.name(), ..Default::default() },
                        right: feel::TriggerOut { effect: re, kind: r.name(), ..Default::default() },
                        ..Default::default()
                    };
                    (o, Out::full(le, re, 0).trigger_reduction(0))
                }
                Some(t) if !s.release => {
                    let o = feel.step(&s.params, &t, l2, r2, dt);
                    let r = Out::full(o.left.effect, o.right.effect, o.motor).trigger_reduction(o.reduction);
                    (o, r)
                }
                _ => {
                    feel.reset();
                    (feel::Out::default(), Out::released())
                }
            };

            // Log every change in what we send (mode bytes) and what the controller reports.
            let ms = start.elapsed().as_millis();
            let modes = (report.left[0], report.right[0]);
            if modes != last_sent_modes {
                last_sent_modes = modes;
                log.push(format!("{ms:>7} ms  sent   L 0x{:02X} R 0x{:02X}", modes.0, modes.1));
            }
            if last_rb.map(|r: Readback| r.state()) != Some(rb.state()) {
                last_rb = Some(rb);
                log.push(format!("{ms:>7} ms  reads  {}", rb.state()));
            }
            if log.len() > 60 {
                log.drain(..log.len() - 60);
            }
            // Write when something changed, and at least once a second: rumble stops by itself
            // after about 5.5 s without a refresh (issue #8).
            if last_sent != Some(report.bytes()) || last_write.elapsed() > Duration::from_secs(1) {
                tag = tag.wrapping_add(1);
                if let Err(e) = pad.write(&Out { tag: TAG | (tag & !TAG_MASK), ..report }) {
                    println!("Write failed: {e}");
                    break;
                }
                (last_sent, last_write) = (Some(report.bytes()), Instant::now());
                writes += 1;
            }
            if second.elapsed() >= Duration::from_secs(1) {
                (rate, writes, second) = (writes, 0, Instant::now());
            }

            let (preset, changed) = a.preset.lock().unwrap().clone();
            *a.view.lock().unwrap() = View {
                controller: if a.sim { "simulated".into() } else { "connected".into() },
                telemetry: if s.release { "triggers off".into() } else { status },
                l2,
                r2,
                tele: tele.unwrap_or_default(),
                out,
                writes_per_s: rate,
                active: effects(input.effect),
                readback: rb,
                wobble,
                log: log.clone(),
                sequence_step: seq_step,
                sequence: seq_lines.clone(),
                other_writers: other,
                preset,
                changed,
                version: a.version.load(SeqCst),
            };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---------- The page ----------

fn serve(addr: &str) {
    let server = tiny_http::Server::http(addr).expect("the port is busy: is the prototype already running?");
    let json = |v: String| {
        tiny_http::Response::from_string(v)
            .with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap())
    };
    #[derive(Deserialize)]
    struct Name {
        name: String,
    }
    for mut req in server.incoming_requests() {
        let mut body = String::new();
        let _ = req.as_reader().read_to_string(&mut body);
        let a = app();
        let reply = match (req.method(), req.url()) {
            (tiny_http::Method::Get, "/") => {
                let html = tiny_http::Response::from_string(PAGE)
                    .with_header("Content-Type: text/html; charset=utf-8".parse::<tiny_http::Header>().unwrap());
                let _ = req.respond(html);
                continue;
            }
            (_, "/state") => json(serde_json::to_string(&*a.view.lock().unwrap()).unwrap()),
            (_, "/settings") if body.is_empty() => {
                let names: Vec<String> = a.presets.lock().unwrap().iter().map(|p| p.name.clone()).collect();
                let v = serde_json::json!({
                    "settings": &*a.settings.lock().unwrap(),
                    "presets": names,
                    "version": a.version.load(SeqCst),
                });
                json(v.to_string())
            }
            (_, "/settings") => match serde_json::from_str::<Settings>(&body) {
                Ok(new) => {
                    let mut s = a.settings.lock().unwrap();
                    if serde_json::to_string(&s.params).ok() != serde_json::to_string(&new.params).ok() {
                        a.preset.lock().unwrap().1 = true;
                    }
                    *s = new;
                    json("{}".into())
                }
                Err(e) => json(serde_json::json!({ "error": e.to_string() }).to_string()),
            },
            (_, "/preset/load") => {
                let ok = serde_json::from_str::<Name>(&body).is_ok_and(|n| load_preset(&n.name));
                json(serde_json::json!({ "ok": ok }).to_string())
            }
            (_, "/preset/save") => {
                let Ok(Name { name }) = serde_json::from_str::<Name>(&body) else { continue };
                let params = a.settings.lock().unwrap().params.clone();
                {
                    let mut list = a.presets.lock().unwrap();
                    match list.iter_mut().find(|p| p.name == name) {
                        Some(p) => p.params = params,
                        None => list.push(Preset { name: name.clone(), params }),
                    }
                }
                save_presets();
                *a.preset.lock().unwrap() = (name, false);
                a.version.fetch_add(1, SeqCst);
                json("{}".into())
            }
            (_, "/trial") => json(serde_json::to_string(&a.trials).unwrap()),
            (_, "/sequence") => {
                let mut seq = a.sequence.lock().unwrap();
                *seq = if seq.is_some() { None } else { Some(Instant::now()) };
                json("{}".into())
            }
            (_, "/preset/delete") => {
                if let Ok(Name { name }) = serde_json::from_str::<Name>(&body) {
                    a.presets.lock().unwrap().retain(|p| p.name != name);
                    save_presets();
                    a.version.fetch_add(1, SeqCst);
                }
                json("{}".into())
            }
            _ => tiny_http::Response::from_string("not found").with_status_code(404),
        };
        let _ = req.respond(reply);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if args.first().is_some_and(|a| a == "--watchdog") {
        return win::run_watchdog(args[1].parse().unwrap());
    }
    let sim = args.iter().any(|a| a == "--sim");

    let mut presets = std::fs::read_to_string(PRESETS_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Preset>>(&s).ok())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(builtin_presets);
    // Issues #15 and #18: add the fallback and limiter presets to a saved file that predates them.
    for f in fallback_presets().into_iter().chain(limiter_presets()) {
        if !presets.iter().any(|p| p.name == f.name) {
            presets.push(f);
        }
    }
    // Issue #101: the trials' versions always come from the code, and the mute button starts by
    // cycling the first trial's.
    let (trials, versions) = trials();
    presets.retain(|p| !["Trial ", "Light ", "Top "].iter().any(|t| p.name.starts_with(t)));
    let cycle: Vec<String> = versions.iter().map(|p| p.name.clone()).filter(|n| n.starts_with(trials[0].name)).collect();
    let first = versions[0].clone();
    presets.extend(versions);
    let _ = APP.set(App {
        sim,
        sequence: Mutex::new(None),
        settings: Mutex::new(Settings {
            source: Source::Bench,
            bench: Bench::default(),
            params: first.params,
            release: false,
            probe: Probe::default(),
            cycle,
        }),
        presets: Mutex::new(presets),
        trials,
        preset: Mutex::new((first.name, false)),
        version: AtomicU64::new(1),
        view: Mutex::new(View::default()),
        voice: Mutex::new(None),
    });

    println!("PROTOTYPE for issues #9, #15, #18 and #101: trigger feel. Throwaway code.");
    #[cfg(windows)]
    {
        win::console_setup();
        if !sim {
            win::start_watchdog();
        }
        *app().voice.lock().unwrap() = Some(win::speaker());
    }
    std::thread::spawn(control_loop);
    let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).map_or("8737", |p| p.as_str());
    let addr = format!("127.0.0.1:{port}");
    let url = format!("http://{addr}");
    println!("Open {url} to tune the triggers. Close this window to quit; the triggers are released.");
    #[cfg(windows)]
    win::open_browser(&url);
    serve(&addr);
}
