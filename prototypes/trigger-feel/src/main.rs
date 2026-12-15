//! PROTOTYPE, throwaway. Answers issue #9: what should the brake and throttle triggers feel like?
//!
//! Run `trigger-feel.exe`. It opens a page at http://127.0.0.1:8737 to tune the feel while you hold
//! the controller. `--sim` fakes a controller, so the page can be tried with no hardware (and on Linux).
//! `--port N` serves the page on another port.
//! Only `feel.rs` is meant to outlive this prototype.

mod feel;
mod report;
#[cfg(windows)]
mod win;

use feel::{Coincide, Curve, Event, Feel, Params, Steps, Style, Telemetry, WeightMode};
use report::{Input, Out, TAG, TAG_MASK};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const PRESETS_FILE: &str = "trigger-feel-presets.json";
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
}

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
}

impl Default for Bench {
    fn default() -> Self {
        Bench { speed: 120.0, abs: true, abs_at: 0.7, lock: false, lock_at: 0.8, tc: true, tc_at: 0.7, spin: false, spin_at: 0.6 }
    }
}

impl Bench {
    fn telemetry(&self, l2: f32, r2: f32) -> Telemetry {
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
        Telemetry { speed: self.speed, gas: r2, brake: l2, slip: [slip; 4], abs, tc }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    source: Source,
    bench: Bench,
    params: Params,
    /// Triggers off, for comparing with no feedback at all.
    release: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Preset {
    name: String,
    params: Params,
}

fn ev(style: Style, hz: f32, peak: f32, peak_end: f32, drop: f32, duty: f32, attack: f32, release: f32, hold: f32) -> Event {
    Event { style, hz, peak, peak_end, drop, duty, attack_ms: attack, release_ms: release, hold_ms: hold }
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
        Preset { name: "Held weight, pulsed events".into(), params: a },
        Preset { name: "Like the ACC app".into(), params: acc },
        Preset { name: "Like Gamepad Assist".into(), params: assist },
        Preset { name: "Weight with grip buzz".into(), params: grips },
    ]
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
    other_writers: u32,
    preset: String,
    changed: bool,
    /// Bumped when settings change from outside the page (a preset loaded, mute pressed).
    version: u64,
}

struct App {
    sim: bool,
    settings: Mutex<Settings>,
    presets: Mutex<Vec<Preset>>,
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
    let names: Vec<String> = app().presets.lock().unwrap().iter().map(|p| p.name.clone()).collect();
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
        Ok(Input { l2: (tri(5.0) * 255.0) as u8, r2: (tri(3.0) * 255.0) as u8, mute: false, echo: self.echo, effect: self.effect })
    }
    fn write(&mut self, out: &Out) -> Result<(), String> {
        let id = |e: &[u8; 11]| match e[0] {
            0x21 | 0x01 => 1,
            0x26 => 3,
            _ => 0,
        };
        self.effect = id(&out.left) << 4 | id(&out.right);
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
            let (tele, status) = match s.source {
                Source::Bench => (Some(s.bench.telemetry(l2, r2)), "bench".to_string()),
                Source::Live => live.read(),
            };
            let (out, report) = match tele {
                Some(t) if !s.release => {
                    let o = feel.step(&s.params, &t, l2, r2, dt);
                    let r = Out::full(o.left.effect, o.right.effect, o.motor);
                    (o, r)
                }
                _ => {
                    feel.reset();
                    (feel::Out::default(), Out::released())
                }
            };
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

    let presets = std::fs::read_to_string(PRESETS_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Preset>>(&s).ok())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(builtin_presets);
    let first = presets[0].clone();
    let _ = APP.set(App {
        sim,
        settings: Mutex::new(Settings { source: Source::Bench, bench: Bench::default(), params: first.params, release: false }),
        presets: Mutex::new(presets),
        preset: Mutex::new((first.name, false)),
        version: AtomicU64::new(1),
        view: Mutex::new(View::default()),
        voice: Mutex::new(None),
    });

    println!("PROTOTYPE for issue #9: trigger feel. Throwaway code.");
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
