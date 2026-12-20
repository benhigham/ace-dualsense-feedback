//! Grip feedback for issue #17: how each effect feels, how they mix, and the rumble fallback.
//! Built on the effects of issues #10 and #19.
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
    /// Metres between the kerb's bumps, from ACE's own kerb waveform.
    pub kerb_m: f32,
    /// Off the track (grass, gravel) under the left and the right wheels.
    pub off: [f32; 2],
    pub road: f32,
    /// How far each axle's slip angle is towards the car's grip limit: 1 is at the limit.
    pub front: f32,
    pub rear: f32,
    pub rpm: f32,
    pub max_rpm: f32,
    pub gas: f32,
    /// Counters: each step up starts one thump.
    pub shifts: u32,
    pub shift_up: bool,
    pub hits: u32,
    /// How hard the hit is. It may still grow for a moment after the counter moves.
    pub hit_strength: f32,
    /// Where the hit came from: -1 left, 0 straight on, +1 right.
    pub hit_side: f32,
    /// ACE's own vibration waveforms, -1 to +1, latest values: kerb, slip, road, ABS.
    pub ace: [f32; 4],
    /// A plain tone, for measuring how strongly the actuators move at each frequency.
    pub test_hz: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShiftStyle {
    /// One low thump, as in issue #10.
    Thump,
    /// A sharp click, then a short heavy body.
    Clunk,
    /// Out of one gear, into the next: a light knock, then a heavy one.
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum HitStyle {
    /// A short low knock, as in issue #10.
    Knock,
    /// A driven body where the actuators are strong. Harder hits are stronger, longer and rougher.
    Slam,
    /// Slam for light hits; the rumble motors take over for heavy ones.
    Motors,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OffStyle {
    /// A faint kerb, which is what grass was in the earlier prototypes.
    Faint,
    /// Separate heavy knocks at uneven distances, each side on its own.
    Bumps,
    /// Deep rolling noise that swells and sinks.
    Churn,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Wave {
    Ours,
    /// ACE's waveform played as it is.
    Ace,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Mixing {
    /// Add everything up and cut off what doesn't fit.
    Clip,
    /// Turn everything down together for as long as it doesn't fit.
    Limit,
    /// Hits and shifts push the rest down, kerbs and grass push the road down, then limit.
    Duck,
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub haptics: f32,
    pub rumble: f32,
    /// The main frequency of the haptic signal, in Hz.
    pub hz: f32,
}
const fn effect(haptics: f32, rumble: f32, hz: f32) -> Effect {
    Effect { haptics, rumble, hz }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub master: f32,
    pub mixing: Mixing,
    pub kerb: Effect,
    pub kerb_wave: Wave,
    /// Road: `hz` is where the noise is cut off.
    pub road: Effect,
    pub road_wave: Wave,
    /// Gains for ACE's kerb and road waveforms.
    pub ace_kerb: f32,
    pub ace_road: f32,
    pub off: Effect,
    pub off_style: OffStyle,
    /// Average distance between off-track bumps.
    pub off_spacing_m: f32,
    pub shift: Effect,
    pub shift_style: ShiftStyle,
    /// Downshift strength as a share of an upshift's.
    pub shift_down: f32,
    pub shift_ms: f32,
    pub shift_rumble_ms: f32,
    pub hit: Effect,
    pub hit_style: HitStyle,
    /// Length of the hardest hit. Lighter ones are shorter.
    pub hit_ms: f32,
    pub hit_rumble_ms: f32,
    /// Motors: the strength where they take over from haptics.
    pub hit_motors_from: f32,
    /// Engine build: `hz` is the tone at the redline; it starts at `engine_from` of the redline.
    pub engine: Effect,
    pub engine_from: f32,
    pub front: Effect,
    pub front_chatter_hz: f32,
    pub front_range: Range,
    pub rear: Effect,
    pub rear_judder_hz: f32,
    pub rear_range: Range,
}

impl Default for Tuning {
    /// Where issue #19 ended, with this ticket's new effects on top.
    fn default() -> Self {
        Tuning {
            master: 0.8,
            mixing: Mixing::Duck,
            kerb: effect(1.0, 0.8, 80.0),
            kerb_wave: Wave::Ours,
            road: effect(0.5, 0.05, 90.0),
            road_wave: Wave::Ours,
            ace_kerb: 1.4,
            ace_road: 0.6,
            off: effect(0.9, 0.8, 58.0),
            off_style: OffStyle::Bumps,
            off_spacing_m: 1.4,
            shift: effect(0.9, 0.8, 62.0),
            shift_style: ShiftStyle::Clunk,
            shift_down: 0.6,
            shift_ms: 70.0,
            shift_rumble_ms: 40.0,
            hit: effect(1.0, 1.0, 60.0),
            hit_style: HitStyle::Slam,
            hit_ms: 700.0,
            hit_rumble_ms: 600.0,
            hit_motors_from: 0.5,
            engine: effect(0.03, 0.0, 115.0),
            engine_from: 0.75,
            front: effect(0.45, 0.4, 170.0),
            front_chatter_hz: 32.0,
            front_range: Range { from: 0.8, full: 1.15 },
            rear: effect(0.8, 0.6, 58.0),
            rear_judder_hz: 9.0,
            rear_range: Range { from: 0.8, full: 2.0 },
        }
    }
}

/// Front and rear slide strength, 0 to 1.
pub fn axle_levels(t: &Tuning, s: &Scene) -> (f32, f32) {
    (t.front_range.level(s.front), t.rear_range.level(s.rear))
}

/// The engine build's tone in Hz and its strength, before it gives way.
pub fn engine_target(t: &Tuning, s: &Scene) -> (f32, f32) {
    if s.rpm < 300.0 || s.max_rpm < 1000.0 {
        return (t.engine.hz * 0.2, 0.0);
    }
    // A bad downshift can take the revs far past the redline.
    let revs = (s.rpm / s.max_rpm).clamp(0.05, 1.1);
    let gas = 0.4 + 0.6 * s.gas.clamp(0.0, 1.0);
    let level = ((revs - t.engine_from) / (1.0 - t.engine_from).max(0.01)).clamp(0.0, 1.0).powi(2) * 2.0;
    (t.engine.hz * revs, level * gas)
}

/// How long a hit of strength `s` lasts, in seconds.
fn hit_seconds(ms: f32, s: f32) -> f32 {
    ms / 1000.0 * (0.25 + 0.75 * s)
}

fn shift_strength(t: &Tuning, s: &Scene) -> f32 {
    if s.shift_up { 1.0 } else { t.shift_down }
}

/// A hit from the right is felt mostly on the right, but still on both.
fn side_gains(side: f32) -> [f32; 2] {
    [1.0 - 0.6 * side.max(0.0), 1.0 + 0.6 * side.min(0.0)]
}

fn tone(phase: &mut f32, hz: f32) -> f32 {
    *phase = (*phase + hz / RATE).fract();
    (TAU * *phase).sin()
}

/// Squash a sine towards a square, so it carries more energy at the same peak.
fn drive(x: f32, k: f32) -> f32 {
    (k * x).tanh() / k.tanh()
}

#[derive(Clone, Copy)]
struct Noise(u32);
impl Default for Noise {
    fn default() -> Self {
        Noise(0x1234_5678)
    }
}
impl Noise {
    /// -1 to 1.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * (self.next() * 0.5 + 0.5)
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
        self.run_ms(target, 10.0)
    }
    fn run_ms(&mut self, target: f32, ms: f32) -> f32 {
        self.0 += (target - self.0) / (ms / 1000.0 * RATE);
        self.0
    }
}

/// A one-shot: samples since it started, or None.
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
    /// Seconds since the start, until `len` seconds have passed.
    fn tick(&mut self, len: f32) -> Option<f32> {
        let x = self.at? as f32 / RATE;
        if x >= len {
            self.at = None;
            return None;
        }
        self.at = self.at.map(|n| n + 1);
        Some(x)
    }
}

/// One side's wheels off the track.
#[derive(Clone, Copy, Default)]
struct Ground {
    level: Smooth,
    /// Metres until the next bump.
    next: f32,
    bump: f32,
    soft: Smooth,
    hz: f32,
    phase: f32,
    bp: Bp,
    swell: Lp,
}
impl Ground {
    fn run(&mut self, level: f32, t: &Tuning, metres: f32, noise: &mut Noise) -> f32 {
        let level = self.level.run(level) * t.off.haptics;
        if level < 1e-4 {
            return 0.0;
        }
        match t.off_style {
            OffStyle::Faint => 0.0,
            OffStyle::Bumps => {
                self.next -= metres;
                if self.next <= 0.0 {
                    // Faster than about 22 a second, bumps would run together.
                    let spacing = t.off_spacing_m.max(metres * RATE / 22.0);
                    self.next = spacing * noise.between(0.35, 1.65);
                    self.bump = noise.between(0.5, 1.0);
                    self.hz = t.off.hz * noise.between(0.85, 1.2);
                }
                self.bump *= 1.0 - 1.0 / (0.025 * RATE);
                let body = drive(tone(&mut self.phase, self.hz), 1.5);
                let grit = self.bp.run(noise.next(), 130.0, 1.0) * 5.0;
                self.soft.run_ms(self.bump, 2.0) * (body + grit) * level
            }
            OffStyle::Churn => {
                let swell = (self.swell.run(noise.next(), 7.0) * 70.0).abs().min(1.0);
                self.bp.run(noise.next(), t.off.hz, 1.2) * 20.0 * (0.35 + 0.65 * swell) * level
            }
        }
    }
}

/// Full haptics: audio for the left and right actuators.
#[derive(Clone, Default)]
pub struct Haptics {
    primed: bool,
    noise: Noise,
    kerb_phase: f32,
    kerb: [Smooth; 2],
    road: Smooth,
    road_lp: [[Lp; 2]; 2],
    ground: [Ground; 2],
    shift: Shot,
    shift_env: Smooth,
    hit: Shot,
    hit_level: Smooth,
    hit_phase: f32,
    hit_bp: [Bp; 2],
    hit_env: Smooth,
    front: Smooth,
    front_phase: [f32; 2],
    rear: Smooth,
    rear_bp: [Bp; 2],
    rear_phase: [f32; 2],
    engine: Smooth,
    engine_hz: Smooth,
    engine_phase: f32,
    duck: Smooth,
    ace_lp: [Lp; 2],
    ace_hp: [Lp; 2],
    test: Smooth,
    test_phase: f32,
    peak: f32,
    /// Samples that didn't fit, and samples played, since the last look.
    pub over: (u32, u32),
}

impl Haptics {
    /// Fill `out` with left/right samples, -1 to 1.
    pub fn render(&mut self, s: &Scene, t: &Tuning, out: &mut [[f32; 2]]) {
        let primed = self.primed;
        self.shift.watch(s.shifts, primed);
        self.hit.watch(s.hits, primed);
        self.primed = true;
        let metres = s.speed_kmh / 3.6 / RATE;
        let spacing = if s.kerb_m > 0.05 { s.kerb_m } else { 0.8 };
        let rate = (s.speed_kmh.max(20.0) / 3.6 / spacing).min(60.0);
        // Widely spaced bumps are heavier ones.
        let wide = (spacing / 0.8).clamp(1.0, 4.0).sqrt();
        let speed = (s.speed_kmh / 150.0).clamp(0.2, 1.0);
        let faint = t.off_style == OffStyle::Faint;
        let kerb: [f32; 2] = std::array::from_fn(|i| if faint { s.kerb[i].max(s.off[i].min(1.0) * 0.2) } else { s.kerb[i] });
        let off = if faint { [0.0; 2] } else { s.off };
        let (front, rear) = axle_levels(t, s);
        let (engine_hz, engine_level) = engine_target(t, s);
        let ground = s.kerb[0].max(s.kerb[1]).max(off[0]).max(off[1]);
        let busy = ground.max(front).max(rear);
        let mix = |w: Wave| match w {
            Wave::Ours => (1.0, 0.0),
            Wave::Ace => (0.0, 1.0),
            Wave::Both => (0.7, 0.7),
        };
        let (kerb_ours, kerb_ace) = mix(t.kerb_wave);
        let (road_ours, road_ace) = mix(t.road_wave);
        let ducking = t.mixing == Mixing::Duck;
        for frame in out.iter_mut() {
            let noise = &mut self.noise;
            // ACE's waveforms step about 250 times a second. Smooth that away, and take out any
            // offset so the actuators don't sit pushed to one side.
            let mut ace = [0.0f32; 2];
            for (i, &v) in [s.ace[0], s.ace[2]].iter().enumerate() {
                let v = self.ace_lp[i].run(v, 150.0);
                ace[i] = v - self.ace_hp[i].run(v, 5.0);
            }

            // --- The ground: road, kerbs, off the track.
            let mut road = [0.0f32; 2];
            let level = self.road.run(s.road) * t.road.haptics * speed;
            for side in 0..2 {
                let a = self.road_lp[side][0].run(noise.next(), t.road.hz);
                let b = self.road_lp[side][1].run(a, t.road.hz);
                // Two poles keep little of white noise's level at 90 Hz; make it back.
                road[side] = b * level * 12.0 * road_ours + ace[1] * t.ace_road * road_ace;
            }
            let mut lr = [0.0f32; 2];
            self.kerb_phase = (self.kerb_phase + rate / RATE).fract();
            let tb = self.kerb_phase / rate;
            let knock = (TAU * t.kerb.hz / wide.sqrt() * tb).sin() * (-tb / (0.012 * wide)).exp();
            for side in 0..2 {
                let k = self.kerb[side].run(kerb[side]);
                lr[side] += k * knock * t.kerb.haptics * kerb_ours;
                // ACE doesn't say which side the kerb is on; the scene does.
                lr[side] += ace[0] * t.ace_kerb * kerb_ace * (k / kerb[0].max(kerb[1]).max(0.05)).min(1.0);
                lr[side] += self.ground[side].run(off[side], t, metres, noise);
            }

            // --- Slides. Front: a thin, quick buzz. Rear: low and uneven, in slow heavy lurches.
            let level = self.front.run(front) * t.front.haptics;
            if level > 1e-4 {
                let chatter = tone(&mut self.front_phase[0], t.front_chatter_hz);
                let gate = 0.35 + 0.65 * (chatter * 3.0).clamp(0.0, 1.0);
                let v = tone(&mut self.front_phase[1], t.front.hz) * gate * level;
                lr = lr.map(|x| x + v);
            }
            let level = self.rear.run(rear) * t.rear.haptics;
            if level > 1e-4 {
                let lurch = 0.5 + 0.5 * tone(&mut self.rear_phase[0], t.rear_judder_hz);
                let body = tone(&mut self.rear_phase[1], t.rear.hz);
                for side in 0..2 {
                    let rough = self.rear_bp[side].run(noise.next(), t.rear.hz, 1.5) * 10.0;
                    lr[side] += (0.7 * body + 0.5 * rough) * (0.15 + 0.85 * lurch * lurch) * level;
                }
            }

            // --- The engine build: the quietest layer, under everything but the road.
            let thump = self.shift.at.is_some() || self.hit.at.is_some();
            let duck = 1.0 - 0.8 * self.duck.run(if thump { 1.0 } else { busy });
            let hz = self.engine_hz.run(engine_hz);
            let level = self.engine.run(engine_level) * t.engine.haptics * duck;
            if level > 1e-4 {
                let v = tone(&mut self.engine_phase, hz) * level;
                lr = lr.map(|x| x + v);
            }

            // --- Gear shifts.
            let mut shift = 0.0;
            let len = t.shift_ms / 1000.0 * if t.shift_style == ShiftStyle::Double { 2.0 } else { 1.0 };
            let x = self.shift.tick(len);
            if let Some(x) = x {
                let gone = t.shift_ms / 1000.0;
                // A sharp click with a short heavy body just behind it.
                let clunk = |x: f32| {
                    let click = (TAU * 170.0 * x).sin() * (-x / 0.005).exp() * 0.8;
                    let body = drive((TAU * t.shift.hz * (x + 0.004 * (1.0 - (-x / 0.02).exp()))).sin(), 2.0);
                    click + body * (-x / (gone / 3.0)).exp()
                };
                shift = match t.shift_style {
                    ShiftStyle::Thump => (TAU * 45.0 * x).sin() * (-x / (gone / 3.0)).exp(),
                    ShiftStyle::Clunk => clunk(x),
                    ShiftStyle::Double if x < gone * 0.8 => 0.5 * clunk(x),
                    ShiftStyle::Double => clunk(x - gone * 0.8),
                } * shift_strength(t, s)
                    * t.shift.haptics;
            }

            // --- Collisions. Phase and level run on, so a hit that grows doesn't click.
            let mut hit = [0.0f32; 2];
            let knock = t.hit_style == HitStyle::Knock;
            let len = if knock { 0.35 } else { hit_seconds(t.hit_ms, s.hit_strength) };
            if self.hit.at == Some(0) {
                (self.hit_phase, self.hit_level.0) = (0.0, s.hit_strength);
            }
            let mut hit_env = 0.0;
            if let Some(x) = self.hit.tick(len) {
                let level = self.hit_level.run_ms(s.hit_strength, 4.0);
                let gains = side_gains(s.hit_side);
                if knock {
                    let v = (TAU * 35.0 * x).sin() * 0.8 + noise.next() * (-x / 0.02).exp() * 0.6;
                    hit_env = (-x / (0.35 / 4.0)).exp() * level;
                    hit = gains.map(|g| v * hit_env * g * t.hit.haptics);
                } else {
                    // Held, then falling away. The pitch drops into the blow.
                    let p = x / len;
                    hit_env = if p < 0.35 { 1.0 } else { ((1.0 - p) / 0.65).powi(2) } * level;
                    let hz = t.hit.hz * (1.0 + 0.4 * (-x / 0.05).exp());
                    let body = drive(tone(&mut self.hit_phase, hz), 2.5);
                    // Hard hits shake on as they fade.
                    let shake = 1.0 - 0.6 * level * (0.5 - 0.5 * (TAU * 17.0 * x).cos()) * (p / 0.35).min(1.0);
                    let crunch = (-x / (0.03 + 0.1 * level)).exp();
                    for side in 0..2 {
                        let grit = self.hit_bp[side].run(noise.next(), 170.0, 1.0) * 12.0 * crunch;
                        hit[side] = (body * shake + grit) * hit_env * gains[side] * t.hit.haptics;
                    }
                }
            }

            // --- Mixing.
            let shift_env = self.shift_env.run(if x.is_some() { 1.0 } else { 0.0 });
            let hit_env = self.hit_env.run_ms((hit_env * 1.5).min(1.0), 5.0);
            let (rest, under) =
                if ducking { ((1.0 - 0.85 * hit_env) * (1.0 - 0.5 * shift_env), 1.0 - 0.6 * ground.min(1.0)) } else { (1.0, 1.0) };
            let test = self.test.run(if s.test_hz > 0.0 { 1.0 } else { 0.0 }) * tone(&mut self.test_phase, s.test_hz.max(1.0));
            for side in 0..2 {
                frame[side] = ((lr[side] + road[side] * under) * rest + shift + hit[side]) * t.master + test;
            }
            let size = frame[0].abs().max(frame[1].abs());
            self.over = (self.over.0 + (size > 1.0) as u32, self.over.1 + 1);
            if t.mixing != Mixing::Clip {
                // Down at once, back over about 80 ms.
                self.peak = size.max(self.peak * (1.0 - 1.0 / (0.08 * RATE)));
                *frame = frame.map(|v| v / self.peak.max(1.0));
            }
            *frame = frame.map(|v| v.clamp(-1.0, 1.0));
        }
    }
}

/// Rumble: two motor strengths, updated about 250 times a second. The left motor is heavy and slow,
/// the right one light and quick, so each effect's version is made for them, with its own lengths.
#[derive(Clone, Default)]
pub struct Rumble {
    primed: bool,
    noise: Noise,
    kerb_phase: f32,
    shift: Option<f32>,
    hit: Option<f32>,
    rear_phase: f32,
    /// Off the track: seconds left in this bump or gap, and its strength.
    bump: (f32, f32),
    seen: [u32; 2],
    /// `HitStyle::Motors`: this hit has gone past the strength where the motors take over.
    heavy: bool,
}

impl Rumble {
    /// Returns (right motor, left motor), 0-255, and whether the motors should take over from
    /// haptics now (only with `HitStyle::Motors`).
    pub fn step(&mut self, s: &Scene, t: &Tuning, dt: f32) -> ((u8, u8), bool) {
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
        let mut heavy_light = [0.0f32; 2];
        // Kerb: the motor on that side. The motors can't follow more than about 12 bumps a second.
        let rate = s.speed_kmh.max(20.0) / 3.6 / if s.kerb_m > 0.05 { s.kerb_m } else { 0.8 };
        self.kerb_phase = (self.kerb_phase + rate.min(12.0) * dt).fract();
        let on = if self.kerb_phase < 0.5 { 1.0 } else { 0.3 };
        for side in 0..2 {
            heavy_light[side] += s.kerb[side] * on * t.kerb.rumble;
        }
        heavy_light[1] += s.road * t.road.rumble * (s.speed_kmh / 150.0).clamp(0.2, 1.0);
        // Off the track: uneven shoves.
        self.bump.0 -= dt;
        if self.bump.0 <= 0.0 {
            self.bump = (self.noise.between(0.05, 0.16), self.noise.between(0.1, 1.0));
        }
        for side in 0..2 {
            heavy_light[side] += s.off[side] * self.bump.1 * t.off.rumble;
        }
        let (front, rear) = axle_levels(t, s);
        self.rear_phase = (self.rear_phase + t.rear_judder_hz * dt).fract();
        heavy_light[0] += rear * t.rear.rumble * if self.rear_phase < 0.6 { 1.0 } else { 0.4 };
        heavy_light[1] += front * t.front.rumble;
        if let Some(x) = self.shift.as_mut() {
            *x += dt;
            if *x * 1000.0 > t.shift_rumble_ms {
                self.shift = None;
            } else {
                let v = shift_strength(t, s) * t.shift.rumble;
                heavy_light = [heavy_light[0].max(v), heavy_light[1].max(v)];
            }
        }
        if let Some(x) = self.hit.as_mut() {
            *x += dt;
            let p = *x / hit_seconds(t.hit_rumble_ms, s.hit_strength);
            self.heavy |= s.hit_strength >= t.hit_motors_from;
            if p >= 1.0 {
                (self.hit, self.heavy) = (None, false);
            } else {
                let v = s.hit_strength * t.hit.rumble * if p < 0.4 { 1.0 } else { (1.0 - p) / 0.6 };
                let g = side_gains(s.hit_side);
                heavy_light = [heavy_light[0].max(v * g[0]), heavy_light[1].max(v * g[1])];
            }
        }
        let m = |v: f32| ((v * t.master).clamp(0.0, 1.0) * 255.0).round() as u8;
        ((m(heavy_light[1]), m(heavy_light[0])), t.hit_style == HitStyle::Motors && self.heavy)
    }
}

/// A made-up event on the bench.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Clip {
    Upshift,
    Downshift,
    Gears,
    HitLight,
    HitMedium,
    HitHeavy,
    HitSides,
    KerbLeft,
    KerbRight,
    Slabs,
    Road,
    GrassLeft,
    GrassBoth,
    Front,
    Rear,
    Revs,
    /// Kerb, rear slide, road and engine at once, with a shift and then a hit on top.
    Pileup,
}

impl Clip {
    pub fn length(self) -> f32 {
        match self {
            Clip::Upshift | Clip::Downshift => 0.7,
            Clip::Gears => 4.5,
            Clip::HitLight | Clip::HitMedium | Clip::HitHeavy => 1.3,
            Clip::HitSides => 2.2,
            Clip::Front | Clip::Rear => 2.2,
            Clip::Road | Clip::KerbLeft | Clip::KerbRight => 2.5,
            Clip::Slabs | Clip::GrassLeft | Clip::GrassBoth => 3.5,
            Clip::Revs => 4.0,
            Clip::Pileup => 5.0,
        }
    }
    /// Set `s` to the scene `x` seconds into the clip. Counters stay; `fired` counts the one-shots
    /// this clip has started.
    pub fn apply(self, x: f32, s: &mut Scene, fired: &mut u8) {
        let ramp = |a: f32, b: f32| ((x - a) / (b - a)).clamp(0.0, 1.0);
        let end = self.length();
        let bump = ramp(0.05, 0.2) * (1.0 - ramp(end - 0.4, end - 0.2));
        let keep = *s;
        Clip::quiet(s);
        (s.speed_kmh, s.road, s.rpm, s.max_rpm, s.gas) = (120.0, 0.12, 5000.0, 7000.0, 0.5);
        // One-shots: (when, shift up, shift down or hit, its strength and side).
        let shots: &[(f32, char, f32, f32)] = match self {
            Clip::Upshift => &[(0.1, 'u', 0.0, 0.0)],
            Clip::Downshift => &[(0.1, 'd', 0.0, 0.0)],
            Clip::Gears => &[(0.2, 'u', 0.0, 0.0), (1.2, 'u', 0.0, 0.0), (2.2, 'u', 0.0, 0.0), (3.2, 'd', 0.0, 0.0), (3.7, 'd', 0.0, 0.0)],
            Clip::HitLight => &[(0.1, 'h', 0.33, 0.0)],
            Clip::HitMedium => &[(0.1, 'h', 0.6, 0.0)],
            Clip::HitHeavy => &[(0.1, 'h', 1.0, 0.0)],
            Clip::HitSides => &[(0.1, 'h', 0.6, -1.0), (1.2, 'h', 0.6, 1.0)],
            Clip::Pileup => &[(1.5, 'u', 0.0, 0.0), (2.5, 'd', 0.0, 0.0), (3.5, 'h', 0.8, 0.0)],
            _ => &[],
        };
        (s.shift_up, s.hit_strength, s.hit_side) = (keep.shift_up, keep.hit_strength, keep.hit_side);
        if let Some(&(at, kind, strength, side)) = shots.get(*fired as usize)
            && x >= at
        {
            *fired += 1;
            if kind == 'h' {
                (s.hits, s.hit_strength, s.hit_side) = (s.hits + 1, strength, side);
            } else {
                (s.shifts, s.shift_up) = (s.shifts + 1, kind == 'u');
            }
        }
        // Surfaces: strength, and the spacing of ACE's waveform.
        let saw = |strength: f32, m: f32| strength * ((x * 120.0 / 3.6 / m).fract() - 0.5);
        match self {
            Clip::KerbLeft => (s.kerb, s.kerb_m, s.ace[0]) = ([0.6 * bump, 0.0], 0.8, saw(0.6 * bump, 0.8)),
            Clip::KerbRight => (s.kerb, s.kerb_m, s.ace[0]) = ([0.0, 0.6 * bump], 0.8, saw(0.6 * bump, 0.8)),
            Clip::Slabs => (s.speed_kmh, s.kerb, s.kerb_m, s.ace[0]) = (80.0, [bump; 2], 3.0, saw(bump, 4.5)),
            Clip::Road => s.road = 0.5,
            Clip::GrassLeft => (s.speed_kmh, s.off, s.road) = (100.0, [0.8 * bump, 0.0], 0.3),
            Clip::GrassBoth => (s.speed_kmh, s.off, s.road) = (100.0, [0.9 * bump; 2], 0.4),
            // Gamepad steering holds the fronts just past the limit; a rear slide goes much further.
            Clip::Front => s.front = 1.1 * bump,
            Clip::Rear => s.rear = 1.9 * bump,
            Clip::Revs => (s.rpm, s.gas) = (4600.0 + 2350.0 * ramp(0.0, 3.8), 1.0),
            Clip::Pileup => {
                (s.kerb, s.kerb_m, s.ace[0]) = ([bump, 0.4 * bump], 0.8, saw(bump, 0.8));
                (s.rear, s.front, s.road, s.rpm, s.gas) = (1.9 * bump, 1.0 * bump, 0.4, 6700.0, 1.0);
            }
            _ => {}
        }
        // Something like ACE's road waveform: noise, a new value every 4 ms.
        s.ace[2] = s.road * 2.0 * ((x * 250.0).floor() * 12.9898).sin().mul_add(43758.547, 0.0).fract().abs() - s.road;
    }

    /// Back to a quiet scene. Counters and what they point at stay.
    pub fn quiet(s: &mut Scene) {
        *s = Scene {
            shifts: s.shifts,
            shift_up: s.shift_up,
            hits: s.hits,
            hit_strength: s.hit_strength,
            hit_side: s.hit_side,
            ..Scene::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Left and right RMS over the whole clip, and the share of samples that didn't fit.
    fn play(c: Clip, t: &Tuning) -> ([f32; 2], f32) {
        let (mut h, mut s, mut fired) = (Haptics::default(), Scene::default(), 0);
        h.render(&s, t, &mut [[0.0; 2]; 48]);
        let (mut sum, mut n) = ([0.0f32; 2], 0);
        let mut buf = [[0.0f32; 2]; 192];
        for i in 0..(c.length() * 250.0) as u32 {
            c.apply(i as f32 / 250.0, &mut s, &mut fired);
            h.render(&s, t, &mut buf);
            for f in buf {
                assert!(f[0].is_finite() && f[0].abs() <= 1.0);
                (sum[0], sum[1], n) = (sum[0] + f[0] * f[0], sum[1] + f[1] * f[1], n + 1);
            }
        }
        (sum.map(|x| (x / n as f32).sqrt()), h.over.0 as f32 / h.over.1 as f32)
    }

    #[test]
    fn every_clip_is_felt() {
        use Clip::*;
        let t = Tuning::default();
        for c in [Upshift, Downshift, Gears, HitLight, HitMedium, HitHeavy, HitSides, KerbLeft, KerbRight, Slabs, Road, GrassLeft, GrassBoth, Front, Rear, Revs, Pileup] {
            let (lr, over) = play(c, &t);
            println!("{:<10} left {:.3} right {:.3} didn't fit {:.1}%", format!("{c:?}"), lr[0], lr[1], over * 100.0);
            assert!(lr[0] + lr[1] > 0.004, "{c:?}");
        }
        let (light, heavy) = (play(HitLight, &t).0[0], play(HitHeavy, &t).0[0]);
        assert!(heavy > 3.0 * light);
        let (l, r) = (play(KerbLeft, &t).0, play(GrassLeft, &t).0);
        assert!(l[0] > 3.0 * l[1] && r[0] > 3.0 * r[1]);
    }

    #[test]
    fn styles_differ() {
        use Clip::*;
        let t = Tuning::default();
        for off_style in [OffStyle::Faint, OffStyle::Bumps, OffStyle::Churn] {
            println!("{off_style:?} {:.3}", play(GrassBoth, &Tuning { off_style, ..t }).0[0]);
        }
        for hit_style in [HitStyle::Knock, HitStyle::Slam] {
            println!("{hit_style:?} {:.3}", play(HitHeavy, &Tuning { hit_style, ..t }).0[0]);
        }
        for shift_style in [ShiftStyle::Thump, ShiftStyle::Clunk, ShiftStyle::Double] {
            println!("{shift_style:?} {:.3}", play(Upshift, &Tuning { shift_style, ..t }).0[0]);
        }
        for w in [Wave::Ours, Wave::Ace, Wave::Both] {
            let t = Tuning { kerb_wave: w, road_wave: w, ..t };
            println!("{w:?} kerb {:.3} slabs {:.3} road {:.3}", play(KerbLeft, &t).0[0], play(Slabs, &t).0[0], play(Road, &t).0[0]);
        }
    }

    #[test]
    fn rumble_steps() {
        let t = Tuning { hit_style: HitStyle::Motors, ..Tuning::default() };
        let (mut r, mut s, mut fired, mut took) = (Rumble::default(), Scene::default(), 0, 0);
        r.step(&s, &t, 0.004);
        for i in 0..325 {
            Clip::HitHeavy.apply(i as f32 * 0.004, &mut s, &mut fired);
            took += r.step(&s, &t, 0.004).1 as u32;
        }
        assert!((140..160).contains(&took), "{took}");
    }
}
