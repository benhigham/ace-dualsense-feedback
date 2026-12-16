//! ACE telemetry to a grip scene. Pure. Offsets and meanings are from the telemetry research
//! (issue #2) and the recordings (issue #7); the effects drawn from them are untested guesses.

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

#[derive(Clone, Debug, Default)]
pub struct Derive {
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
        (s.kerb, s.road, s.slide, s.ace) = ([0.0; 2], 0.0, 0.0, [0.0; 4]);
        self.kerb = 0.0;
        self.prev = None;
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
}
