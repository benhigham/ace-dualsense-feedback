//! PROTOTYPE, throwaway. Answers issue #10: are full haptics worth building for v1, or is rumble enough?
//!
//! Run `haptics.exe`. It opens a page at http://127.0.0.1:8738 with three parts:
//! - **Latency:** time from sending a burst (haptics audio or rumble) to the controller moving, read
//!   from its own motion sensors while it lies still on a table.
//! - **Bench:** the same events played as haptics or as rumble, with a blind A/B.
//! - **Live ACE:** grip feedback from telemetry while driving; the mute button switches output.
//!
//! The triggers hold the feel chosen in issue #9 throughout, so we can see whether they survive
//! audio streaming. `--sim` fakes a controller and a sound device, for checking the page on Linux.
//! Only `synth.rs` (and `feel.rs`, from issue #9) are meant to outlive this prototype.

#![cfg_attr(not(windows), allow(dead_code))]

mod feel;
mod report;
mod synth;
mod tele;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod win;

#[cfg(windows)]
use audio::enhancements;
#[cfg(not(windows))]
fn enhancements() -> String {
    "unknown (no Windows)".into()
}

use report::{Input, OFF, Out, TAG, TAG_MASK};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use synth::{Clip, Rumble, Scene, Tuning};

const PAGE: &str = include_str!("page.html");

pub trait Controller: Send {
    /// Blocks until the next input report, about every 4 ms.
    fn read(&mut self) -> Result<Input, String>;
    fn write(&mut self, out: &Out) -> Result<(), String>;
}

// ---------- Settings ----------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Output {
    Haptics,
    Rumble,
    Off,
}

impl Output {
    fn name(self) -> &'static str {
        match self {
            Output::Haptics => "haptics",
            Output::Rumble => "rumble",
            Output::Off => "grips off",
        }
    }
}

/// How the controller's sound device is opened.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum AudioMode {
    /// Shared with other programs, Windows' default 10 ms period.
    Shared,
    /// Shared, at the smallest period the engine offers (`IAudioClient3`).
    LowLatency,
    /// Ours alone, the device's smallest period, woken by the device.
    ExclusiveEvents,
    /// Ours alone, the device's smallest period, keeping a few periods queued by polling.
    ExclusivePolling,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Source {
    /// No game: the page's buttons play events.
    Bench,
    /// ACE's telemetry.
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum TestKind {
    Haptics,
    Rumble,
    /// Haptics and rumble in turns: also tests switching between them.
    Alternate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct TestSettings {
    kind: TestKind,
    trials: u32,
    /// Motion is seen when a sensor moves this far from where it rested (raw counts), or
    /// `noise_times` its resting noise, whichever is larger.
    accel_counts: f32,
    gyro_counts: f32,
    noise_times: f32,
}

impl Default for TestSettings {
    fn default() -> Self {
        TestSettings { kind: TestKind::Alternate, trials: 20, accel_counts: 60.0, gyro_counts: 60.0, noise_times: 4.0 }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    source: Source,
    output: Output,
    pub audio_mode: AudioMode,
    /// Exclusive polling: how many periods to keep queued.
    pub poll_periods: u32,
    pub tuning: Tuning,
    bench_speed: f32,
    /// Hold the trigger feel chosen in issue #9.
    triggers: bool,
    /// Send our report again when another program writes, so its rumble flags can't mute haptics.
    reclaim: bool,
    test: TestSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            source: Source::Bench,
            output: Output::Haptics,
            audio_mode: AudioMode::Shared,
            poll_periods: 2,
            tuning: Tuning::default(),
            bench_speed: 120.0,
            triggers: true,
            reclaim: true,
            test: TestSettings::default(),
        }
    }
}

// ---------- Shared state ----------

/// What the audio thread knows about the sound device.
#[derive(Clone, Default, Serialize)]
pub struct AudioStatus {
    pub device: String,
    pub default_device: String,
    pub controller_is_default: bool,
    pub devices: Vec<String>,
    /// The format Windows mixes to for the controller: channels tell stereo from four channels.
    pub mix: String,
    pub mix_channels: u16,
    /// Windows' "Audio enhancements" for the controller: on, off or unknown. Shared modes only.
    pub enhancements: String,
    pub mode: String,
    pub format: String,
    pub period_ms: f32,
    pub buffer_ms: f32,
    pub stream_latency_ms: f32,
    /// Engine periods on offer for the low-latency mode: default, fundamental, min, max, in ms.
    pub engine_periods: String,
    /// Queued audio when the last block was written, in ms.
    pub queued_ms: f32,
    pub underruns: u32,
    pub running: bool,
    pub error: String,
}

/// The audio thread's note of when a latency burst went out.
#[derive(Clone, Copy)]
pub struct BurstMark {
    pub count: u32,
    pub at: Instant,
    /// Audio already queued ahead of the burst when it was written, in ms.
    pub queued_ms: f32,
}

/// What ACE's telemetry turns into.
#[derive(Clone, Default)]
pub struct LiveState {
    pub tele: Option<feel::Telemetry>,
    pub status: String,
    pub scene: Scene,
}

struct ClipRun {
    clip: Clip,
    output: Option<Output>,
    started: Instant,
    fired: u8,
}

#[derive(Default)]
struct Ab {
    /// Clips still to play: clip, output, pause before it in seconds, what to say.
    queue: VecDeque<(Clip, Output, f32, &'static str)>,
    /// When the next queued clip may start.
    next_at: Option<Instant>,
    /// The pair played last, waiting for a vote: clip, [A, B].
    waiting: Option<(Clip, [Output; 2])>,
    tally: Vec<AbTally>,
    reveal: String,
}

#[derive(Clone, Serialize)]
struct AbTally {
    clip: String,
    haptics: u32,
    rumble: u32,
    same: u32,
}

pub struct App {
    pub sim: bool,
    pub settings: Mutex<Settings>,
    /// What the grips play now. The audio thread reads it for haptics, the control loop for rumble.
    pub scene: Mutex<Scene>,
    pub live: Mutex<LiveState>,
    pub burst: Mutex<Option<BurstMark>>,
    pub audio: Mutex<AudioStatus>,
    /// Whether haptics should be heard now. The audio thread plays silence otherwise.
    pub haptics_on: AtomicBool,
    clip: Mutex<Option<ClipRun>>,
    ab: Mutex<Ab>,
    test: Mutex<Option<Test>>,
    results: Mutex<Vec<Summary>>,
    view: Mutex<View>,
    voice: Mutex<Option<std::sync::mpsc::Sender<String>>>,
    /// --sim: when the fake controller starts and stops shaking.
    pub sim_motion: Mutex<Option<(Instant, Instant)>>,
}

static APP: OnceLock<App> = OnceLock::new();
pub fn app() -> &'static App {
    APP.get().unwrap()
}

fn say(text: &str) {
    println!("{text}");
    if let Some(v) = app().voice.lock().unwrap().as_ref() {
        let _ = v.send(text.into());
    }
}

/// A random number, 0 to 1. Good enough for shuffling A and B and spacing trials.
fn random() -> f32 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let mut x = n ^ 0x9E37_79B9;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    (x % 10_000) as f32 / 10_000.0
}

// ---------- The latency test ----------

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Lying still, learning what the sensors read at rest.
    Settle,
    /// Burst requested; watching for motion.
    Watch,
    /// Letting the controller come to rest again.
    Rest,
}

#[derive(Clone, Serialize)]
struct Trial {
    kind: Output,
    latency_ms: Option<f32>,
    queued_ms: Option<f32>,
    /// Which sensor saw it first.
    by: &'static str,
    /// How hard the controller moved: the largest change from rest, in raw sensor counts.
    peak: [f32; 2],
}

struct Test {
    label: String,
    kinds: Vec<Output>,
    i: usize,
    phase: Phase,
    since: Instant,
    settle_for: Duration,
    rest: VecDeque<[i16; 6]>,
    mean: [f32; 6],
    noise: [f32; 2],
    count: u32,
    asked: Instant,
    t0: Option<Instant>,
    queued_ms: Option<f32>,
    seen: Option<(Instant, &'static str)>,
    peak: [f32; 2],
    trace: Vec<[f32; 2]>,
    trials: Vec<Trial>,
}

#[derive(Clone, Serialize)]
struct Summary {
    label: String,
    output: Output,
    n: usize,
    missed: usize,
    median: f32,
    p10: f32,
    p90: f32,
    min: f32,
    max: f32,
    queued_median: Option<f32>,
    /// Median peak movement, accelerometer and gyro, in raw counts.
    peak_median: [f32; 2],
    all: Vec<f32>,
}

fn summarise(label: &str, output: Output, trials: &[Trial]) -> Option<Summary> {
    let mine: Vec<&Trial> = trials.iter().filter(|t| t.kind == output).collect();
    if mine.is_empty() {
        return None;
    }
    let mut v: Vec<f32> = mine.iter().filter_map(|t| t.latency_ms).collect();
    v.sort_by(f32::total_cmp);
    let q = |p: f32| if v.is_empty() { f32::NAN } else { v[((v.len() - 1) as f32 * p).round() as usize] };
    let mut queued: Vec<f32> = mine.iter().filter_map(|t| t.queued_ms).collect();
    queued.sort_by(f32::total_cmp);
    let peak_median = [0, 1].map(|k| {
        let mut p: Vec<f32> = mine.iter().map(|t| t.peak[k]).collect();
        p.sort_by(f32::total_cmp);
        p[p.len() / 2]
    });
    Some(Summary {
        label: label.into(),
        output,
        n: mine.len(),
        missed: mine.len() - v.len(),
        median: q(0.5),
        p10: q(0.1),
        p90: q(0.9),
        min: q(0.0),
        max: q(1.0),
        queued_median: queued.get(queued.len() / 2).copied(),
        peak_median,
        all: mine.iter().filter_map(|t| t.latency_ms).collect(),
    })
}

fn mode_label(s: &Settings, a: &AudioStatus) -> String {
    let mode = match s.audio_mode {
        AudioMode::Shared => "shared",
        AudioMode::LowLatency => "low-latency shared",
        AudioMode::ExclusiveEvents => "exclusive, events",
        AudioMode::ExclusivePolling => "exclusive, polling",
    };
    let fx = match s.audio_mode {
        AudioMode::Shared | AudioMode::LowLatency => format!(", enhancements {}", enhancements()),
        _ => String::new(),
    };
    format!("{mode}, period {:.1} ms{fx}, burst {} Hz", a.period_ms, s.tuning.burst.hz)
}

impl Test {
    fn new(s: &Settings) -> Test {
        let n = s.test.trials.max(1) as usize;
        let kinds = match s.test.kind {
            TestKind::Haptics => vec![Output::Haptics; n],
            TestKind::Rumble => vec![Output::Rumble; n],
            TestKind::Alternate => (0..2 * n).map(|i| if i % 2 == 0 { Output::Haptics } else { Output::Rumble }).collect(),
        };
        // Copy the status first: the label reads the device again, which takes the audio lock.
        let audio = app().audio.lock().unwrap().clone();
        let label = mode_label(s, &audio);
        Test {
            label,
            kinds,
            i: 0,
            phase: Phase::Settle,
            since: Instant::now(),
            settle_for: Duration::from_millis(700),
            rest: VecDeque::new(),
            mean: [0.0; 6],
            noise: [0.0; 2],
            count: 0,
            asked: Instant::now(),
            t0: None,
            queued_ms: None,
            seen: None,
            peak: [0.0; 2],
            trace: vec![],
            trials: vec![],
        }
    }

    fn output(&self) -> Output {
        self.kinds[self.i.min(self.kinds.len() - 1)]
    }

    /// One input report. Returns true when the test is over.
    fn step(&mut self, input: &Input, s: &TestSettings, tuning: &Tuning) -> bool {
        let x: [i16; 6] = [input.accel[0], input.accel[1], input.accel[2], input.gyro[0], input.gyro[1], input.gyro[2]];
        let now = Instant::now();
        match self.phase {
            Phase::Settle => {
                self.rest.push_back(x);
                if self.rest.len() > 75 {
                    self.rest.pop_front();
                }
                if self.since.elapsed() >= self.settle_for && self.rest.len() >= 50 {
                    let n = self.rest.len() as f32;
                    for k in 0..6 {
                        self.mean[k] = self.rest.iter().map(|r| r[k] as f32).sum::<f32>() / n;
                    }
                    let dev = |r: &[i16; 6], ks: std::ops::Range<usize>| {
                        ks.map(|k| (r[k] as f32 - self.mean[k]).abs()).fold(0.0, f32::max)
                    };
                    self.noise = [
                        self.rest.iter().map(|r| dev(r, 0..3)).fold(0.0, f32::max),
                        self.rest.iter().map(|r| dev(r, 3..6)).fold(0.0, f32::max),
                    ];
                    // Fire.
                    let mut scene = app().scene.lock().unwrap();
                    scene.bursts += 1;
                    self.count = scene.bursts;
                    drop(scene);
                    (self.asked, self.t0, self.queued_ms, self.seen, self.peak) = (now, None, None, None, [0.0; 2]);
                    self.trace.clear();
                    (self.phase, self.since) = (Phase::Watch, now);
                }
            }
            Phase::Watch => {
                if self.output() == Output::Haptics && self.t0.is_none() {
                    if let Some(m) = *app().burst.lock().unwrap() {
                        if m.count == self.count {
                            (self.t0, self.queued_ms) = (Some(m.at), Some(m.queued_ms));
                        }
                    }
                }
                let thr = [
                    s.accel_counts.max(self.noise[0] * s.noise_times),
                    s.gyro_counts.max(self.noise[1] * s.noise_times),
                ];
                let dev = |ks: std::ops::Range<usize>| ks.map(|k| (x[k] as f32 - self.mean[k]).abs()).fold(0.0, f32::max);
                let moved = [dev(0..3), dev(3..6)];
                self.peak = [self.peak[0].max(moved[0]), self.peak[1].max(moved[1])];
                let score = [moved[0] / thr[0], moved[1] / thr[1]];
                self.trace.push([now.duration_since(self.asked).as_secs_f32() * 1000.0, score[0].max(score[1])]);
                if self.seen.is_none() && score.iter().any(|v| *v >= 1.0) {
                    self.seen = Some((now, if score[0] >= score[1] { "accelerometer" } else { "gyro" }));
                }
                let watched = self.since.elapsed();
                if watched > Duration::from_millis(600) || (self.seen.is_some() && watched > Duration::from_millis(350)) {
                    let latency = match (self.t0, self.seen) {
                        (Some(t0), Some((t1, _))) => Some(t1.saturating_duration_since(t0).as_secs_f32() * 1000.0),
                        _ => None,
                    };
                    self.trials.push(Trial {
                        kind: self.output(),
                        latency_ms: latency,
                        queued_ms: self.queued_ms,
                        by: self.seen.map_or("", |s| s.1),
                        peak: self.peak,
                    });
                    (self.phase, self.since) = (Phase::Rest, now);
                }
            }
            Phase::Rest => {
                if self.since.elapsed() > Duration::from_millis(tuning.burst.ms as u64 + 300) {
                    self.i += 1;
                    if self.i >= self.kinds.len() {
                        return true;
                    }
                    self.rest.clear();
                    self.settle_for = Duration::from_millis(500 + (random() * 600.0) as u64);
                    (self.phase, self.since) = (Phase::Settle, now);
                }
            }
        }
        false
    }

    /// Rumble trials: the control loop says when the report with the burst went out.
    fn rumble_sent(&mut self, at: Instant) {
        if self.phase == Phase::Watch && self.output() == Output::Rumble && self.t0.is_none() {
            self.t0 = Some(at);
        }
    }

    fn summaries(&self) -> Vec<Summary> {
        let alternate = self.kinds.contains(&Output::Haptics) && self.kinds.contains(&Output::Rumble);
        let h = if alternate { format!("{}, after rumble", self.label) } else { self.label.clone() };
        [summarise(&h, Output::Haptics, &self.trials), summarise("rumble (HID report)", Output::Rumble, &self.trials)]
            .into_iter()
            .flatten()
            .collect()
    }
}

// ---------- Page view ----------

#[derive(Clone, Default, Serialize)]
struct TestView {
    running: bool,
    progress: String,
    trials: Vec<Trial>,
    trace: Vec<[f32; 2]>,
    trace_t0_ms: Option<f32>,
    noise: [f32; 2],
}

#[derive(Clone, Default, Serialize)]
struct View {
    controller: String,
    telemetry: String,
    output: String,
    audio: AudioStatus,
    triggers_read: String,
    /// Trigger effect changes the controller reported without us changing what we sent.
    unexpected_trigger_changes: u32,
    other_writers: u32,
    reclaims: u32,
    writes_per_s: u32,
    motors: (u8, u8),
    scene: Scene,
    accel: [i16; 3],
    gyro: [i16; 3],
    test: TestView,
    results: Vec<Summary>,
    clip: String,
    ab_waiting: bool,
    ab_tally: Vec<AbTally>,
    ab_reveal: String,
    log: Vec<String>,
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

// ---------- Simulated controller and sound device ----------

/// Lies still on a table, shakes when the fake sound device or a rumble report says so.
struct Sim {
    start: Instant,
    effect: u8,
    echo: u32,
    n: u32,
}

impl Controller for Sim {
    fn read(&mut self) -> Result<Input, String> {
        std::thread::sleep(Duration::from_millis(4));
        self.n = self.n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let jitter = (self.n >> 28) as i16 - 8;
        let shaking = app().sim_motion.lock().unwrap().is_some_and(|(a, b)| (a..b).contains(&Instant::now()));
        let shake = if shaking { 900 } else { 0 };
        let t = self.start.elapsed().as_secs_f32();
        let tri = |period: f32| 1.0 - (2.0 * (t / period).fract() - 1.0).abs();
        Ok(Input {
            l2: (tri(5.0) * 255.0) as u8,
            r2: (tri(3.0) * 255.0) as u8,
            echo: self.echo,
            effect: self.effect,
            accel: [jitter + shake, 8192 + jitter, jitter],
            gyro: [jitter, jitter - shake / 2, jitter],
            ..Default::default()
        })
    }
    fn write(&mut self, out: &Out) -> Result<(), String> {
        let id = |e: &[u8; 11], was: u8| match e[0] {
            0x21 => 1,
            0x26 => 3,
            0x01 | 0x05 | 0x00 => 0,
            _ => was,
        };
        self.effect = id(&out.left, self.effect >> 4) << 4 | id(&out.right, self.effect & 15);
        self.echo = out.tag;
        // Rumble: starts moving about 20 ms after a report turns the motors on.
        if out.flags0 & 0x02 != 0 && (out.motors.0 > 0 || out.motors.1 > 0) {
            let mut m = app().sim_motion.lock().unwrap();
            if !m.is_some_and(|(a, b)| (a..b).contains(&Instant::now())) {
                let at = Instant::now() + Duration::from_millis(20);
                *m = Some((at, at + Duration::from_millis(150)));
            }
        }
        Ok(())
    }
}

/// --sim: renders haptics in real time and shakes the fake controller 80 ms after a burst.
fn sim_audio() {
    let a = app();
    let mut h = synth::Haptics::default();
    let mut buf = vec![[0.0f32; 2]; 480];
    {
        let mut st = a.audio.lock().unwrap();
        *st = AudioStatus {
            device: "Simulated DualSense".into(),
            mix: "4 channels, 48000 Hz, float".into(),
            mix_channels: 4,
            mode: "simulated".into(),
            period_ms: 10.0,
            buffer_ms: 20.0,
            running: true,
            ..AudioStatus::default()
        };
    }
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let (scene, tuning) = (*a.scene.lock().unwrap(), a.settings.lock().unwrap().tuning);
        h.render(&scene, &tuning, &mut buf);
        if h.burst_started_at.is_some() {
            let now = Instant::now();
            *a.burst.lock().unwrap() = Some(BurstMark { count: scene.bursts, at: now, queued_ms: 10.0 });
            if a.haptics_on.load(SeqCst) {
                let at = now + Duration::from_millis(80);
                *a.sim_motion.lock().unwrap() = Some((at, at + Duration::from_millis(150)));
            }
        }
    }
}

fn connect() -> Option<Box<dyn Controller>> {
    if app().sim {
        return Some(Box::new(Sim { start: Instant::now(), effect: 0, echo: 0, n: 1 }));
    }
    #[cfg(windows)]
    return win::connect();
    #[cfg(not(windows))]
    None
}

// ---------- The control loop ----------

/// Runs once per input report (250 a second): triggers, rumble, the bench, and the latency test.
fn control_loop() {
    let a = app();
    let mut feel = feel::Feel::default();
    let params = feel::Params { steps: feel::Steps::Fine, ..feel::Params::default() };
    let mut rumble = Rumble::default();
    let mut live_counts = (0u32, 0u32);
    let mut log = Vec::<String>::new();
    let start = Instant::now();
    let note = |log: &mut Vec<String>, text: String| {
        println!("{text}");
        log.push(format!("{:>8.1} s  {text}", start.elapsed().as_secs_f32()));
        if log.len() > 40 {
            log.remove(0);
        }
    };
    loop {
        let Some(mut pad) = connect() else {
            a.view.lock().unwrap().controller = "not found: connect the DualSense by USB".into();
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        note(&mut log, "controller connected".into());
        let (mut last_sent, mut last_write) = (None::<[u8; 48]>, Instant::now() - Duration::from_secs(10));
        let (mut last_tick, mut prev) = (Instant::now(), Input::default());
        let (mut tag, mut writes, mut second, mut rate) = (0u32, 0u32, Instant::now(), 0u32);
        let (mut other, mut reclaims, mut unexpected) = (0u32, 0u32, 0u32);
        let (mut last_modes, mut modes_changed, mut last_effect) = ((0u8, 0u8), Instant::now(), None::<u8>);
        let mut last_output = None::<Output>;
        let mut motors_were_on = false;
        loop {
            let input = match pad.read() {
                Ok(i) => i,
                Err(e) => {
                    note(&mut log, format!("controller lost: {e}"));
                    break;
                }
            };
            let dt = last_tick.elapsed().as_secs_f32().min(0.05);
            last_tick = Instant::now();
            let s = a.settings.lock().unwrap().clone();

            // The mute button cycles haptics, rumble and off.
            if input.mute && !prev.mute {
                let mut st = a.settings.lock().unwrap();
                st.output = match st.output {
                    Output::Haptics => Output::Rumble,
                    Output::Rumble => Output::Off,
                    Output::Off => Output::Haptics,
                };
                say(st.output.name());
            }
            // Another program wrote to the controller: its echo isn't our tag.
            let mut reclaim = false;
            if input.echo != prev.echo && input.echo & TAG_MASK != TAG {
                other += 1;
                note(&mut log, format!("another program wrote to the controller (echo {:08X})", input.echo));
                if s.reclaim {
                    (reclaim, reclaims) = (true, reclaims + 1);
                }
            }
            prev = input;

            // --- What the grips play: the latency test, a bench clip, or ACE.
            let mut test_output = None;
            let mut finished = None;
            {
                let mut test = a.test.lock().unwrap();
                if let Some(t) = test.as_mut() {
                    test_output = Some(t.output());
                    if t.step(&input, &s.test, &s.tuning) {
                        finished = test.take();
                    }
                }
            }
            if let Some(t) = finished {
                let sums = t.summaries();
                for m in &sums {
                    note(&mut log, format!("latency, {}: median {:.0} ms ({} trials, {} missed)", m.label, m.median, m.n, m.missed));
                }
                a.results.lock().unwrap().extend(sums);
                a.view.lock().unwrap().test.trials = t.trials.clone();
                say("latency test done");
            }

            let mut clip_output = None;
            {
                let mut scene = a.scene.lock().unwrap();
                let mut clip = a.clip.lock().unwrap();
                if test_output.is_some() {
                    Clip::quiet(&mut scene);
                    *clip = None;
                } else {
                    // Start the next A/B clip once the pause before it has passed.
                    let mut ab = a.ab.lock().unwrap();
                    if clip.is_none() && ab.next_at.is_none_or(|t| Instant::now() >= t) {
                        if let Some((c, out, _, label)) = ab.queue.pop_front() {
                            say(label);
                            ab.next_at = None;
                            // A moment for the voice to finish before the clip starts.
                            let started = Instant::now() + Duration::from_millis(600);
                            *clip = Some(ClipRun { clip: c, output: Some(out), started, fired: 0 });
                        }
                    }
                    if let Some(c) = clip.as_mut() {
                        let x = c.started.elapsed().as_secs_f32();
                        if Instant::now() < c.started {
                            Clip::quiet(&mut scene);
                            clip_output = c.output;
                        } else if x > c.clip.length() {
                            Clip::quiet(&mut scene);
                            *clip = None;
                            if let Some(next) = ab.queue.front() {
                                ab.next_at = Some(Instant::now() + Duration::from_secs_f32(next.2));
                            }
                        } else {
                            c.clip.apply(x, s.bench_speed, &mut scene, &mut c.fired);
                            clip_output = c.output;
                        }
                    } else if s.source == Source::Live {
                        let live = a.live.lock().unwrap();
                        let l = &live.scene;
                        (scene.speed_kmh, scene.kerb, scene.road, scene.slide, scene.ace) = (l.speed_kmh, l.kerb, l.road, l.slide, l.ace);
                        (scene.shift_strength, scene.hit_strength, scene.hit_side) = (l.shift_strength, l.hit_strength, l.hit_side);
                        scene.shifts += l.shifts.wrapping_sub(live_counts.0);
                        scene.hits += l.hits.wrapping_sub(live_counts.1);
                    } else {
                        Clip::quiet(&mut scene);
                        scene.ace = [0.0; 4];
                    }
                }
                let l = &a.live.lock().unwrap().scene;
                live_counts = (l.shifts, l.hits);
            }
            let scene = *a.scene.lock().unwrap();
            let output = test_output.or(clip_output).unwrap_or(s.output);
            a.haptics_on.store(output == Output::Haptics, SeqCst);
            if last_output != Some(output) {
                note(&mut log, format!("grips: {}", output.name()));
                last_output = Some(output);
            }

            // --- Triggers: the feel chosen in issue #9, from ACE live or with no events on the bench.
            let (l2, r2) = (input.l2 as f32 / 255.0, input.r2 as f32 / 255.0);
            let live = a.live.lock().unwrap().clone();
            let tele = match s.source {
                Source::Live => live.tele.unwrap_or_default(),
                Source::Bench => feel::Telemetry::default(),
            };
            let (left, right) = if s.triggers {
                let o = feel.step(&params, &tele, l2, r2, dt);
                (o.left.effect, o.right.effect)
            } else {
                feel.reset();
                (OFF, OFF)
            };

            // --- Rumble is always stepped, so its one-shots stay in step with the scene.
            let motors = rumble.step(&scene, &s.tuning, dt);
            let report = Out::new(left, right, (output == Output::Rumble).then_some(motors));

            // --- Readback: does the controller keep our trigger effects while audio streams?
            let modes = (left[0], right[0]);
            if modes != last_modes {
                (last_modes, modes_changed) = (modes, Instant::now());
            }
            if last_effect != Some(input.effect) {
                if last_effect.is_some() && modes_changed.elapsed() > Duration::from_millis(100) {
                    unexpected += 1;
                    note(&mut log, format!("triggers changed by themselves: now {}", effects(input.effect)));
                }
                last_effect = Some(input.effect);
            }

            // Write on change, after another program's write, and at least once a second: rumble
            // stops by itself about 5.5 s after the last report (issue #8).
            if reclaim || last_sent != Some(report.bytes()) || last_write.elapsed() > Duration::from_secs(1) {
                tag = tag.wrapping_add(1);
                if let Err(e) = pad.write(&Out { tag: TAG | (tag & !TAG_MASK), ..report }) {
                    note(&mut log, format!("write failed: {e}"));
                    break;
                }
                let now = Instant::now();
                let on = report.flags0 & 0x02 != 0 && (report.motors.0 > 0 || report.motors.1 > 0);
                if on && !motors_were_on {
                    if let Some(t) = a.test.lock().unwrap().as_mut() {
                        t.rumble_sent(now);
                    }
                }
                motors_were_on = on;
                (last_sent, last_write) = (Some(report.bytes()), now);
                writes += 1;
            }
            if second.elapsed() >= Duration::from_secs(1) {
                (rate, writes, second) = (writes, 0, Instant::now());
            }

            // --- The page.
            let test_view = a.test.lock().unwrap().as_ref().map(|t| TestView {
                running: true,
                progress: format!("trial {} of {}: {}", t.i + 1, t.kinds.len(), t.output().name()),
                trials: t.trials.clone(),
                trace: t.trace.clone(),
                trace_t0_ms: t.t0.map(|t0| t0.saturating_duration_since(t.asked).as_secs_f32() * 1000.0),
                noise: t.noise,
            });
            let ab = a.ab.lock().unwrap();
            let clip_name = a.clip.lock().unwrap().as_ref().map(|c| c.clip.name().to_string()).unwrap_or_default();
            let mut v = a.view.lock().unwrap();
            let kept_test = std::mem::take(&mut v.test);
            *v = View {
                controller: if a.sim { "simulated".into() } else { "connected".into() },
                telemetry: match s.source {
                    Source::Bench => "bench".into(),
                    Source::Live => live.status.clone(),
                },
                output: output.name().into(),
                audio: a.audio.lock().unwrap().clone(),
                triggers_read: effects(input.effect),
                unexpected_trigger_changes: unexpected,
                other_writers: other,
                reclaims,
                writes_per_s: rate,
                motors: if output == Output::Rumble { motors } else { (0, 0) },
                scene,
                accel: input.accel,
                gyro: input.gyro,
                test: test_view.unwrap_or(TestView { running: false, progress: String::new(), ..kept_test }),
                results: a.results.lock().unwrap().clone(),
                clip: clip_name,
                ab_waiting: ab.waiting.is_some() && ab.queue.is_empty(),
                ab_tally: ab.tally.clone(),
                ab_reveal: ab.reveal.clone(),
                log: log.clone(),
            };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---------- The page ----------

fn play(clip: Clip) {
    let a = app();
    if a.test.lock().unwrap().is_some() {
        return;
    }
    *a.clip.lock().unwrap() = Some(ClipRun { clip, output: None, started: Instant::now(), fired: 0 });
}

fn start_ab(clip: Clip) {
    let a = app();
    if a.test.lock().unwrap().is_some() {
        return;
    }
    let order = if random() < 0.5 { [Output::Haptics, Output::Rumble] } else { [Output::Rumble, Output::Haptics] };
    let mut ab = a.ab.lock().unwrap();
    ab.queue = [(clip, order[0], 0.0, "A"), (clip, order[1], 1.0, "B")].into();
    ab.next_at = None;
    ab.waiting = Some((clip, order));
    ab.reveal.clear();
}

fn vote(choice: &str) {
    let mut ab = app().ab.lock().unwrap();
    let Some((clip, order)) = ab.waiting.take() else { return };
    let name = clip.name().to_string();
    let i = match ab.tally.iter().position(|t| t.clip == name) {
        Some(i) => i,
        None => {
            ab.tally.push(AbTally { clip: name.clone(), haptics: 0, rumble: 0, same: 0 });
            ab.tally.len() - 1
        }
    };
    let picked = match choice {
        "A" => Some(order[0]),
        "B" => Some(order[1]),
        _ => None,
    };
    match picked {
        Some(Output::Haptics) => ab.tally[i].haptics += 1,
        Some(Output::Rumble) => ab.tally[i].rumble += 1,
        _ => ab.tally[i].same += 1,
    }
    ab.reveal = format!("{name}: A was {}, B was {}", order[0].name(), order[1].name());
}

fn serve(addr: &str) {
    let server = tiny_http::Server::http(addr).expect("the port is busy: is the prototype already running?");
    let json = |v: String| {
        tiny_http::Response::from_string(v)
            .with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap())
    };
    #[derive(Deserialize)]
    struct Arg {
        #[serde(default)]
        clip: Option<Clip>,
        #[serde(default)]
        choice: String,
    }
    for mut req in server.incoming_requests() {
        let mut body = String::new();
        let _ = req.as_reader().read_to_string(&mut body);
        let a = app();
        let arg = serde_json::from_str::<Arg>(&body).ok();
        let reply = match (req.method(), req.url()) {
            (tiny_http::Method::Get, "/") => {
                let html = tiny_http::Response::from_string(PAGE)
                    .with_header("Content-Type: text/html; charset=utf-8".parse::<tiny_http::Header>().unwrap());
                let _ = req.respond(html);
                continue;
            }
            (_, "/state") => json(serde_json::to_string(&*a.view.lock().unwrap()).unwrap()),
            (_, "/settings") if body.is_empty() => json(serde_json::to_string(&*a.settings.lock().unwrap()).unwrap()),
            (_, "/settings") => match serde_json::from_str::<Settings>(&body) {
                Ok(new) => {
                    *a.settings.lock().unwrap() = new;
                    json("{}".into())
                }
                Err(e) => json(serde_json::json!({ "error": e.to_string() }).to_string()),
            },
            (_, "/play") => {
                if let Some(c) = arg.and_then(|a| a.clip) {
                    play(c);
                }
                json("{}".into())
            }
            (_, "/ab") => {
                if let Some(c) = arg.and_then(|a| a.clip) {
                    start_ab(c);
                }
                json("{}".into())
            }
            (_, "/vote") => {
                vote(&arg.map(|a| a.choice).unwrap_or_default());
                json("{}".into())
            }
            (_, "/test") => {
                let mut t = a.test.lock().unwrap();
                *t = match t.take() {
                    Some(_) => None,
                    None => {
                        *a.clip.lock().unwrap() = None;
                        let s = a.settings.lock().unwrap().clone();
                        say("latency test: leave the controller still");
                        Some(Test::new(&s))
                    }
                };
                json("{}".into())
            }
            (_, "/results/clear") => {
                a.results.lock().unwrap().clear();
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
    let _ = APP.set(App {
        sim,
        settings: Mutex::new(Settings::default()),
        scene: Mutex::new(Scene::default()),
        live: Mutex::new(LiveState { status: "not started".into(), ..LiveState::default() }),
        burst: Mutex::new(None),
        audio: Mutex::new(AudioStatus::default()),
        haptics_on: AtomicBool::new(true),
        clip: Mutex::new(None),
        ab: Mutex::new(Ab::default()),
        test: Mutex::new(None),
        results: Mutex::new(vec![]),
        view: Mutex::new(View::default()),
        voice: Mutex::new(None),
        sim_motion: Mutex::new(None),
    });

    println!("PROTOTYPE for issue #10: full haptics or rumble? Throwaway code.");
    #[cfg(windows)]
    {
        win::console_setup();
        if !sim {
            win::start_watchdog();
        }
        *app().voice.lock().unwrap() = Some(win::speaker());
        std::thread::spawn(win::telemetry_loop);
    }
    if sim {
        std::thread::spawn(sim_audio);
    } else {
        #[cfg(windows)]
        std::thread::spawn(audio::audio_loop);
    }
    std::thread::spawn(control_loop);
    let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).map_or("8738", |p| p.as_str());
    let addr = format!("127.0.0.1:{port}");
    let url = format!("http://{addr}");
    println!("Open {url}. Close this window to quit; the triggers are released.");
    #[cfg(windows)]
    win::open_browser(&url);
    serve(&addr);
}
