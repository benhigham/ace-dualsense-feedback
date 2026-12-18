//! Grip feedback, from issue #10, with an engine layer and separate front and rear slides added
//! for issue #19: the same scene played as full haptics or as rumble.
//!
//! Pure: no Windows, no clocks. A `Scene` says what the car is doing; `Haptics` turns it into
//! audio for the two grip actuators (48 kHz, left and right), `Rumble` into the two motor
//! strengths of the controller's rumble emulation. This is the part meant to outlive the prototype.

use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const RATE: f32 = 48_000.0;

/// What the grips should be saying right now. Strengths are 0 to 1.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub speed_kmh: f32,
    /// Kerb strength under the left and the right wheels.
    pub kerb: [f32; 2],
    /// Road texture.
    pub road: f32,
    /// Tyres sliding, as one value for the whole car.
    pub slide: f32,
    /// How far each axle's slip angle is towards the car's grip limit: 1 is at the limit.
    pub front: f32,
    pub rear: f32,
    pub rpm: f32,
    pub max_rpm: f32,
    pub gas: f32,
    /// Counters: each step up starts one thump.
    pub shifts: u32,
    pub shift_strength: f32,
    pub hits: u32,
    pub hit_strength: f32,
    /// Where the hit came from: -1 left, 0 straight on, +1 right.
    pub hit_side: f32,
    /// ACE's own vibration waveforms, -1 to +1, latest values: kerb, slip, road, ABS.
    pub ace: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    /// Kerb, road and slide made by us from the scene's strengths.
    Ours,
    /// ACE's waveforms played as they are, plus our shifts and hits (ACE publishes none).
    Ace,
}

/// The engine layer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Engine {
    Off,
    /// A smooth hum at crankshaft speed, always there, stronger with throttle.
    Hum,
    /// The same with a throb at half that speed and some grit under power: rougher, more engine-like.
    Growl,
    /// Silent until the revs are high, then builds towards the redline.
    Build,
}

/// How sliding tyres are felt.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Slides {
    /// One effect for the whole car, as in issue #10.
    Single,
    /// Front and rear as different textures, instead of the single one.
    Separate,
    /// The single effect, with front and rear on top.
    Both,
}

/// When an axle's slide starts to be felt and when it's at full strength, in shares of the limit.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Range {
    pub from: f32,
    pub full: f32,
}
impl Range {
    fn level(self, x: f32) -> f32 {
        ((x - self.from) / (self.full - self.from).max(0.01)).clamp(0.0, 1.0)
    }
}

/// One effect's settings, shared by both outputs where it makes sense.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    /// Haptics level, 0 to 1 (and a little over, to push quiet effects).
    pub haptics: f32,
    /// Rumble level, 0 to 1.
    pub rumble: f32,
    /// The main frequency of the haptic signal, in Hz. Its meaning per effect is in `Tuning`.
    pub hz: f32,
    /// How long a thump lasts, in ms (shift and hit only).
    pub ms: f32,
}

impl Default for Effect {
    fn default() -> Self {
        Effect { haptics: 0.6, rumble: 0.6, hz: 60.0, ms: 60.0 }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub master: f32,
    pub source: Source,
    /// Kerb: `hz` is the carrier inside each bump. Bumps come at speed / `kerb_spacing_m`.
    pub kerb: Effect,
    pub kerb_spacing_m: f32,
    /// Road: `hz` is where the noise is cut off.
    pub road: Effect,
    /// Slide: `hz` is the centre of the scrub; it judders at `slide_judder_hz`.
    pub slide: Effect,
    pub slide_judder_hz: f32,
    /// Upshift thump.
    pub shift: Effect,
    /// Collision.
    pub hit: Effect,
    /// Gains for ACE's waveforms: kerb, slip, road, ABS. ABS is 0: it belongs to the brake trigger.
    pub ace_gain: [f32; 4],
    pub engine_mode: Engine,
    pub slides_mode: Slides,
    /// Engine: `hz` is the tone at the redline. It falls in step with the revs.
    pub engine: Effect,
    /// Engine level with the throttle closed, as a share of full throttle.
    pub engine_coast: f32,
    /// Build: share of the redline where it starts.
    pub engine_from: f32,
    /// How far the engine gives way to kerbs, slides, shifts and hits: 1 is completely.
    pub engine_duck: f32,
    /// Front slide: a fine, fast buzz at `hz`, chattering at `front_chatter_hz`.
    pub front: Effect,
    pub front_chatter_hz: f32,
    pub front_range: Range,
    /// Rear slide: slow and heavy, around `hz`, lurching at `rear_judder_hz`.
    pub rear: Effect,
    pub rear_judder_hz: f32,
    pub rear_range: Range,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            master: 0.8,
            source: Source::Ours,
            kerb: Effect { haptics: 0.8, rumble: 0.8, hz: 80.0, ms: 0.0 },
            kerb_spacing_m: 1.0,
            road: Effect { haptics: 0.25, rumble: 0.15, hz: 90.0, ms: 0.0 },
            slide: Effect { haptics: 0.5, rumble: 0.45, hz: 180.0, ms: 0.0 },
            slide_judder_hz: 19.0,
            shift: Effect { haptics: 0.9, rumble: 0.8, hz: 45.0, ms: 70.0 },
            hit: Effect { haptics: 1.0, rumble: 1.0, hz: 35.0, ms: 350.0 },
            ace_gain: [1.2, 0.6, 0.4, 0.0],
            engine_mode: Engine::Off,
            slides_mode: Slides::Single,
            engine: Effect { haptics: 0.16, rumble: 0.0, hz: 115.0, ms: 0.0 },
            engine_coast: 0.4,
            engine_from: 0.75,
            engine_duck: 0.8,
            front: Effect { haptics: 0.45, rumble: 0.4, hz: 170.0, ms: 0.0 },
            front_chatter_hz: 32.0,
            front_range: Range { from: 0.8, full: 1.15 },
            rear: Effect { haptics: 0.8, rumble: 0.6, hz: 58.0, ms: 0.0 },
            rear_judder_hz: 9.0,
            rear_range: Range { from: 0.8, full: 2.0 },
        }
    }
}

/// Bump rate over a kerb, in bumps a second. Slow cars still get a few bumps.
fn kerb_rate(t: &Tuning, s: &Scene) -> f32 {
    (s.speed_kmh.max(20.0) / 3.6 / t.kerb_spacing_m.max(0.1)).min(60.0)
}

/// Front and rear slide strength, 0 to 1. Both 0 when slides are felt as one effect.
pub fn axle_levels(t: &Tuning, s: &Scene) -> (f32, f32) {
    if t.slides_mode == Slides::Single {
        return (0.0, 0.0);
    }
    (t.front_range.level(s.front), t.rear_range.level(s.rear))
}

/// The engine's tone in Hz and its strength before ducking.
pub fn engine_target(t: &Tuning, s: &Scene) -> (f32, f32) {
    // Below 300 rpm the engine is off, or the telemetry is fading.
    if t.engine_mode == Engine::Off || s.rpm < 300.0 || s.max_rpm < 1000.0 {
        return (t.engine.hz * 0.2, 0.0);
    }
    // A bad downshift can take the revs far past the redline.
    let revs = (s.rpm / s.max_rpm).clamp(0.05, 1.1);
    let gas = t.engine_coast + (1.0 - t.engine_coast) * s.gas.clamp(0.0, 1.0);
    let level = match t.engine_mode {
        Engine::Build => ((revs - t.engine_from) / (1.0 - t.engine_from).max(0.01)).clamp(0.0, 1.0).powi(2) * 2.0,
        _ => 1.0,
    };
    (t.engine.hz * revs, level * gas)
}

/// One sample of a sine whose phase runs on between calls.
fn tone(phase: &mut f32, hz: f32) -> f32 {
    *phase = (*phase + hz / RATE).fract();
    (TAU * *phase).sin()
}

fn side_gains(side: f32) -> [f32; 2] {
    // A hit from the right is felt mostly on the right, but still on both.
    [1.0 - 0.6 * side.max(0.0), 1.0 + 0.6 * side.min(0.0)]
}

/// Cheap white noise, -1 to 1.
#[derive(Clone, Copy)]
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// One-pole low-pass.
#[derive(Clone, Copy, Default)]
struct Lp(f32);
impl Lp {
    fn run(&mut self, x: f32, hz: f32) -> f32 {
        let a = 1.0 - (-TAU * hz / RATE).exp();
        self.0 += a * (x - self.0);
        self.0
    }
}

/// Band-pass biquad (RBJ, constant peak gain).
#[derive(Clone, Copy, Default)]
struct Bp {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}
impl Bp {
    fn run(&mut self, x: f32, hz: f32, q: f32) -> f32 {
        let w = TAU * hz / RATE;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let (b0, b2, a1, a2) = (alpha / a0, -alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
        let y = b0 * x + b2 * self.x2 - a1 * self.y1 - a2 * self.y2;
        (self.x2, self.x1, self.y2, self.y1) = (self.x1, x, self.y1, y);
        y
    }
}

/// Follows a target slowly enough to avoid clicks: about 10 ms.
#[derive(Clone, Copy, Default)]
struct Smooth(f32);
impl Smooth {
    fn run(&mut self, target: f32) -> f32 {
        self.0 += (target - self.0) * (1.0 / (0.010 * RATE));
        self.0
    }
}

/// A one-shot: time since it started, in samples, or None.
#[derive(Clone, Copy, Default)]
struct Shot {
    seen: u32,
    at: Option<u32>,
}
impl Shot {
    /// Restart when the counter moves. The first call only learns the counter.
    fn watch(&mut self, counter: u32, primed: bool) {
        if counter != self.seen {
            self.seen = counter;
            if primed {
                self.at = Some(0);
            }
        }
    }
    fn tick(&mut self, len: u32) -> Option<f32> {
        let n = self.at?;
        if n >= len {
            self.at = None;
            return None;
        }
        self.at = Some(n + 1);
        Some(n as f32 / RATE)
    }
}

/// Full haptics: audio for the left and right actuators.
#[derive(Clone, Default)]
pub struct Haptics {
    primed: bool,
    noise: Option<Noise>,
    kerb_phase: f32,
    kerb: [Smooth; 2],
    road: [Smooth; 1],
    road_lp: [[Lp; 2]; 2],
    slide: Smooth,
    slide_bp: [Bp; 2],
    judder: f32,
    shift: Shot,
    hit: Shot,
    front: Smooth,
    front_phase: [f32; 2],
    rear: Smooth,
    rear_bp: [Bp; 2],
    rear_phase: [f32; 2],
    engine: Smooth,
    engine_hz: Smooth,
    engine_phase: f32,
    engine_lp: Lp,
    duck: Smooth,
    ace_lp: [Lp; 4],
    ace_hp: [Lp; 4],
}

impl Haptics {
    /// Fill `out` with left/right samples, -1 to 1.
    pub fn render(&mut self, s: &Scene, t: &Tuning, out: &mut [[f32; 2]]) {
        let primed = self.primed;
        self.shift.watch(s.shifts, primed);
        self.hit.watch(s.hits, primed);
        self.primed = true;
        let noise = self.noise.get_or_insert(Noise(0x1234_5678));
        let rate = kerb_rate(t, s);
        let ours = t.source == Source::Ours;
        let speed = (s.speed_kmh / 150.0).clamp(0.2, 1.0);
        let single = t.slides_mode != Slides::Separate;
        let (front, rear) = axle_levels(t, s);
        let (engine_hz, engine_level) = engine_target(t, s);
        // What the engine gives way to. Road texture isn't in it: the two are both always there.
        let slide = if single { s.slide } else { 0.0 };
        let busy = s.kerb[0].max(s.kerb[1]).max(slide).max(front).max(rear);
        for frame in out.iter_mut() {
            let mut lr = [0.0f32; 2];
            if ours {
                // Kerb: a short damped knock at every bump, on the side that's on the kerb.
                self.kerb_phase = (self.kerb_phase + rate / RATE).fract();
                let tb = self.kerb_phase / rate;
                let knock = (TAU * t.kerb.hz * tb).sin() * (-tb / 0.012).exp();
                for side in 0..2 {
                    lr[side] += self.kerb[side].run(s.kerb[side]) * knock * t.kerb.haptics;
                }
                // Road: low rumbling noise, a little different on each side, louder with speed.
                let level = self.road[0].run(s.road) * t.road.haptics * speed;
                for side in 0..2 {
                    let n = noise.next();
                    let a = self.road_lp[side][0].run(n, t.road.hz);
                    let b = self.road_lp[side][1].run(a, t.road.hz);
                    // Two poles keep little of white noise's level at 90 Hz; make it back.
                    lr[side] += b * level * 12.0;
                }
                // Slide: a scrub around `hz`, juddering like ACE's own slip waveform.
                let level = self.slide.run(slide) * t.slide.haptics;
                self.judder = (self.judder + t.slide_judder_hz / RATE).fract();
                let judder = 0.6 + 0.4 * (TAU * self.judder).sin();
                for side in 0..2 {
                    lr[side] += self.slide_bp[side].run(noise.next(), t.slide.hz, 2.0) * level * judder * 10.0;
                }
            } else {
                // ACE's waveforms arrive about 333 times a second. Smooth the steps away, and
                // take out any offset so the actuators don't sit pushed to one side.
                let mut sum = [0.0f32; 2];
                for i in 0..4 {
                    let v = self.ace_lp[i].run(s.ace[i], 150.0);
                    let dc = self.ace_hp[i].run(v, 5.0);
                    let v = if i == 1 && !single { 0.0 } else { (v - dc) * t.ace_gain[i] };
                    if i == 0 {
                        // Kerb goes to the side that's on the kerb, if we know.
                        let k = s.kerb[0].max(s.kerb[1]);
                        let w = if k > 0.01 { [s.kerb[0] / k, s.kerb[1] / k] } else { [1.0, 1.0] };
                        sum[0] += v * w[0];
                        sum[1] += v * w[1];
                    } else {
                        sum[0] += v;
                        sum[1] += v;
                    }
                }
                lr = sum;
            }
            // Upshift: one low thump on both sides.
            if let Some(x) = self.shift.tick((t.shift.ms / 1000.0 * RATE) as u32) {
                let v = (TAU * t.shift.hz * x).sin() * (-x / (t.shift.ms / 1000.0 / 3.0)).exp();
                let v = v * s.shift_strength * t.shift.haptics;
                lr[0] += v;
                lr[1] += v;
            }
            // Collision: a hard knock with a crunch at the start, heavier on the side hit.
            if let Some(x) = self.hit.tick((t.hit.ms / 1000.0 * RATE) as u32) {
                let body = (TAU * t.hit.hz * x).sin() * 0.8;
                let crunch = noise.next() * (-x / 0.02).exp() * 0.6;
                let v = (body + crunch) * (-x / (t.hit.ms / 1000.0 / 4.0)).exp() * s.hit_strength * t.hit.haptics;
                let g = side_gains(s.hit_side);
                lr[0] += v * g[0];
                lr[1] += v * g[1];
            }
            // Front slide: a thin, quick buzz. Mostly a clean tone, so it can't be taken for road noise.
            let level = self.front.run(front) * t.front.haptics;
            if level > 1e-4 {
                let chatter = tone(&mut self.front_phase[0], t.front_chatter_hz);
                let gate = 0.35 + 0.65 * (chatter * 3.0).clamp(0.0, 1.0);
                let v = tone(&mut self.front_phase[1], t.front.hz) * gate * level;
                lr = lr.map(|x| x + v);
            }
            // Rear slide: low and uneven, in slow heavy lurches.
            let level = self.rear.run(rear) * t.rear.haptics;
            if level > 1e-4 {
                let lurch = 0.5 + 0.5 * tone(&mut self.rear_phase[0], t.rear_judder_hz);
                let body = tone(&mut self.rear_phase[1], t.rear.hz);
                for side in 0..2 {
                    let rough = self.rear_bp[side].run(noise.next(), t.rear.hz, 1.5) * 10.0;
                    lr[side] += (0.7 * body + 0.5 * rough) * (0.15 + 0.85 * lurch * lurch) * level;
                }
            }
            // Engine: the quietest layer. The phase runs on, so a change in revs never clicks.
            let busy = if self.shift.at.is_some() || self.hit.at.is_some() { 1.0 } else { busy };
            let duck = 1.0 - t.engine_duck * self.duck.run(busy);
            let hz = self.engine_hz.run(engine_hz);
            let level = self.engine.run(engine_level) * t.engine.haptics * duck;
            if level > 1e-4 {
                // The phase covers two turns of the crankshaft, so half orders repeat cleanly.
                self.engine_phase = (self.engine_phase + hz / 2.0 / RATE).fract();
                let x = TAU * self.engine_phase;
                let v = if t.engine_mode == Engine::Growl {
                    let grit = self.engine_lp.run(noise.next(), 200.0) * 4.0 * s.gas;
                    ((2.0 * x).sin() + 0.5 * (3.0 * x).sin()) * (0.75 + 0.45 * x.sin()) + 0.4 * grit
                } else {
                    (2.0 * x).sin()
                };
                lr = lr.map(|x| x + v * level);
            }
            *frame = lr.map(|v| (v * t.master).clamp(-1.0, 1.0));
        }
    }
}

/// Rumble: two motor strengths, updated about 250 times a second.
#[derive(Clone, Default)]
pub struct Rumble {
    primed: bool,
    kerb_phase: f32,
    shift: Option<f32>,
    hit: Option<f32>,
    rear_phase: f32,
    seen: [u32; 2],
    ace_env: [f32; 4],
}

impl Rumble {
    /// Returns (right motor, left motor), 0-255. The right one is the light, high-pitched motor.
    pub fn step(&mut self, s: &Scene, t: &Tuning, dt: f32) -> (u8, u8) {
        let counters = [s.shifts, s.hits];
        for (i, slot) in [&mut self.shift, &mut self.hit].into_iter().enumerate() {
            if counters[i] != self.seen[i] {
                self.seen[i] = counters[i];
                if self.primed {
                    *slot = Some(0.0);
                }
            }
        }
        self.primed = true;
        let mut lr = [0.0f32; 2]; // left (heavy), right (light)
        if t.source == Source::Ours {
            // Kerb: the motor on that side, switched on for half of each bump.
            self.kerb_phase = (self.kerb_phase + kerb_rate(t, s) * dt).fract();
            let on = if self.kerb_phase < 0.5 { 1.0 } else { 0.0 };
            lr[0] += s.kerb[0] * on * t.kerb.rumble;
            lr[1] += s.kerb[1] * on * t.kerb.rumble;
            // Road and slide: the light motor.
            lr[1] += s.road * t.road.rumble * (s.speed_kmh / 150.0).clamp(0.2, 1.0);
            if t.slides_mode != Slides::Separate {
                lr[1] += s.slide * t.slide.rumble;
            }
        } else {
            // ACE's waveforms as envelopes: the motors can only follow strength, not shape.
            for i in 0..4 {
                let a = s.ace[i].abs();
                self.ace_env[i] = if a > self.ace_env[i] { a } else { self.ace_env[i] * (-dt / 0.06).exp() };
            }
            let w = {
                let k = s.kerb[0].max(s.kerb[1]);
                if k > 0.01 { [s.kerb[0] / k, s.kerb[1] / k] } else { [1.0, 1.0] }
            };
            let kerb = self.ace_env[0] * t.ace_gain[0];
            lr[0] += kerb * w[0];
            lr[1] += kerb * w[1];
            lr[1] += self.ace_env[1] * t.ace_gain[1] + self.ace_env[2] * t.ace_gain[2] + self.ace_env[3] * t.ace_gain[3];
        }
        if let Some(x) = self.shift.as_mut() {
            *x += dt;
            if *x * 1000.0 > t.shift.ms {
                self.shift = None;
            } else {
                lr[0] += s.shift_strength * t.shift.rumble;
                lr[1] += s.shift_strength * t.shift.rumble * 0.5;
            }
        }
        if let Some(x) = self.hit.as_mut() {
            *x += dt;
            if *x * 1000.0 > t.hit.ms {
                self.hit = None;
            } else {
                let v = s.hit_strength * t.hit.rumble * (-*x / (t.hit.ms / 1000.0 / 3.0)).exp();
                let g = side_gains(s.hit_side);
                lr[0] += v * g[0];
                lr[1] += v * g[1];
            }
        }
        // Front slide on the light motor, rear on the heavy one, lurching. No engine: it needs haptics.
        let (front, rear) = axle_levels(t, s);
        self.rear_phase = (self.rear_phase + t.rear_judder_hz * dt).fract();
        lr[1] += front * t.front.rumble;
        lr[0] += rear * t.rear.rumble * if self.rear_phase < 0.6 { 1.0 } else { 0.4 };
        let m = |v: f32| ((v * t.master).clamp(0.0, 1.0) * 255.0).round() as u8;
        (m(lr[1]), m(lr[0]))
    }
}

/// A made-up event on the bench.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Clip {
    /// The front tyres go past their limit; the rears grip.
    Front,
    /// The rear steps out; the fronts grip.
    Rear,
    /// Understeer, a pause, then oversteer.
    FrontThenRear,
    /// Through the gears at full throttle, then off it.
    Revs,
}

impl Clip {
    pub fn name(self) -> &'static str {
        match self {
            Clip::Front => "front slide",
            Clip::Rear => "rear slide",
            Clip::FrontThenRear => "front, then rear",
            Clip::Revs => "through the gears",
        }
    }
    pub fn length(self) -> f32 {
        match self {
            Clip::Front | Clip::Rear => 2.2,
            Clip::FrontThenRear => 5.0,
            Clip::Revs => 9.0,
        }
    }
    /// Set `s` to the scene `x` seconds into the clip. Counters stay; `fired` counts the shifts
    /// this clip has started. `strength` scales how far past the limit the slide goes.
    pub fn apply(self, x: f32, speed_kmh: f32, strength: f32, s: &mut Scene, fired: &mut u8) {
        let ramp = |a: f32, b: f32| ((x - a) / (b - a)).clamp(0.0, 1.0);
        let bump = |a: f32| ramp(a, a + 0.6) * (1.0 - ramp(a + 1.6, a + 2.1));
        Clip::quiet(s);
        (s.speed_kmh, s.road, s.rpm, s.max_rpm, s.gas) = (speed_kmh, 0.5, 5200.0, 7000.0, 0.5);
        let (mut f, mut r) = (0.0, 0.0);
        match self {
            Clip::Front => f = bump(0.0),
            Clip::Rear => r = bump(0.0),
            Clip::FrontThenRear => (f, r) = (bump(0.0), bump(2.8)),
            Clip::Revs => {
                let gear = (x / 2.2).floor().min(2.0);
                s.gas = if x < 7.0 { 1.0 } else { 0.0 };
                s.rpm = if x < 6.6 { 4200.0 + 2700.0 * (x / 2.2).fract() } else { 6900.0 - 3500.0 * ramp(6.8, 9.0) };
                s.speed_kmh = 60.0 + 15.0 * x.min(7.0);
                if gear as u8 > *fired {
                    *fired = gear as u8;
                    s.shifts += 1;
                    s.shift_strength = 1.0;
                }
            }
        }
        // Gamepad steering holds the fronts just past the limit; a rear slide goes much further.
        s.front = 0.5 + 0.6 * f * strength;
        s.rear = 0.4 + 1.5 * r * strength;
        // The single effect can't tell them apart.
        s.slide = f.max(r) * strength;
        s.ace[1] = s.slide * (TAU * 19.0 * x).sin();
    }

    /// Back to a quiet scene. Counters stay.
    pub fn quiet(s: &mut Scene) {
        *s = Scene { shifts: s.shifts, hits: s.hits, ..Scene::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(t: &Tuning, s: &Scene) -> f32 {
        let mut buf = vec![[0.0f32; 2]; 48_000];
        Haptics::default().render(s, t, &mut buf);
        (buf[4800..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 43_200.0).sqrt()
    }

    #[test]
    fn levels_are_sensible() {
        let quiet = Scene { speed_kmh: 120.0, rpm: 6000.0, max_rpm: 7000.0, gas: 1.0, ..Scene::default() };
        let sep = Tuning { master: 1.0, slides_mode: Slides::Separate, ..Tuning::default() };
        let eng = |engine_mode| Tuning { master: 1.0, engine_mode, ..Tuning::default() };
        for (name, t, s) in [
            ("kerb", sep, Scene { kerb: [1.0, 0.0], ..quiet }),
            ("road", sep, Scene { road: 1.0, ..quiet }),
            ("single slide", Tuning { slides_mode: Slides::Single, ..sep }, Scene { slide: 1.0, ..quiet }),
            ("front slide", sep, Scene { front: 1.15, ..quiet }),
            ("rear slide", sep, Scene { rear: 2.0, ..quiet }),
            ("hum", eng(Engine::Hum), quiet),
            ("growl", eng(Engine::Growl), quiet),
            ("build", eng(Engine::Build), Scene { rpm: 6900.0, ..quiet }),
        ] {
            let level = rms(&t, &s);
            println!("{name}: rms {level:.3}");
            assert!(level > 0.03 && level < 0.9, "{name} rms {level}");
        }
        assert_eq!(rms(&sep, &quiet), 0.0);
        assert!(rms(&eng(Engine::Build), &Scene { rpm: 5000.0, ..quiet }) < 1e-4);
    }

    #[test]
    fn single_and_separate_dont_mix() {
        let s = Scene { speed_kmh: 100.0, slide: 1.0, ..Scene::default() };
        assert_eq!(rms(&Tuning { slides_mode: Slides::Separate, ..Tuning::default() }, &s), 0.0);
        let s = Scene { front: 2.0, rear: 2.0, ..Scene::default() };
        assert_eq!(rms(&Tuning::default(), &s), 0.0);
    }

    #[test]
    fn engine_gives_way_to_a_kerb() {
        let t = Tuning { engine_mode: Engine::Hum, engine_duck: 1.0, kerb: Effect { haptics: 0.0, ..Effect::default() }, ..Tuning::default() };
        let s = Scene { speed_kmh: 120.0, rpm: 6000.0, max_rpm: 7000.0, gas: 1.0, ..Scene::default() };
        assert!(rms(&t, &Scene { kerb: [1.0, 0.0], ..s }) < 0.05 * rms(&t, &s));
    }

    #[test]
    fn revs_clip_shifts_twice() {
        let (mut s, mut fired) = (Scene::default(), 0u8);
        for i in 0..225 {
            Clip::Revs.apply(i as f32 * 0.04, 100.0, 1.0, &mut s, &mut fired);
        }
        assert_eq!(s.shifts, 2);
    }
}
