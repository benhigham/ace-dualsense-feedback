//! ACE telemetry to a grip scene. Pure. Offsets and meanings are from the telemetry research
//! (issue #2) and the recordings (issue #7); the surface and impact rules are new (issue #17).

use crate::synth::Scene;
use serde::Serialize;
use std::collections::VecDeque;

/// The fields of one physics frame that the grips and triggers use.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub packet: u32,
    /// Graphics page status: 2 live, 3 paused.
    pub status: u32,
    pub gas: f32,
    pub brake: f32,
    pub speed_kmh: f32,
    pub tc: bool,
    pub abs: bool,
    pub slip: [f32; 4],
    /// Slip angle per wheel, in radians.
    pub angle: [f32; 4],
    pub rpm: f32,
    /// 0 for an electric car: it gets no engine build.
    pub max_rpm: f32,
    /// 0 reverse, 1 neutral, 2 first.
    pub gear: i32,
    /// Lateral, vertical, longitudinal, in g with gravity removed. Lateral is positive to the left.
    pub acc_g: [f32; 3],
    /// Velocity in the car's own frame, in m/s: sideways (positive to the left) and forwards.
    pub velocity: [f32; 2],
    /// Metres, compression positive. FL, FR, RL, RR.
    pub suspension: [f32; 4],
    /// ACE's waveforms, -1 to +1: kerb, slip, road, ABS.
    pub vib: [f32; 4],
}

impl Frame {
    pub fn telemetry(&self) -> crate::feel::Telemetry {
        crate::feel::Telemetry {
            gas: self.gas,
            brake: self.brake,
            speed: self.speed_kmh,
            slip: self.slip,
            abs: self.abs,
            tc: self.tc,
        }
    }
}

/// Seconds per physics frame.
pub const FRAME: f32 = 0.003;

// ---------- What's under the tyres ----------

/// What ACE's kerb waveform says the car is on. The waveform is a sawtooth whose height and length
/// (in metres of road) depend only on the surface, so the two together work as a label. Heights and
/// lengths are measured in 11 recordings; the names are our reading of where they turn up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub enum Kind {
    #[default]
    Track,
    /// 0.10 high, every 0.5 m: a low kerb, confirmed while driving.
    LowKerb,
    /// 0.15 to 0.60 high.
    Kerb,
    /// 0.10 high, every 0.6 m: grass and gravel alike, confirmed while driving.
    OffTrack,
    /// Low like grass, but with another length: never seen so far. Treated as off the track.
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Surface {
    pub kind: Kind,
    /// The sawtooth's height.
    pub height: f32,
    /// Its length, in metres.
    pub length: f32,
}

#[derive(Clone, Debug, Default)]
struct Surfaces {
    /// Newest last: metres covered since the sample before, the waveform, and its slope per metre.
    recent: VecDeque<(f32, f32, f32)>,
    now: Surface,
    /// Seconds, and metres, since the waveform was last there. It also passes through 0 on its own.
    silent: f32,
    skipped: f32,
}

impl Surfaces {
    fn update(&mut self, f: &Frame, dt: f32) {
        let (v, metres) = (f.vib[0], f.speed_kmh / 3.6 * dt);
        if v == 0.0 || metres < 0.005 {
            self.silent += dt;
            self.skipped += metres;
            // Crossing from one kerb stone to the next leaves short gaps.
            if self.silent > 0.06 {
                (self.now, self.recent) = (Surface::default(), VecDeque::new());
            }
            return;
        }
        let metres = metres + std::mem::take(&mut self.skipped);
        self.silent = 0.0;
        // The sawtooth only rises, so a fall is its jump back to the start: skip that one.
        let slope = self.recent.back().map_or(0.0, |p| (v - p.1) / metres);
        self.recent.push_back((metres, v, slope));
        while self.recent.len() > 3 && self.recent.iter().skip(1).map(|r| r.0).sum::<f32>() > 0.9 {
            self.recent.pop_front();
        }
        let covered: f32 = self.recent.iter().map(|r| r.0).sum();
        let mut slopes: Vec<f32> = self.recent.iter().map(|r| r.2).filter(|&s| s > 0.05).collect();
        if covered < 0.5 || slopes.is_empty() {
            return;
        }
        slopes.sort_by(f32::total_cmp);
        let slope = slopes[slopes.len() / 2];
        let peak = self.recent.iter().fold(0.0f32, |a, r| a.max(r.1.abs()));
        // Samples rarely land on the very top: take the nearest height seen in the recordings.
        let height = [0.1f32, 0.15, 0.3, 0.5, 0.6].into_iter().find(|h| peak <= h * 1.04).unwrap_or(peak);
        let length = 2.0 * height / slope;
        let kind = match () {
            _ if height > 0.12 => Kind::Kerb,
            _ if (length - 0.5).abs() < 0.04 => Kind::LowKerb,
            _ if (length - 0.6).abs() < 0.05 => Kind::OffTrack,
            _ => Kind::Unknown,
        };
        self.now = Surface { kind, height, length };
    }
}

// ---------- Impacts ----------

/// An impact is a jump in horizontal g; how hard it was is how much the car's velocity changed. The
/// peak g lasts a frame or two and the app can miss it, but the change in velocity stays.
#[derive(Clone, Debug, Default)]
struct Impacts {
    /// Over the last 40 ms, newest last: seconds since the sample before, horizontal g, velocity.
    recent: VecDeque<(f32, f32, [f32; 2])>,
    /// Seconds since the last hit started.
    since: f32,
    /// The change in velocity of the hit still growing, in m/s.
    pub change: f32,
}

/// The smallest change in velocity that is a hit, in m/s. Bumps and kerbs stay below it.
const HIT_FROM: f32 = 0.5;
/// The change at full strength. The hardest crashes recorded changed it by 8 to 12 m/s.
const HIT_FULL: f32 = 9.0;

impl Impacts {
    fn update(&mut self, f: &Frame, dt: f32, s: &mut Scene) {
        self.recent.push_back((dt, f.acc_g[0].hypot(f.acc_g[2]), f.velocity));
        while self.recent.iter().map(|r| r.0).sum::<f32>() > 0.04 + dt && self.recent.len() > 3 {
            self.recent.pop_front();
        }
        self.since += dt;
        let low = self.recent.iter().map(|r| r.1).fold(f32::MAX, f32::min);
        let high = self.recent.iter().map(|r| r.1).fold(0.0, f32::max);
        let old = self.recent[0].2;
        let d = [f.velocity[0] - old[0], f.velocity[1] - old[1]];
        let change = d[0].hypot(d[1]);
        let strength = (change / HIT_FULL).clamp(0.0, 1.0).sqrt();
        if change < HIT_FROM || high - low < 3.0 {
            return;
        }
        // Scraping along a wall hits many times a second; a harder blow still comes through.
        if self.since > 0.25 || (self.since > 0.08 && strength > s.hit_strength * 1.3) {
            (self.since, self.change) = (0.0, change);
            s.hits += 1;
            s.hit_strength = strength;
            s.hit_side = (d[0] / change).clamp(-1.0, 1.0);
        } else if self.since < 0.08 && strength > s.hit_strength {
            (s.hit_strength, self.change) = (strength, change);
        }
    }
}

// ---------- The rest ----------

/// Follows the size of a signal: jumps up to each peak, falls away over `release` seconds.
fn follow(env: &mut f32, x: f32, release: f32, dt: f32) {
    *env = if x > *env { x } else { *env * (-dt / release).exp() };
}

/// The slip angle, in degrees, where the front tyres grip most, learned while driving (issue #19).
#[derive(Clone, Debug)]
pub struct Limit(pub f32);
impl Default for Limit {
    fn default() -> Self {
        Limit(5.5)
    }
}
impl Limit {
    fn learn(&mut self, f: &Frame, front: f32, rear: f32, dt: f32) {
        // Not while the rear is sliding: then the fronts point wherever the driver catches it.
        if f.speed_kmh > 40.0 && f.acc_g[0].abs() > 0.5 && front < 15.0 && rear < front * 1.2 {
            self.0 = (self.0 + dt * if front > self.0 { 0.46 } else { -0.04 }).clamp(4.0, 9.0);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Derive {
    pub limit: Limit,
    /// Learn the limit while driving. Otherwise it stays as set.
    pub learn: bool,
    pub scene: Scene,
    prev: Option<Frame>,
    /// Suspension speed squared on each wheel, smoothed: which side is on the kerb, how rough it is.
    shake: [f32; 4],
    surfaces: Surfaces,
    impacts: Impacts,
    kerb: f32,
    off: f32,
    gear: i32,
}

impl Derive {
    pub fn surface(&self) -> Surface {
        self.surfaces.now
    }
    pub fn change(&self) -> f32 {
        self.impacts.change
    }

    /// The newest frame. The app looks about every 4 ms, so some frames are never seen.
    pub fn update(&mut self, f: &Frame) {
        let gone = self.prev.map_or(1, |p| f.packet.wrapping_sub(p.packet)).clamp(1, 16);
        let dt = gone as f32 * FRAME;
        self.surfaces.update(f, dt);
        let surface = self.surfaces.now;
        let s = &mut self.scene;
        self.impacts.update(f, dt, s);
        s.speed_kmh = f.speed_kmh;
        s.ace = f.vib;

        if let Some(p) = self.prev {
            for w in 0..4 {
                let v = (f.suspension[w] - p.suspension[w]) / dt;
                self.shake[w] += (v * v - self.shake[w]) * (dt / 0.1).min(1.0);
            }
        }
        // The side that's on the kerb is the one where the suspension moves most.
        let sides = [self.shake[0] + self.shake[2], self.shake[1] + self.shake[3]];
        let most = sides[0].max(sides[1]).max(1e-9);

        let off = matches!(surface.kind, Kind::OffTrack | Kind::Unknown);
        let kerb = if off { 0.0 } else { surface.height * 2.0 };
        follow(&mut self.kerb, kerb.min(1.0), 0.06, dt);
        s.kerb = sides.map(|x| self.kerb * x / most);
        if kerb > 0.0 {
            s.kerb_m = surface.length;
        }
        // Off the track, the ground itself is rough: the suspension says how much, side by side.
        // It fades out at walking pace.
        let fade = ((f.speed_kmh - 5.0) / 25.0).clamp(0.0, 1.0);
        follow(&mut self.off, if off { fade } else { 0.0 }, 0.08, dt);
        s.off = sides.map(|x| self.off * (0.35 + 1.5 * (x / 2.0).sqrt()).min(1.0) * (1.4 * (x / most).sqrt()).min(1.0));

        follow(&mut s.road, f.vib[2].abs().min(1.0), 0.3, dt);

        // Each axle's slip angle as a share of the limit. The smaller of its two wheels: the inner
        // one can read high with no load on it. Slip angles mean little at walking pace.
        let deg = |a: f32, b: f32| a.abs().min(b.abs()).to_degrees();
        let (front, rear) = (deg(f.angle[0], f.angle[1]), deg(f.angle[2], f.angle[3]));
        if self.learn {
            self.limit.learn(f, front, rear, dt);
        }
        let fade = ((f.speed_kmh - 15.0) / 20.0).clamp(0.0, 1.0);
        (s.front, s.rear) = (front / self.limit.0 * fade, rear / self.limit.0 * fade);
        (s.rpm, s.max_rpm, s.gas) = (f.rpm, f.max_rpm, f.gas);

        // Gear changes pass through neutral for a few frames (issue #2): compare real gears only.
        if f.gear >= 2 {
            if self.gear >= 2 && f.gear != self.gear {
                (s.shifts, s.shift_up) = (s.shifts + 1, f.gear > self.gear);
            }
            self.gear = f.gear;
        }
        self.prev = Some(*f);
    }

    /// Not driving: everything continuous stops; counters stay.
    pub fn quiet(&mut self) {
        crate::synth::Clip::quiet(&mut self.scene);
        (self.kerb, self.off, self.prev, self.shake) = (0.0, 0.0, None, [0.0; 4]);
        (self.surfaces, self.impacts) = (Surfaces::default(), Impacts::default());
    }
}

/// 22 seconds of a real drive (issue #7's recordings), cut out by `tools/stretches.py`.
pub struct Stretch {
    pub name: &'static str,
    pub about: &'static str,
    data: &'static [u8],
}

macro_rules! stretch {
    ($name:literal, $about:literal, $file:literal) => {
        Stretch { name: $name, about: $about, data: include_bytes!(concat!("rec/", $file, ".bin")) }
    };
}

pub const STRETCHES: [Stretch; 6] = [
    stretch!("Kerbs", "AMG GT2 at Monza, using the left kerbs, many shifts", "kerbs"),
    stretch!("A bit of everything", "Caterham: kerbs, shifts, rear slides and some grass", "busy"),
    stretch!("Concrete slabs", "RS 3 at the Nordschleife: the ±0.5 surface, every 3 m", "slabs"),
    stretch!("Light taps", "AMG GT2: several knocks, then harder ones", "taps"),
    stretch!("Heavy crash", "AMG GT2: a 251 km/h crash, across the grass, walls", "crash"),
    stretch!("Off and back on", "Electric Junior: onto the grass at 138 km/h", "grass"),
];

impl Stretch {
    fn f32(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.data[at..at + 4].try_into().unwrap())
    }
    pub fn frames(&self) -> usize {
        self.f32(0).to_bits() as usize
    }
    pub fn seconds(&self) -> f32 {
        self.frames() as f32 * FRAME
    }
    /// The car's grip limit, worked out from its whole recording in issue #19.
    pub fn limit(&self) -> f32 {
        self.f32(12)
    }
    pub fn frame(&self, i: usize) -> Frame {
        let cols = self.f32(4).to_bits() as usize;
        let v = |c: usize| {
            let at = 16 + 4 * cols + 2 * (i * cols + c);
            i16::from_le_bytes([self.data[at], self.data[at + 1]]) as f32 * self.f32(16 + 4 * c)
        };
        let four = |c: usize| std::array::from_fn(|k| v(c + k));
        Frame {
            packet: i as u32,
            status: 2,
            speed_kmh: v(0),
            gas: v(1),
            brake: v(2),
            rpm: v(3),
            gear: v(4).round() as i32,
            acc_g: [v(5), 0.0, v(6)],
            suspension: four(7),
            slip: four(11),
            angle: four(15),
            vib: four(19),
            abs: v(23) > 0.5,
            tc: v(24) > 0.5,
            velocity: [v(25), v(26)],
            max_rpm: self.f32(8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Haptics, Mixing, Tuning, axle_levels};

    #[test]
    fn upshift_through_neutral_counts_once() {
        let mut d = Derive::default();
        for (packet, gear) in [3, 3, 1, 1, 4, 4].into_iter().enumerate() {
            d.update(&Frame { gear, packet: packet as u32, ..Frame::default() });
        }
        assert!(d.scene.shifts == 1 && d.scene.shift_up);
    }

    /// Drives each sawtooth at several speeds, seeing one frame in one or two, as the app does.
    #[test]
    fn surfaces_by_waveform() {
        for (height, length, kind) in [(0.1, 0.5, Kind::LowKerb), (0.1, 0.6, Kind::OffTrack), (0.3, 0.8, Kind::Kerb), (0.5, 3.0, Kind::Kerb), (0.6, 0.8, Kind::Kerb), (0.1, 0.3, Kind::Unknown)] {
            for speed_kmh in [40.0, 100.0, 180.0] {
                let mut d = Derive::default();
                let mut packet = 0;
                for i in 0..150 {
                    packet += 1 + (i % 3 == 0) as u32;
                    let x = speed_kmh / 3.6 * packet as f32 * FRAME / length;
                    let vib = [height * (2.0 * x.fract() - 1.0), 0.0, 0.0, 0.0];
                    d.update(&Frame { packet, speed_kmh, vib, ..Frame::default() });
                }
                assert_eq!(d.surface().kind, kind, "{height} every {length} m at {speed_kmh}: {:?}", d.surface());
            }
        }
    }

    /// Print what each real stretch turns into, with the haptics rendered for every mixing mode.
    #[test]
    fn stretches() {
        for st in &STRETCHES {
            let mut d = Derive { limit: Limit(st.limit()), ..Derive::default() };
            let mut mixes = [Mixing::Clip, Mixing::Limit, Mixing::Duck].map(|m| (m, Haptics::default(), 0.0f32));
            let (mut on, mut slides, mut hits, mut last) = ([0u32; 5], [0u32; 2], vec![], (0, 0.0));
            let mut buf = [[0.0f32; 2]; 192];
            let steps = (st.seconds() / 0.004) as usize;
            for i in 0..steps {
                d.update(&st.frame(((i as f32 * 0.004 / FRAME) as usize).min(st.frames() - 1)));
                on[d.surface().kind as usize] += 1;
                let t = Tuning::default();
                let (f, r) = axle_levels(&t, &d.scene);
                slides = [slides[0] + (f > 0.2) as u32, slides[1] + (r > 0.2) as u32];
                if d.scene.hits != last.0 {
                    hits.push(String::new());
                }
                if let Some(h) = hits.last_mut().filter(|_| (d.scene.hits, d.scene.hit_strength) != last) {
                    *h = format!("{:.1}s {:.2} side {:+.1}", i as f32 * 0.004, d.scene.hit_strength, d.scene.hit_side);
                }
                last = (d.scene.hits, d.scene.hit_strength);
                for (m, h, sum) in &mut mixes {
                    h.render(&d.scene, &Tuning { mixing: *m, ..t }, &mut buf);
                    *sum += buf.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>();
                }
            }
            let s = |n: u32| n as f32 * 0.004;
            println!("{:<20} edge {:.1} kerb {:.1} grass {:.1} unknown {:.1} s; front {:.1} rear {:.1} s; {} shifts", st.name, s(on[1]), s(on[2]), s(on[3]), s(on[4]), s(slides[0]), s(slides[1]), d.scene.shifts);
            println!("    hits: {hits:?}");
            for (m, h, sum) in &mixes {
                println!("    {m:?}: rms {:.3}, didn't fit {:.2}%", (sum / (steps * 384) as f32).sqrt(), 100.0 * h.over.0 as f32 / h.over.1 as f32);
            }
        }
    }
}
