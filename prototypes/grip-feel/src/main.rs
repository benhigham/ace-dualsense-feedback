//! PROTOTYPE, throwaway. Answers issue #17: what should each grip haptic effect feel like, and how
//! do they combine?
//!
//! Run `grip-feel.exe`. It opens a page at http://127.0.0.1:8739 where you can feel each effect's
//! versions on made-up events and on 22-second stretches of real drives, compare them blind, and then
//! drive ACE and switch with the controller's mute button. Built on issue #19's prototype.
//!
//! `--sim` fakes a controller and a sound device, for checking the page on Linux.
//! Only `synth.rs` and `tele.rs` are meant to outlive this prototype.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod audio;
mod feel;
mod report;
mod synth;
mod tele;
#[cfg(windows)]
mod win;

use report::{Input, OFF, Out, TAG, TAG_MASK};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use synth::{Clip, Rumble, Scene, Tuning};
use tele::{Derive, FRAME, Kind, Limit, STRETCHES, Surface};

const PAGE: &str = include_str!("page.html");

pub trait Controller: Send {
    /// Blocks until the next input report, about every 4 ms.
    fn read(&mut self) -> Result<Input, String>;
    fn write(&mut self, out: &Out) -> Result<(), String>;
}

// ---------- Settings ----------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Output {
    Haptics,
    Rumble,
    Off,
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

/// Every effect with versions to choose from: its field in `Tuning`, and the versions' names.
type Choice = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const CHOICES: [Choice; 6] = [
    ("shift_style", "shifts", &[("Thump", "thump"), ("Clunk", "clunk"), ("Double", "double clunk")]),
    ("hit_style", "collisions", &[("Knock", "knock"), ("Slam", "slam"), ("Motors", "slam and motors")]),
    ("off_style", "grass", &[("Faint", "faint kerb"), ("Bumps", "bumps"), ("Churn", "churn")]),
    ("kerb_wave", "kerbs", &[("Ours", "ours"), ("Ace", "ACE's"), ("Both", "both")]),
    ("road_wave", "road", &[("Ours", "ours"), ("Ace", "ACE's"), ("Both", "both")]),
    ("mixing", "mixing", &[("Clip", "cut off"), ("Limit", "limit"), ("Duck", "give way")]),
];

fn choice(field: &str) -> Option<&'static Choice> {
    CHOICES.iter().find(|c| c.0 == field)
}

/// The tuning with one choice set by name.
fn with(t: &Tuning, field: &str, version: &str) -> Tuning {
    let mut v = serde_json::to_value(t).unwrap();
    v[field] = version.into();
    serde_json::from_value(v).unwrap_or(*t)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Follow ACE. Otherwise only what the page plays is felt.
    live: bool,
    output: Output,
    /// What the controller's mute button steps through while driving: a field of `CHOICES`, or "output".
    mute: String,
    /// Say each new surface aloud, so the driver can check it against what's under the car.
    say_surface: bool,
    pub audio_mode: AudioMode,
    pub poll_periods: u32,
    pub tuning: Tuning,
    /// Learn the car's grip limit while driving ACE, or use `limit_deg`. Stretches bring their own.
    pub learn_limit: bool,
    pub limit_deg: f32,
    /// Hold the trigger feel chosen in issue #9.
    triggers: bool,
    /// Send our report again when another program writes, so its rumble flags can't mute haptics.
    reclaim: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            live: false,
            output: Output::Haptics,
            mute: "off_style".into(),
            say_surface: false,
            audio_mode: AudioMode::ExclusiveEvents,
            poll_periods: 2,
            tuning: Tuning::default(),
            learn_limit: true,
            limit_deg: 5.5,
            triggers: true,
            reclaim: true,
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
    /// Share of the sound that didn't fit at full scale, over the last second or so.
    pub over: f32,
}

impl AudioStatus {
    pub fn fit(&mut self, (over, of): (u32, u32)) {
        let share = over as f32 / of.max(1) as f32;
        self.over += (share - self.over) * (of as f32 / synth::RATE).min(1.0);
    }
}

/// What ACE's telemetry turns into.
#[derive(Clone, Default)]
pub struct LiveState {
    pub tele: Option<feel::Telemetry>,
    pub status: String,
    pub scene: Scene,
    pub limit: f32,
    pub surface: Surface,
    /// The last hit's change in velocity, in m/s.
    pub change: f32,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum What {
    /// A made-up event.
    Clip(Clip),
    /// One of `STRETCHES`.
    Stretch(usize),
    /// Plain tones, measuring how hard the controller moves at each frequency.
    Tones,
}

const TONES: [f32; 20] =
    [25., 30., 35., 40., 45., 50., 55., 60., 65., 70., 80., 90., 100., 115., 135., 160., 180., 200., 230., 260.];
const TONE_ON: f32 = 0.35;
const TONE_STEP: f32 = 0.55;

impl What {
    fn name(self) -> String {
        match self {
            What::Clip(c) => format!("{c:?}"),
            What::Stretch(i) => STRETCHES[i].name.into(),
            What::Tones => "tones".into(),
        }
    }
    fn length(self) -> f32 {
        match self {
            What::Clip(c) => c.length(),
            What::Stretch(i) => STRETCHES[i].seconds(),
            What::Tones => TONES.len() as f32 * TONE_STEP,
        }
    }
}

/// Something to play, with a pause first and perhaps a tuning other than the page's.
struct Job {
    what: What,
    tuning: Option<Tuning>,
    say: &'static str,
    pause: f32,
}

/// Versions played blind, waiting for a verdict. `names` are in the order played.
#[derive(Clone)]
struct Question {
    about: String,
    names: Vec<&'static str>,
}

#[derive(Clone, Default, Serialize)]
struct Tally {
    about: String,
    votes: Vec<(&'static str, u32)>,
}

#[derive(Default)]
struct Quiz {
    question: Option<Question>,
    tally: Vec<Tally>,
    reveal: String,
}

pub struct App {
    sim: bool,
    pub settings: Mutex<Settings>,
    /// What the grips play now. The audio thread reads it for haptics, the control loop for rumble.
    pub scene: Mutex<Scene>,
    pub live: Mutex<LiveState>,
    pub audio: Mutex<AudioStatus>,
    /// Whether haptics should be heard now. The audio thread plays silence otherwise.
    pub haptics_on: AtomicBool,
    queue: Mutex<VecDeque<Job>>,
    /// Set to drop whatever is playing.
    stop: AtomicBool,
    /// The tuning of the job playing now, if it has its own.
    job_tuning: Mutex<Option<Tuning>>,
    /// How hard the controller moved at each of `TONES`.
    tones: Mutex<Vec<(f32, f32)>>,
    quiz: Mutex<Quiz>,
    view: Mutex<View>,
    voice: Mutex<Option<std::sync::mpsc::Sender<String>>>,
}

impl App {
    /// The page's tuning, or the playing job's own.
    pub fn tuning(&self) -> Tuning {
        self.job_tuning.lock().unwrap().unwrap_or_else(|| self.settings.lock().unwrap().tuning)
    }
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

/// Step whatever the mute button controls, and say the new choice aloud.
fn press_mute() {
    let mut s = app().settings.lock().unwrap();
    let text = match choice(&s.mute) {
        Some((field, _, versions)) => {
            let now = serde_json::to_value(s.tuning).unwrap()[field].clone();
            let i = versions.iter().position(|v| now == v.0).unwrap_or(0);
            let next = versions[(i + 1) % versions.len()];
            s.tuning = with(&s.tuning, field, next.0);
            next.1
        }
        None => {
            (s.output, _) = match s.output {
                Output::Haptics => (Output::Rumble, ()),
                Output::Rumble => (Output::Off, ()),
                Output::Off => (Output::Haptics, ()),
            };
            match s.output {
                Output::Haptics => "haptics",
                Output::Rumble => "rumble",
                Output::Off => "grips off",
            }
        }
    };
    drop(s);
    say(text);
}

#[derive(Clone, Default, Serialize)]
struct View {
    controller: String,
    telemetry: String,
    audio: AudioStatus,
    triggers_read: String,
    other_writers: u32,
    reclaims: u32,
    motors: (u8, u8),
    scene: Scene,
    front: f32,
    rear: f32,
    engine: (f32, f32),
    limit: f32,
    surface: Surface,
    change: f32,
    playing: String,
    progress: f32,
    /// How many versions to choose between, once they have all played.
    question: usize,
    reveal: String,
    tally: Vec<Tally>,
    tones: Vec<(f32, f32)>,
    /// What the mute button may have changed.
    settings: Option<Settings>,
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

struct Sim {
    start: Instant,
    echo: u32,
}

impl Controller for Sim {
    fn read(&mut self) -> Result<Input, String> {
        std::thread::sleep(Duration::from_millis(4));
        let t = self.start.elapsed().as_secs_f32();
        let tri = |period: f32| 1.0 - (2.0 * (t / period).fract() - 1.0).abs();
        Ok(Input { l2: (tri(5.0) * 255.0) as u8, r2: (tri(3.0) * 255.0) as u8, echo: self.echo, ..Default::default() })
    }
    fn write(&mut self, out: &Out) -> Result<(), String> {
        self.echo = out.tag;
        Ok(())
    }
}

/// --sim: renders haptics in real time and throws them away.
fn sim_audio() {
    let a = app();
    let mut h = synth::Haptics::default();
    let mut buf = vec![[0.0f32; 2]; 480];
    {
        let mut st = a.audio.lock().unwrap();
        (st.device, st.mode, st.running) = ("Simulated DualSense".into(), "simulated".into(), true);
    }
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let scene = *a.scene.lock().unwrap();
        h.render(&scene, &a.tuning(), &mut buf);
        a.audio.lock().unwrap().fit(std::mem::take(&mut h.over));
    }
}

fn connect() -> Option<Box<dyn Controller>> {
    if app().sim {
        return Some(Box::new(Sim { start: Instant::now(), echo: 0 }));
    }
    #[cfg(windows)]
    return win::connect();
    #[cfg(not(windows))]
    None
}

// ---------- The control loop ----------

/// A job being played.
struct Playing {
    job: Job,
    started: Instant,
    fired: u8,
    derive: Derive,
    /// Tones: which one, and the accelerometer while it plays.
    tone: (usize, Vec<[f32; 3]>),
}

impl Playing {
    fn new(job: Job) -> Playing {
        let limit = match job.what {
            What::Stretch(i) => STRETCHES[i].limit(),
            _ => 5.5,
        };
        let mut derive = Derive::default();
        derive.limit = Limit(limit);
        Playing { started: Instant::now() + Duration::from_secs_f32(job.pause), job, fired: 0, derive, tone: (0, vec![]) }
    }

    /// Set the scene for now. Returns false once it's over, and the trigger telemetry if it has any.
    fn step(&mut self, scene: &mut Scene, input: &Input) -> (bool, Option<feel::Telemetry>) {
        if Instant::now() < self.started {
            Clip::quiet(scene);
            return (true, None);
        }
        let x = self.started.elapsed().as_secs_f32();
        if x > self.job.what.length() {
            Clip::quiet(scene);
            return (false, None);
        }
        match self.job.what {
            What::Clip(c) => {
                c.apply(x, scene, &mut self.fired);
                (true, None)
            }
            What::Stretch(i) => {
                // Only the newest physics frame at each tick, as the app will see ACE (ADR 0001).
                let st = &STRETCHES[i];
                let f = st.frame(((x / FRAME) as usize).min(st.frames() - 1));
                let before = self.derive.scene;
                self.derive.update(&f);
                follow_scene(scene, &before, &self.derive.scene);
                (true, Some(f.telemetry()))
            }
            What::Tones => {
                Clip::quiet(scene);
                let (i, at) = ((x / TONE_STEP) as usize, x % TONE_STEP);
                if i != self.tone.0 {
                    self.tone = (i, vec![]);
                }
                if at < TONE_ON {
                    scene.test_hz = TONES[i.min(TONES.len() - 1)];
                }
                // The sound arrives about 60 ms late; let the actuators settle too.
                if at > 0.15 && at < TONE_ON + 0.04 {
                    self.tone.1.push(input.accel.map(|v| v as f32 / 8192.0));
                } else if at >= TONE_ON + 0.04 && !self.tone.1.is_empty() {
                    let a = std::mem::take(&mut self.tone.1);
                    let n = a.len() as f32;
                    let rms: f32 = (0..3)
                        .map(|k| {
                            let mean = a.iter().map(|v| v[k]).sum::<f32>() / n;
                            a.iter().map(|v| (v[k] - mean).powi(2)).sum::<f32>() / n
                        })
                        .sum();
                    app().tones.lock().unwrap().push((TONES[i], rms.sqrt()));
                }
                (true, None)
            }
        }
    }
}

/// Take over `now`, adding its new shifts and hits to the counters the grips already follow.
fn follow_scene(scene: &mut Scene, before: &Scene, now: &Scene) {
    let shifts = scene.shifts + now.shifts.wrapping_sub(before.shifts);
    let hits = scene.hits + now.hits.wrapping_sub(before.hits);
    *scene = Scene { shifts, hits, ..*now };
}

/// Runs once per input report (250 a second): what the grips play, the triggers and rumble.
fn control_loop() {
    let a = app();
    let mut feel = feel::Feel::default();
    let params = feel::Params { steps: feel::Steps::Fine, ..feel::Params::default() };
    let mut rumble = Rumble::default();
    let mut live_before = Scene::default();
    let mut playing = None::<Playing>;
    let mut log = Vec::<String>::new();
    // The surface under the car, when it started, and whether it has been said aloud.
    let mut ground = (Surface::default(), Instant::now(), false);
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
        let (mut tag, mut other, mut reclaims) = (0u32, 0u32, 0u32);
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
            if input.mute && !prev.mute {
                press_mute();
            }
            let s = a.settings.lock().unwrap().clone();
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

            // --- What the grips play: a job from the page, or ACE.
            if a.stop.swap(false, SeqCst) {
                playing = None;
            }
            if playing.is_none() {
                if let Some(job) = a.queue.lock().unwrap().pop_front() {
                    if !job.say.is_empty() {
                        say(job.say);
                    }
                    playing = Some(Playing::new(job));
                }
                *a.job_tuning.lock().unwrap() = playing.as_ref().and_then(|p| p.job.tuning);
                if playing.as_ref().is_some_and(|p| p.job.what == What::Tones) {
                    a.tones.lock().unwrap().clear();
                }
            }
            let live = a.live.lock().unwrap().clone();
            let mut tele = None;
            let scene = {
                let mut scene = a.scene.lock().unwrap();
                if let Some(p) = playing.as_mut() {
                    let (go_on, t) = p.step(&mut scene, &input);
                    tele = t;
                    if !go_on {
                        playing = None;
                    }
                } else if s.live {
                    follow_scene(&mut scene, &live_before, &live.scene);
                    tele = live.tele;
                } else {
                    Clip::quiet(&mut scene);
                }
                *scene
            };
            live_before = live.scene;
            let t = a.tuning();
            a.haptics_on.store(s.output == Output::Haptics, SeqCst);
            let (surface, change) = match playing.as_ref() {
                Some(p) => (p.derive.surface(), p.derive.change()),
                None => (live.surface, live.change),
            };
            // Keep a list of the surfaces crossed, to learn which is which while driving ACE.
            if surface.kind != ground.0.kind {
                let long = ground.1.elapsed().as_secs_f32();
                if ground.0.kind != Kind::Track && long > 0.3 {
                    note(&mut log, format!("{:?} for {long:.1} s: {:.2} every {:.2} m", ground.0.kind, ground.0.height, ground.0.length));
                }
                ground = (surface, Instant::now(), false);
            } else {
                ground.0 = surface;
                if s.say_surface && !ground.2 && surface.kind != Kind::Track && ground.1.elapsed() > Duration::from_millis(300) {
                    ground.2 = true;
                    say(match surface.kind {
                        Kind::LowKerb => "low kerb",
                        Kind::Kerb => "kerb",
                        Kind::OffTrack => "off track",
                        _ => "unknown surface",
                    });
                }
            }

            // --- Triggers: the feel chosen in issue #9.
            let (l2, r2) = (input.l2 as f32 / 255.0, input.r2 as f32 / 255.0);
            let (left, right) = if s.triggers {
                let o = feel.step(&params, &tele.unwrap_or_default(), l2, r2, dt);
                (o.left.effect, o.right.effect)
            } else {
                feel.reset();
                (OFF, OFF)
            };
            // With rumble flags in the report, the motors play and haptics are muted.
            let (motors, heavy) = rumble.step(&scene, &t, dt);
            let rumbling = s.output == Output::Rumble || (s.output == Output::Haptics && heavy);
            let report = Out::new(left, right, rumbling.then_some(motors));

            // Write on change, after another program's write, and at least once a second: rumble
            // stops by itself about 5.5 s after the last report (issue #8).
            if reclaim || last_sent != Some(report.bytes()) || last_write.elapsed() > Duration::from_secs(1) {
                tag = tag.wrapping_add(1);
                if let Err(e) = pad.write(&Out { tag: TAG | (tag & !TAG_MASK), ..report }) {
                    note(&mut log, format!("write failed: {e}"));
                    break;
                }
                (last_sent, last_write) = (Some(report.bytes()), Instant::now());
            }

            // --- The page.
            let q = a.quiz.lock().unwrap();
            let (front, rear) = synth::axle_levels(&t, &scene);
            let hidden = q.question.is_some();
            let mut v = a.view.lock().unwrap();
            *v = View {
                controller: if a.sim { "simulated".into() } else { "connected".into() },
                telemetry: if s.live { live.status.clone() } else { "not following ACE".into() },
                audio: a.audio.lock().unwrap().clone(),
                triggers_read: effects(input.effect),
                other_writers: other,
                reclaims,
                motors: if rumbling && !hidden { motors } else { (0, 0) },
                scene: if hidden { Scene::default() } else { scene },
                front: if hidden { 0.0 } else { front },
                rear: if hidden { 0.0 } else { rear },
                engine: if hidden { (0.0, 0.0) } else { synth::engine_target(&t, &scene) },
                limit: match playing.as_ref() {
                    Some(p) => p.derive.limit.0,
                    None => live.limit,
                },
                surface,
                change,
                playing: match (&playing, &q.question) {
                    (Some(p), Some(_)) => format!("version {}", p.job.say),
                    (Some(p), None) => p.job.what.name(),
                    (None, _) => String::new(),
                },
                progress: playing.as_ref().map_or(0.0, |p| p.started.elapsed().as_secs_f32() / p.job.what.length()),
                question: match &q.question {
                    Some(q) if playing.is_none() && a.queue.lock().unwrap().is_empty() => q.names.len(),
                    _ => 0,
                },
                reveal: q.reveal.clone(),
                tally: q.tally.clone(),
                tones: a.tones.lock().unwrap().clone(),
                settings: Some(s.clone()),
                log: log.clone(),
            };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---------- The page ----------

/// Play these instead of whatever is playing now.
fn play(jobs: Vec<Job>, question: Option<Question>) {
    let a = app();
    let mut q = a.quiz.lock().unwrap();
    (q.question, q.reveal) = (question, String::new());
    *a.queue.lock().unwrap() = jobs.into();
    a.stop.store(true, SeqCst);
}

/// Play every version of one effect in random order, for the player to pick the best.
fn start_blind(what: What, field: &str) {
    let Some((field, about, versions)) = choice(field) else { return };
    let t = app().settings.lock().unwrap().tuning;
    let mut order: Vec<_> = versions.to_vec();
    for i in (1..order.len()).rev() {
        order.swap(i, (random() * (i + 1) as f32) as usize);
        // Let the clock move on, or the random numbers would be nearly the same.
        std::thread::sleep(Duration::from_millis(3));
    }
    let jobs = order.iter().zip(["A", "B", "C"]).map(|(v, say)| Job { what, tuning: Some(with(&t, field, v.0)), say, pause: 0.8 });
    let question = Question { about: format!("{about}, {}", what.name()), names: order.iter().map(|v| v.1).collect() };
    play(jobs.collect(), Some(question));
}

fn answer(choice: &str) {
    let mut q = app().quiz.lock().unwrap();
    let Some(Question { about, names }) = q.question.take() else { return };
    let picked = ["A", "B", "C"].iter().position(|&c| c == choice).and_then(|i| names.get(i)).copied().unwrap_or("no difference");
    if !q.tally.iter().any(|t| t.about == about) {
        q.tally.push(Tally { about: about.clone(), votes: vec![] });
    }
    let votes = &mut q.tally.iter_mut().find(|t| t.about == about).unwrap().votes;
    match votes.iter_mut().find(|v| v.0 == picked) {
        Some(v) => v.1 += 1,
        None => votes.push((picked, 1)),
    }
    let list: Vec<_> = ["A", "B", "C"].iter().zip(&names).map(|(l, n)| format!("{l} was {n}")).collect();
    q.reveal = format!("You picked {picked}. {}", list.join(", "));
}

#[derive(Deserialize)]
struct Arg {
    #[serde(default)]
    what: Option<What>,
    #[serde(default)]
    field: String,
    #[serde(default)]
    choice: String,
}

fn serve(addr: &str) {
    let server = tiny_http::Server::http(addr).expect("the port is busy: is the prototype already running?");
    let header = |v: String, kind: &str| {
        let h = format!("Content-Type: {kind}; charset=utf-8");
        tiny_http::Response::from_string(v).with_header(h.parse::<tiny_http::Header>().unwrap())
    };
    for mut req in server.incoming_requests() {
        let mut body = String::new();
        let _ = req.as_reader().read_to_string(&mut body);
        let a = app();
        let arg = serde_json::from_str::<Arg>(&body).ok();
        let mut reply = serde_json::json!({});
        match req.url() {
            "/" => {
                let _ = req.respond(header(PAGE.into(), "text/html"));
                continue;
            }
            "/state" => reply = serde_json::to_value(&*a.view.lock().unwrap()).unwrap(),
            "/stretches" => reply = STRETCHES.iter().map(|s| [s.name, s.about]).collect(),
            "/settings" if body.is_empty() => reply = serde_json::to_value(&*a.settings.lock().unwrap()).unwrap(),
            "/settings" => match serde_json::from_str::<Settings>(&body) {
                Ok(new) => *a.settings.lock().unwrap() = new,
                Err(e) => reply = serde_json::json!({ "error": e.to_string() }),
            },
            "/play" => {
                if let Some(what) = arg.and_then(|a| a.what).filter(valid) {
                    play(vec![Job { what, tuning: None, say: "", pause: 0.0 }], None);
                }
            }
            "/blind" => {
                if let Some(a) = arg
                    && let Some(what) = a.what.filter(valid)
                {
                    start_blind(what, &a.field);
                }
            }
            "/choices" => reply = serde_json::to_value(CHOICES).unwrap(),
            "/answer" => answer(&arg.map(|a| a.choice).unwrap_or_default()),
            "/stop" => play(vec![], None),
            _ => reply = serde_json::json!({ "error": "not found" }),
        }
        let _ = req.respond(header(reply.to_string(), "application/json"));
    }
}

fn valid(w: &What) -> bool {
    !matches!(w, What::Stretch(i) if *i >= STRETCHES.len())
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
        live: Mutex::new(LiveState { status: "not started".into(), limit: 5.5, ..LiveState::default() }),
        audio: Mutex::new(AudioStatus::default()),
        haptics_on: AtomicBool::new(true),
        queue: Mutex::new(VecDeque::new()),
        stop: AtomicBool::new(false),
        job_tuning: Mutex::new(None),
        tones: Mutex::new(vec![]),
        quiz: Mutex::new(Quiz::default()),
        view: Mutex::new(View::default()),
        voice: Mutex::new(None),
    });

    println!("PROTOTYPE for issue #17: how the grip haptics feel. Throwaway code.");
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
    let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).map_or("8739", |p| p.as_str());
    let addr = format!("127.0.0.1:{port}");
    let url = format!("http://{addr}");
    println!("Open {url}. Close this window to quit; the triggers are released.");
    #[cfg(windows)]
    win::open_browser(&url);
    serve(&addr);
}
