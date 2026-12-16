//! Grip feedback for issue #10: the same scene played as full haptics or as rumble.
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
    /// Tyres sliding.
    pub slide: f32,
    /// Counters: each step up starts one thump.
    pub shifts: u32,
    pub shift_strength: f32,
    pub hits: u32,
    pub hit_strength: f32,
    /// Where the hit came from: -1 left, 0 straight on, +1 right.
    pub hit_side: f32,
    /// ACE's own vibration waveforms, -1 to +1, latest values: kerb, slip, road, ABS.
    pub ace: [f32; 4],
    /// Latency test bursts: each step up starts one.
    pub bursts: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    /// Kerb, road and slide made by us from the scene's strengths.
    Ours,
    /// ACE's waveforms played as they are, plus our shifts and hits (ACE publishes none).
    Ace,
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
    /// Latency burst: `hz` and `ms`, at full level.
    pub burst: Effect,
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
            burst: Effect { haptics: 1.0, rumble: 1.0, hz: 60.0, ms: 150.0 },
        }
    }
}

/// Bump rate over a kerb, in bumps a second. Slow cars still get a few bumps.
fn kerb_rate(t: &Tuning, s: &Scene) -> f32 {
    (s.speed_kmh.max(20.0) / 3.6 / t.kerb_spacing_m.max(0.1)).min(60.0)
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
    burst: Shot,
    burst_phase: f32,
    ace_lp: [Lp; 4],
    ace_hp: [Lp; 4],
    /// Whether a burst started in the last `render` call, and at which sample.
    pub burst_started_at: Option<usize>,
}

impl Haptics {
    /// Fill `out` with left/right samples, -1 to 1.
    pub fn render(&mut self, s: &Scene, t: &Tuning, out: &mut [[f32; 2]]) {
        let primed = self.primed;
        self.shift.watch(s.shifts, primed);
        self.hit.watch(s.hits, primed);
        self.burst.watch(s.bursts, primed);
        self.burst_started_at = (self.burst.at == Some(0)).then_some(0);
        if self.burst.at == Some(0) {
            self.burst_phase = 0.0;
        }
        self.primed = true;
        let noise = self.noise.get_or_insert(Noise(0x1234_5678));
        let rate = kerb_rate(t, s);
        let ours = t.source == Source::Ours;
        let speed = (s.speed_kmh / 150.0).clamp(0.2, 1.0);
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
                let level = self.slide.run(s.slide) * t.slide.haptics;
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
                    let v = (v - dc) * t.ace_gain[i];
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
            // Latency burst: a plain sine at full level, starting with the first sample.
            if self.burst.tick((t.burst.ms / 1000.0 * RATE) as u32).is_some() {
                self.burst_phase = (self.burst_phase + t.burst.hz / RATE).fract();
                let v = (TAU * self.burst_phase).sin() * t.burst.haptics;
                lr = [v, v];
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
    burst: Option<f32>,
    seen: [u32; 3],
    ace_env: [f32; 4],
}

impl Rumble {
    /// Returns (right motor, left motor), 0-255. The right one is the light, high-pitched motor.
    pub fn step(&mut self, s: &Scene, t: &Tuning, dt: f32) -> (u8, u8) {
        let counters = [s.shifts, s.hits, s.bursts];
        for (i, slot) in [&mut self.shift, &mut self.hit, &mut self.burst].into_iter().enumerate() {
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
            lr[1] += s.slide * t.slide.rumble;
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
        if let Some(x) = self.burst.as_mut() {
            *x += dt;
            if *x * 1000.0 > t.burst.ms {
                self.burst = None;
            } else {
                lr = [t.burst.rumble; 2];
            }
        }
        let m = |v: f32| ((v * t.master).clamp(0.0, 1.0) * 255.0).round() as u8;
        (m(lr[1]), m(lr[0]))
    }
}

/// A demo on the bench: what the scene does over time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Clip {
    KerbLeft,
    KerbRight,
    Road,
    Slide,
    Upshift,
    Collision,
    /// All of them in a row, like a short stretch of a lap.
    Lap,
}

impl Clip {
    pub fn name(self) -> &'static str {
        match self {
            Clip::KerbLeft => "kerb on the left",
            Clip::KerbRight => "kerb on the right",
            Clip::Road => "road texture",
            Clip::Slide => "slide",
            Clip::Upshift => "upshift",
            Clip::Collision => "collision",
            Clip::Lap => "lap",
        }
    }
    pub fn length(self) -> f32 {
        match self {
            Clip::KerbLeft | Clip::KerbRight => 1.2,
            Clip::Road => 2.5,
            Clip::Slide => 2.0,
            Clip::Upshift => 0.4,
            Clip::Collision => 0.8,
            Clip::Lap => 9.0,
        }
    }
    /// Set `s` to the scene `x` seconds into the clip. `s` keeps its one-shot counters between
    /// calls; `fired` remembers which one-shots this clip has started (bit 0 shift, bit 1 hit).
    pub fn apply(self, x: f32, speed_kmh: f32, s: &mut Scene, fired: &mut u8) {
        let mut once = |bit: u8, counter: &mut u32| {
            if *fired & bit == 0 {
                *fired |= bit;
                *counter += 1;
            }
        };
        let ramp = |a: f32, b: f32| ((x - a) / (b - a)).clamp(0.0, 1.0);
        (s.speed_kmh, s.kerb, s.road, s.slide) = (speed_kmh, [0.0; 2], 0.0, 0.0);
        match self {
            Clip::KerbLeft => s.kerb[0] = 1.0,
            Clip::KerbRight => s.kerb[1] = 1.0,
            Clip::Road => s.road = 1.0,
            // Builds up, holds, and lets go.
            Clip::Slide => s.slide = ramp(0.0, 0.6) * (1.0 - ramp(1.5, 2.0)),
            Clip::Upshift => {
                s.shift_strength = 1.0;
                once(1, &mut s.shifts);
            }
            Clip::Collision => {
                (s.hit_strength, s.hit_side) = (1.0, 0.5);
                once(2, &mut s.hits);
            }
            Clip::Lap => {
                s.road = 0.7;
                if (1.0..2.0).contains(&x) {
                    s.kerb[0] = 1.0;
                }
                if x >= 2.6 {
                    s.shift_strength = 1.0;
                    once(1, &mut s.shifts);
                }
                s.slide = ramp(3.4, 4.0) * (1.0 - ramp(5.0, 5.4));
                if (6.0..6.8).contains(&x) {
                    s.kerb[1] = 1.0;
                }
                if x >= 7.8 {
                    (s.hit_strength, s.hit_side) = (0.8, -0.6);
                    once(2, &mut s.hits);
                }
            }
        }
    }

    /// Back to a quiet scene once a clip ends. Counters stay.
    pub fn quiet(s: &mut Scene) {
        (s.kerb, s.road, s.slide) = ([0.0; 2], 0.0, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[[f32; 2]]) -> f32 {
        (x.iter().map(|f| f[0] * f[0]).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn levels_are_sensible() {
        let mut t = Tuning { master: 1.0, ..Tuning::default() };
        (t.kerb.haptics, t.road.haptics, t.slide.haptics) = (1.0, 1.0, 1.0);
        for (name, s) in [
            ("kerb", Scene { speed_kmh: 120.0, kerb: [1.0, 0.0], ..Scene::default() }),
            ("road", Scene { speed_kmh: 150.0, road: 1.0, ..Scene::default() }),
            ("slide", Scene { speed_kmh: 100.0, slide: 1.0, ..Scene::default() }),
        ] {
            let mut h = Haptics::default();
            let mut buf = vec![[0.0f32; 2]; 48_000];
            h.render(&s, &t, &mut buf);
            let level = rms(&buf[4800..]);
            println!("{name}: rms {level:.3}");
            assert!(level > 0.05 && level < 0.9, "{name} rms {level}");
        }
    }

    #[test]
    fn kerb_only_on_its_side() {
        let s = Scene { speed_kmh: 120.0, kerb: [0.0, 1.0], ..Scene::default() };
        let mut buf = vec![[0.0f32; 2]; 4800];
        Haptics::default().render(&s, &Tuning::default(), &mut buf);
        assert!(buf.iter().all(|f| f[0] == 0.0));
        assert!(buf.iter().any(|f| f[1].abs() > 0.1));
    }

    #[test]
    fn burst_starts_at_once_but_not_on_the_first_render() {
        let t = Tuning::default();
        let mut h = Haptics::default();
        let mut s = Scene { bursts: 5, ..Scene::default() };
        let mut buf = vec![[0.0f32; 2]; 480];
        h.render(&s, &t, &mut buf);
        assert!(buf.iter().all(|f| f[0] == 0.0), "the first counter seen is not a request");
        s.bursts += 1;
        h.render(&s, &t, &mut buf);
        assert_eq!(h.burst_started_at, Some(0));
        assert!(buf[..20].iter().any(|f| f[0].abs() > 0.05), "burst must start in the first samples");
        let mut r = Rumble::default();
        s.bursts += 1;
        r.step(&Scene { bursts: 0, ..s }, &t, 0.004);
        assert_eq!(r.step(&s, &t, 0.004), (204, 204));
    }

    #[test]
    fn one_shots_fire_once() {
        let (mut s, mut fired) = (Scene::default(), 0u8);
        for i in 0..250 {
            Clip::Lap.apply(i as f32 * 0.04, 100.0, &mut s, &mut fired);
        }
        assert_eq!((s.shifts, s.hits), (1, 1));
    }
}
