//! PROTOTYPE, throwaway. Answers issue #19: are an engine layer and separate front and rear slides
//! worth having on the grips in v1, and if so, roughly what do they feel like?
//!
//! Run `grip-layers.exe`. It opens a page at http://127.0.0.1:8738 where you can feel made-up events
//! and 22-second stretches of real drives, compare two setups blind, guess front from rear, and then
//! drive ACE and switch with the controller's mute button. Built on issue #10's haptics prototype.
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
use synth::{Clip, Engine, Rumble, Scene, Slides, Tuning};
use tele::{Derive, FPS, Limit, STRETCHES};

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

/// What the controller's mute button steps through, for switching while driving.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Mute {
    Engine,
    Slides,
    Output,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Follow ACE. Otherwise only what the page plays is felt.
    live: bool,
    output: Output,
    mute: Mute,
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
            mute: Mute::Slides,
            audio_mode: AudioMode::ExclusiveEvents,
            poll_periods: 2,
            tuning: Tuning { engine_mode: Engine::Hum, slides_mode: Slides::Separate, ..Tuning::default() },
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
}

/// What ACE's telemetry turns into.
#[derive(Clone, Default)]
pub struct LiveState {
    pub tele: Option<feel::Telemetry>,
    pub status: String,
    pub scene: Scene,
    pub limit: f32,
}

type Setup = (Engine, Slides);

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum What {
    /// A made-up event, and how far past the limit it goes.
    Clip(Clip, f32),
    /// One of `STRETCHES`.
    Stretch(usize),
}

impl What {
    fn name(self) -> &'static str {
        match self {
            What::Clip(c, _) => c.name(),
            What::Stretch(i) => STRETCHES[i].name,
        }
    }
    fn length(self) -> f32 {
        match self {
            What::Clip(c, _) => c.length(),
            What::Stretch(i) => STRETCHES[i].seconds(),
        }
    }
}

/// Something to play, with a pause first and perhaps a setup other than the page's.
struct Job {
    what: What,
    setup: Option<Setup>,
    say: &'static str,
    pause: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Compare {
    /// No engine against the chosen engine style.
    Engine,
    SingleSeparate,
    SeparateBoth,
}

/// A question waiting for an answer.
#[derive(Clone)]
enum Question {
    Ab { about: String, names: [&'static str; 2] },
    Axle { rear: bool },
}

#[derive(Clone, Default, Serialize)]
struct AbTally {
    about: String,
    votes: Vec<(&'static str, u32)>,
}

#[derive(Clone, Default, Serialize)]
struct AxleTally {
    front_right: u32,
    front_wrong: u32,
    rear_right: u32,
    rear_wrong: u32,
    unsure: u32,
}

#[derive(Default)]
struct Quiz {
    question: Option<Question>,
    ab: Vec<AbTally>,
    axle: AxleTally,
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
    /// The setup of the job playing now, if it has its own.
    setup: Mutex<Option<Setup>>,
    quiz: Mutex<Quiz>,
    view: Mutex<View>,
    voice: Mutex<Option<std::sync::mpsc::Sender<String>>>,
}

impl App {
    /// The page's tuning, with the playing job's setup on top.
    pub fn tuning(&self) -> Tuning {
        let mut t = self.settings.lock().unwrap().tuning;
        if let Some((e, s)) = *self.setup.lock().unwrap() {
            (t.engine_mode, t.slides_mode) = (e, s);
        }
        t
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

fn engine_name(e: Engine) -> &'static str {
    match e {
        Engine::Off => "engine off",
        Engine::Hum => "engine hum",
        Engine::Growl => "engine growl",
        Engine::Build => "engine build",
    }
}

fn slides_name(s: Slides) -> &'static str {
    match s {
        Slides::Single => "single slide",
        Slides::Separate => "separate slides",
        Slides::Both => "both slides",
    }
}

/// Step whatever the mute button controls, and say the new choice aloud.
fn press_mute() {
    let mut s = app().settings.lock().unwrap();
    let text = match s.mute {
        Mute::Engine => {
            s.tuning.engine_mode = match s.tuning.engine_mode {
                Engine::Off => Engine::Hum,
                Engine::Hum => Engine::Growl,
                Engine::Growl => Engine::Build,
                Engine::Build => Engine::Off,
            };
            engine_name(s.tuning.engine_mode)
        }
        Mute::Slides => {
            s.tuning.slides_mode = match s.tuning.slides_mode {
                Slides::Single => Slides::Separate,
                Slides::Separate => Slides::Both,
                Slides::Both => Slides::Single,
            };
            slides_name(s.tuning.slides_mode)
        }
        Mute::Output => {
            s.output = match s.output {
                Output::Haptics => Output::Rumble,
                Output::Rumble => Output::Off,
                Output::Off => Output::Haptics,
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
    /// The setup being felt. Hidden while a question is open, so the page can't give it away.
    setup: String,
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
    playing: String,
    progress: f32,
    question: &'static str,
    reveal: String,
    ab: Vec<AbTally>,
    axle: AxleTally,
    settings_version: (Option<Engine>, Option<Slides>, Option<Output>),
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
    frame: usize,
}

impl Playing {
    fn new(job: Job) -> Playing {
        let limit = match job.what {
            What::Stretch(i) => STRETCHES[i].limit(),
            _ => 5.5,
        };
        let mut derive = Derive::default();
        derive.limit = Limit(limit);
        Playing { started: Instant::now() + Duration::from_secs_f32(job.pause), job, fired: 0, derive, frame: 0 }
    }

    /// Set the scene for now. Returns false once it's over, and the trigger telemetry if it has any.
    fn step(&mut self, scene: &mut Scene) -> (bool, Option<feel::Telemetry>) {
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
            What::Clip(c, strength) => {
                c.apply(x, 120.0, strength, scene, &mut self.fired);
                (true, None)
            }
            What::Stretch(i) => {
                // Every physics frame since the last tick, as if ACE were running.
                let st = &STRETCHES[i];
                let to = ((x * FPS) as usize).min(st.frames() - 1);
                let before = self.derive.scene;
                while self.frame < to {
                    self.frame += 1;
                    self.derive.update(&st.frame(self.frame), 1.0 / FPS);
                }
                follow_scene(scene, &before, &self.derive.scene);
                (true, Some(st.frame(self.frame).telemetry()))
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
                *a.setup.lock().unwrap() = playing.as_ref().and_then(|p| p.job.setup);
            }
            let live = a.live.lock().unwrap().clone();
            let mut tele = None;
            let scene = {
                let mut scene = a.scene.lock().unwrap();
                if let Some(p) = playing.as_mut() {
                    let (go_on, t) = p.step(&mut scene);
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

            // --- Triggers: the feel chosen in issue #9.
            let (l2, r2) = (input.l2 as f32 / 255.0, input.r2 as f32 / 255.0);
            let (left, right) = if s.triggers {
                let o = feel.step(&params, &tele.unwrap_or_default(), l2, r2, dt);
                (o.left.effect, o.right.effect)
            } else {
                feel.reset();
                (OFF, OFF)
            };
            let motors = rumble.step(&scene, &t, dt);
            let report = Out::new(left, right, (s.output == Output::Rumble).then_some(motors));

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
                setup: if hidden { "hidden until you answer".into() } else { format!("{}, {}", engine_name(t.engine_mode), slides_name(t.slides_mode)) },
                audio: a.audio.lock().unwrap().clone(),
                triggers_read: effects(input.effect),
                other_writers: other,
                reclaims,
                motors: if s.output == Output::Rumble { motors } else { (0, 0) },
                scene: if hidden { Scene::default() } else { scene },
                front: if hidden { 0.0 } else { front },
                rear: if hidden { 0.0 } else { rear },
                engine: if hidden { (0.0, 0.0) } else { synth::engine_target(&t, &scene) },
                limit: match playing.as_ref() {
                    Some(p) => p.derive.limit.0,
                    None => live.limit,
                },
                playing: match (&playing, &q.question) {
                    (Some(p), Some(Question::Ab { .. })) => format!("{}: {}", p.job.say, p.job.what.name()),
                    (Some(_), Some(Question::Axle { .. })) => "front or rear?".into(),
                    (Some(p), None) => p.job.what.name().into(),
                    (None, _) => String::new(),
                },
                progress: playing.as_ref().map_or(0.0, |p| p.started.elapsed().as_secs_f32() / p.job.what.length()),
                question: match &q.question {
                    _ if playing.is_some() || !a.queue.lock().unwrap().is_empty() => "",
                    Some(Question::Ab { .. }) => "ab",
                    Some(Question::Axle { .. }) => "axle",
                    None => "",
                },
                reveal: q.reveal.clone(),
                ab: q.ab.clone(),
                axle: q.axle.clone(),
                settings_version: (Some(s.tuning.engine_mode), Some(s.tuning.slides_mode), Some(s.output)),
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

fn start_ab(what: What, compare: Compare) {
    let t = app().settings.lock().unwrap().tuning;
    let (e, s) = (t.engine_mode, t.slides_mode);
    let on = if e == Engine::Off { Engine::Hum } else { e };
    let (about, mut pair) = match compare {
        Compare::Engine => ("engine", [((Engine::Off, s), "engine off"), ((on, s), engine_name(on))]),
        Compare::SingleSeparate => ("slides", [((e, Slides::Single), "single"), ((e, Slides::Separate), "separate")]),
        Compare::SeparateBoth => ("slides", [((e, Slides::Separate), "separate"), ((e, Slides::Both), "both")]),
    };
    if random() < 0.5 {
        pair.swap(0, 1);
    }
    let job = |i: usize, say| Job { what, setup: Some(pair[i].0), say, pause: 0.8 };
    let about = format!("{}, {about}", what.name());
    play(vec![job(0, "A"), job(1, "B")], Some(Question::Ab { about, names: [pair[0].1, pair[1].1] }));
}

/// Play a front or a rear slide of random strength, for the player to name.
fn start_axle() {
    let t = app().settings.lock().unwrap().tuning;
    let rear = random() < 0.5;
    // Let the clock move on, or both random numbers would be nearly the same.
    std::thread::sleep(Duration::from_millis(3));
    let what = What::Clip(if rear { Clip::Rear } else { Clip::Front }, 0.6 + 0.4 * random());
    let slides = if t.slides_mode == Slides::Both { Slides::Both } else { Slides::Separate };
    play(vec![Job { what, setup: Some((t.engine_mode, slides)), say: "", pause: 0.4 }], Some(Question::Axle { rear }));
}

fn answer(choice: &str) {
    let mut q = app().quiz.lock().unwrap();
    match q.question.take() {
        Some(Question::Ab { about, names }) => {
            let picked = match choice {
                "A" => names[0],
                "B" => names[1],
                _ => "no difference",
            };
            let i = q.ab.iter().position(|t| t.about == about).unwrap_or_else(|| {
                q.ab.push(AbTally { about: about.clone(), votes: vec![] });
                q.ab.len() - 1
            });
            match q.ab[i].votes.iter_mut().find(|v| v.0 == picked) {
                Some(v) => v.1 += 1,
                None => q.ab[i].votes.push((picked, 1)),
            }
            q.reveal = format!("A was {}, B was {}", names[0], names[1]);
        }
        Some(Question::Axle { rear }) => {
            let t = &mut q.axle;
            match (choice, rear) {
                ("Front", false) => t.front_right += 1,
                ("Rear", true) => t.rear_right += 1,
                ("Rear", false) => t.front_wrong += 1,
                ("Front", true) => t.rear_wrong += 1,
                _ => t.unsure += 1,
            }
            q.reveal = format!("It was the {}", if rear { "rear" } else { "front" });
        }
        None => {}
    }
}

#[derive(Deserialize)]
struct Arg {
    #[serde(default)]
    what: Option<What>,
    #[serde(default)]
    compare: Option<Compare>,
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
                    play(vec![Job { what, setup: None, say: "", pause: 0.0 }], None);
                }
            }
            "/ab" => {
                if let Some((what, compare)) = arg.and_then(|a| Some((a.what.filter(valid)?, a.compare?))) {
                    start_ab(what, compare);
                }
            }
            "/axle" => start_axle(),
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
        setup: Mutex::new(None),
        quiz: Mutex::new(Quiz::default()),
        view: Mutex::new(View::default()),
        voice: Mutex::new(None),
    });

    println!("PROTOTYPE for issue #19: engine layer and separate slides. Throwaway code.");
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
