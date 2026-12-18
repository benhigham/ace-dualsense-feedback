//! ACE telemetry to a grip scene. Pure. Offsets and meanings are from the telemetry research
//! (issue #2) and the recordings (issue #7).

use crate::synth::Scene;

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
    pub max_rpm: f32,
    /// An electric car gets no engine layer.
    pub electric: bool,
    /// 0 reverse, 1 neutral, 2 first.
    pub gear: i32,
    /// Lateral, vertical, longitudinal, in g with gravity removed.
    pub acc_g: [f32; 3],
    /// Metres, compression positive. FL, FR, RL, RR.
    pub suspension: [f32; 4],
    /// Sum of the five `carDamage` values.
    pub damage: f32,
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

/// Follows the size of a signal: jumps up to each peak, falls away over `release` seconds.
fn follow(env: &mut f32, x: f32, release: f32, dt: f32) {
    *env = if x > *env { x } else { *env * (-dt / release).exp() };
}

/// The slip angle, in degrees, where the front tyres grip most. It differs by car (about 4.5 to 7.5
/// in the recordings), and nothing in the telemetry gives it. On a gamepad ACE won't steer the
/// fronts much past it, so the angle that's only passed 8% of the time in corners is close.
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
    /// Suspension movement on each wheel, smoothed: tells which side is on the kerb.
    shake: [f32; 4],
    kerb: f32,
    gear: i32,
    /// Horizontal g over the last few frames, to see a sudden jump.
    recent_g: Vec<f32>,
    /// Seconds until another hit can be felt.
    hit_cooldown: f32,
}

impl Derive {
    /// One new frame, `dt` seconds after the last.
    pub fn update(&mut self, f: &Frame, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        let s = &mut self.scene;
        s.speed_kmh = f.speed_kmh;
        s.ace = f.vib;

        // Kerb: ACE's kerb waveform peaks at about 0.5. The side is where the suspension moves most.
        follow(&mut self.kerb, (f.vib[0].abs() * 2.0).min(1.0), 0.15, dt);
        if let Some(p) = self.prev {
            for w in 0..4 {
                let v = (f.suspension[w] - p.suspension[w]) / dt;
                self.shake[w] += (v * v - self.shake[w]) * (dt / 0.1).min(1.0);
            }
        }
        let (l, r) = (self.shake[0] + self.shake[2], self.shake[1] + self.shake[3]);
        let m = l.max(r).max(1e-9);
        s.kerb = [self.kerb * l / m, self.kerb * r / m];

        // Road and slide: how big ACE's own waveforms are.
        follow(&mut s.road, f.vib[2].abs().min(1.0), 0.3, dt);
        follow(&mut s.slide, f.vib[1].abs().min(1.0), 0.15, dt);

        // Each axle's slip angle as a share of the limit. The smaller of its two wheels: the inner
        // one can read high with no load on it. Slip angles mean little at walking pace.
        let deg = |a: f32, b: f32| a.abs().min(b.abs()).to_degrees();
        let (front, rear) = (deg(f.angle[0], f.angle[1]), deg(f.angle[2], f.angle[3]));
        if self.learn {
            self.limit.learn(f, front, rear, dt);
        }
        let fade = ((f.speed_kmh - 15.0) / 20.0).clamp(0.0, 1.0);
        (s.front, s.rear) = (front / self.limit.0 * fade, rear / self.limit.0 * fade);
        (s.rpm, s.max_rpm, s.gas) = (if f.electric { 0.0 } else { f.rpm }, f.max_rpm, f.gas);

        // Gear changes pass through neutral for a few frames (issue #2): compare real gears only.
        if f.gear >= 2 {
            if self.gear >= 2 && f.gear != self.gear {
                s.shifts += 1;
                s.shift_strength = if f.gear > self.gear { 1.0 } else { 0.6 };
            }
            self.gear = f.gear;
        }

        // Collision: horizontal g jumps by more than 2 g within about 30 ms, or damage goes up.
        let g = f.acc_g[0].hypot(f.acc_g[2]);
        self.recent_g.push(g);
        if self.recent_g.len() > 10 {
            self.recent_g.remove(0);
        }
        let low = self.recent_g.iter().copied().fold(f32::MAX, f32::min);
        let damaged = self.prev.is_some_and(|p| f.damage > p.damage + 1.0);
        self.hit_cooldown -= dt;
        if self.hit_cooldown <= 0.0 && (g - low > 2.0 || damaged) {
            self.hit_cooldown = 0.4;
            s.hits += 1;
            s.hit_strength = ((g - 1.0) / 5.0).clamp(0.4, 1.0);
            // Which way the car was pushed. Untested: the sign of lateral g may be the other way.
            s.hit_side = if g > 0.1 { (f.acc_g[0] / g).clamp(-1.0, 1.0) } else { 0.0 };
        }
        self.prev = Some(*f);
    }

    /// Not driving: everything continuous stops; counters stay.
    pub fn quiet(&mut self) {
        let s = &mut self.scene;
        crate::synth::Clip::quiet(s);
        self.kerb = 0.0;
        self.prev = None;
    }
}

/// 22 seconds of a real drive (issue #7's recordings), built into the program.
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

pub const STRETCHES: [Stretch; 5] = [
    stretch!("AMG GT2, normal lap", "touches the front limit in corners, many shifts", "amg-lap"),
    stretch!("AMG GT2, sliding", "big rear slides and a spin", "amg-slide"),
    stretch!("Caterham, understeer", "long front slides", "caterham-front"),
    stretch!("Caterham, oversteer", "rear slides, caught", "caterham-rear"),
    stretch!("i30 N, understeer", "front-wheel drive", "i30n-front"),
];

/// Physics frames a second, in ACE and in the stretches.
pub const FPS: f32 = 333.0;

impl Stretch {
    fn f32(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.data[at..at + 4].try_into().unwrap())
    }
    pub fn frames(&self) -> usize {
        self.f32(0).to_bits() as usize
    }
    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / FPS
    }
    /// The car's grip limit, worked out from its whole recording.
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
            max_rpm: self.f32(8),
            ..Frame::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upshift_through_neutral_counts_once() {
        let mut d = Derive::default();
        for gear in [3, 3, 1, 1, 4, 4] {
            d.update(&Frame { gear, ..Frame::default() }, 0.003);
        }
        assert_eq!((d.scene.shifts, d.scene.shift_strength), (1, 1.0));
    }

    #[test]
    fn kerb_on_the_right() {
        let mut d = Derive::default();
        for i in 0..300 {
            let bump = if i % 6 < 3 { 0.01 } else { -0.01 };
            let vib = [if i % 4 < 2 { 0.5 } else { -0.5 }, 0.0, 0.0, 0.0];
            d.update(&Frame { suspension: [0.0, bump, 0.0, bump], vib, ..Frame::default() }, 0.003);
        }
        assert!(d.scene.kerb[1] > 0.8 && d.scene.kerb[0] < 0.05, "{:?}", d.scene.kerb);
    }

    #[test]
    fn a_spike_is_one_hit() {
        let mut d = Derive::default();
        for i in 0..100 {
            let lat = if (50..55).contains(&i) { 4.0 } else { 0.2 };
            d.update(&Frame { acc_g: [lat, 0.0, 0.0], ..Frame::default() }, 0.003);
        }
        assert_eq!(d.scene.hits, 1);
        assert!(d.scene.hit_side > 0.9);
    }

    #[test]
    fn stretches_separate_front_from_rear() {
        use crate::synth::{Slides, Tuning, axle_levels};
        let t = Tuning { slides_mode: Slides::Separate, ..Tuning::default() };
        for st in &STRETCHES {
            let mut d = Derive { limit: Limit(st.limit()), ..Derive::default() };
            let mut learner = Derive { learn: true, ..Derive::default() };
            let (mut front, mut rear, mut both, mut single) = (0, 0, 0, 0);
            for i in 0..st.frames() {
                d.update(&st.frame(i), 1.0 / FPS);
                learner.update(&st.frame(i), 1.0 / FPS);
                let (f, r) = axle_levels(&t, &d.scene);
                front += (f > 0.2 && r <= 0.2) as u32;
                rear += (r > 0.2 && f <= 0.2) as u32;
                both += (f > 0.2 && r > 0.2) as u32;
                single += (d.scene.slide > 0.2) as u32;
            }
            let s = |n: u32| n as f32 / FPS;
            println!(
                "{:22} front only {:4.1} s, rear only {:4.1} s, both {:4.1} s, single effect {:4.1} s, shifts {}, hits {}, limit {:.1} learned {:.1}",
                st.name, s(front), s(rear), s(both), s(single), d.scene.shifts, d.scene.hits, d.limit.0, learner.limit.0
            );
            assert!(front + rear > 100 && d.scene.shifts > 0);
        }
    }
}
