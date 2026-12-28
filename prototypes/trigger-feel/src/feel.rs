//! The trigger feel model, and the part of this prototype worth keeping. Pure: telemetry, trigger
//! positions and elapsed time in, trigger effects and grip strength out. No I/O.
//!
//! - **Weight** is a force curve over the travel, either held in the controller as ten zones or
//!   recomputed by the app from the trigger's position.
//! - **Events** (ABS, wheel lock, TC, wheelspin) each have an envelope that fades in and out. The
//!   strongest (or first, by priority) event on a trigger changes its weight in one of four ways:
//!   pulses of weight, vibration along the travel, weight falling away, or a buzz in the grips.
//! - **Issue #18:** the rev limiter is a fifth event, on the throttle with TC and wheelspin. It can
//!   also pulse in time with the engine's own cut (`Style::Cut`).

use crate::report::{OFF, simple_feedback, vibrate, weight};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum WeightMode {
    /// A ten-zone curve held in the controller. It never waits for the app.
    Held,
    /// One force, recomputed by the app from the trigger position on every input report.
    Follow,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Steps {
    /// Official mode 0x21: 8 strength steps.
    Zones,
    /// Unofficial mode 0x01: 255 strength steps.
    Fine,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Style {
    Off,
    /// The weight catches and lets go, `hz` times a second.
    Pulse,
    /// The trigger switches to its vibration mode, shaped along the travel.
    Vibrate,
    /// The weight drains away while the event lasts.
    FallAway,
    /// The trigger keeps its weight; the grips buzz instead.
    Grips,
    // Issue #15: official-only pulses, for when the unofficial mode 0x01 is missing.
    /// The held curve stays; the trigger is switched Off for `gap_ms` at the end of each beat.
    OffGap,
    /// The held curve stays; a vibration burst (`burst_hz`) replaces it for `gap_ms` of each beat.
    BurstGap,
    /// The held curve stays; the trigger strength reduction (byte 37) rises between catches.
    PowerPulse,
    /// Issue #18, limiter only: like `Pulse`, but the weight catches each time the engine cuts
    /// (rpm within `cut_rpm` of the redline) instead of at a set rate.
    Cut,
    /// Issue #18, limiter only, official modes: the held curve stays, and a vibration burst
    /// (`burst_hz`, strength `peak`) plays each time the engine cuts, for at least `gap_ms`.
    CutBurst,
}

impl Event {
    /// How much of the weight lets go at this point in the travel.
    fn drop_at(&self, x: f32, wall_at: f32) -> f32 {
        lerp(self.drop, self.drop_end.unwrap_or(self.drop), ramp(x, wall_at, 1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Coincide {
    /// The event with the highest level owns the trigger.
    Strongest,
    /// The first active event in order owns it: ABS before lock, TC before wheelspin.
    Priority,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Curve {
    /// Force just off rest, 0 to 1.
    pub start: f32,
    /// Force where the wall begins.
    pub before_wall: f32,
    /// Travel where the wall begins, 0 to 1.
    pub wall_at: f32,
    /// Force at full press.
    pub end: f32,
    /// Multiplies the whole curve: the per-trigger strength control.
    pub strength: f32,
}

impl Default for Curve {
    fn default() -> Self {
        Curve { start: 0.35, before_wall: 0.75, wall_at: 0.85, end: 1.0, strength: 1.0 }
    }
}

impl Curve {
    /// Force from 0 to 1 at travel x, from 0 (released) to 1 (fully pressed).
    pub fn at(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        let w = self.wall_at.clamp(0.05, 1.0);
        let f = if x <= w {
            lerp(self.start, self.before_wall, x / w)
        } else {
            lerp(self.before_wall, self.end, (x - w) / (1.0 - w).max(1e-3))
        };
        (f * self.strength).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    pub style: Style,
    /// Beats or vibration per second. 0 makes a grip buzz steady.
    pub hz: f32,
    /// Pulse: force at each catch. Vibrate: amplitude at the top of the travel. Grips: strength.
    pub peak: f32,
    /// Vibrate: amplitude at full press.
    pub peak_end: f32,
    /// Pulse: share of the weight that lets go between catches. FallAway: share that drains.
    pub drop: f32,
    /// Issue #101, Pulse and Cut: what `drop` rises to at full press, from the wall onwards.
    pub drop_end: Option<f32>,
    /// Issue #101, Pulse and Cut: how much of the way from the weight up to `peak` a catch pushes. At
    /// 0 the trigger only lets go.
    pub push: f32,
    /// Pulse and Grips: share of each beat spent caught.
    pub duty: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// Once started, keep going at least this long, bridging short gaps.
    pub hold_ms: f32,
    /// OffGap and BurstGap: length of the gap in each beat, at full strength.
    pub gap_ms: f32,
    /// BurstGap: vibration frequency of the burst.
    pub burst_hz: f32,
}

impl Default for Event {
    fn default() -> Self {
        Event {
            style: Style::Pulse,
            hz: 16.0,
            peak: 0.8,
            peak_end: 0.8,
            drop: 0.8,
            drop_end: None,
            push: 1.0,
            duty: 0.4,
            attack_ms: 30.0,
            release_ms: 100.0,
            hold_ms: 0.0,
            gap_ms: 15.0,
            burst_hz: 60.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    /// Braking slip (as a positive number) where lock starts to be felt, and where it is full.
    pub lock_from: f32,
    pub lock_full: f32,
    /// Driving slip where wheelspin starts to be felt, and where it is full.
    pub spin_from: f32,
    pub spin_full: f32,
    /// Slip effects fade out below this speed in km/h, where slip values blow up.
    pub min_speed: f32,
    /// Issue #18: rpm below the redline (`currentMaxRpm`) where the limiter starts to be felt, and
    /// where it is full. On ACE's limiter, rpm bounces between about 100 below and 40 above.
    pub limiter_from: f32,
    pub limiter_full: f32,
    /// `Style::Cut`: the weight is caught while rpm is within this much of the redline.
    pub cut_rpm: f32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            lock_from: 0.3,
            lock_full: 0.8,
            spin_from: 0.2,
            spin_full: 0.6,
            min_speed: 20.0,
            // Gamepad Assist's ramp.
            limiter_from: 180.0,
            limiter_full: 35.0,
            cut_rpm: 30.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub weight_mode: WeightMode,
    pub steps: Steps,
    pub brake: Curve,
    pub throttle: Curve,
    pub abs: Event,
    pub lock: Event,
    pub tc: Event,
    pub spin: Event,
    pub limiter: Event,
    pub coincide: Coincide,
    pub thresholds: Thresholds,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            weight_mode: WeightMode::Held,
            steps: Steps::Zones,
            brake: Curve::default(),
            throttle: Curve { start: 0.2, before_wall: 0.45, wall_at: 0.9, end: 0.6, strength: 1.0 },
            abs: Event::default(),
            // Issue #9's choice: lock pulses at 8 Hz.
            lock: Event { hz: 8.0, drop: 0.85, attack_ms: 50.0, release_ms: 135.0, ..Event::default() },
            tc: Event { hz: 25.0, peak: 0.55, drop: 0.6, duty: 0.5, attack_ms: 10.0, release_ms: 60.0, hold_ms: 100.0, ..Event::default() },
            spin: Event { hz: 20.0, peak: 0.6, drop: 0.7, attack_ms: 18.0, ..Event::default() },
            // Issue #18's starting point: Gamepad Assist's limiter, a 28 Hz pulse peaking at 0.78.
            limiter: Event { hz: 28.0, peak: 0.78, drop: 0.8, duty: 0.4, attack_ms: 30.0, release_ms: 100.0, ..Event::default() },
            coincide: Coincide::Strongest,
            thresholds: Thresholds::default(),
        }
    }
}

/// The telemetry the triggers need, from ACE or made up by the bench.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Telemetry {
    pub speed: f32,
    pub gas: f32,
    pub brake: f32,
    /// Per wheel: negative under braking, positive under power. A locked wheel reads -1.
    pub slip: [f32; 4],
    pub abs: bool,
    pub tc: bool,
    /// Issue #18: engine rpm and the car's redline (`currentMaxRpm`). Electric cars get no limiter.
    pub rpm: f32,
    pub max_rpm: f32,
    pub electric: bool,
}

/// Order of events everywhere: ABS and lock on the brake; TC, wheelspin and the limiter on the
/// throttle. With `Coincide::Priority`, earlier wins.
pub const N: usize = 5;
pub const EVENTS: [&str; N] = ["ABS", "Lock", "TC", "Wheelspin", "Limiter"];
const BRAKE_EVENTS: &[usize] = &[0, 1];
const THROTTLE_EVENTS: &[usize] = &[2, 3, 4];

#[derive(Clone, Copy, Default)]
struct Envelope {
    level: f32,
    held: f32,
    quiet_ms: f32,
    phase: f32,
}

impl Envelope {
    fn advance(&mut self, ev: &Event, mut target: f32, dt: f32) {
        if ev.style == Style::Off {
            target = 0.0;
        }
        if target > 0.0 {
            (self.held, self.quiet_ms) = (target, 0.0);
        } else {
            self.quiet_ms += dt * 1000.0;
            if self.quiet_ms < ev.hold_ms {
                target = self.held;
            }
        }
        let ms = dt * 1000.0;
        self.level = if target > self.level {
            (self.level + ms / ev.attack_ms.max(1.0)).min(target)
        } else {
            (self.level - ms / ev.release_ms.max(1.0)).max(target)
        };
        // Each event starts on a catch, and keeps its own rhythm.
        self.phase = if self.level > 0.0 { (self.phase + dt * ev.hz.max(0.0)).fract() } else { 0.0 };
    }
    fn caught(&self, ev: &Event) -> bool {
        ev.hz <= 0.0 || self.phase < ev.duty
    }
    /// OffGap and BurstGap: in the gap at the end of the beat. The gap grows with the level.
    fn in_gap(&self, ev: &Event) -> bool {
        let share = (ev.gap_ms / 1000.0 * ev.hz * self.level).clamp(0.0, 0.9);
        ev.hz > 0.0 && self.phase >= 1.0 - share
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TriggerOut {
    pub effect: [u8; 11],
    /// "weight" or "vibration": what the trigger is doing now.
    pub kind: &'static str,
    /// The event that owns the trigger, or "".
    pub owner: &'static str,
    /// The force (or amplitude) in each zone, 0 to 1, before rounding.
    pub zones: [f32; 10],
    /// Trigger strength reduction this trigger asks for, 0 to 10 (PowerPulse).
    pub reduction: u8,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Out {
    pub left: TriggerOut,
    pub right: TriggerOut,
    /// Strength of both grip motors, 0-255.
    pub motor: u8,
    /// Trigger strength reduction, 0 to 10. One field for both triggers: the larger request wins.
    pub reduction: u8,
    pub targets: [f32; N],
    pub levels: [f32; N],
    /// Issue #18: the engine is cutting now (rpm within `cut_rpm` of the redline).
    pub cut: bool,
}

#[derive(Default)]
pub struct Feel {
    env: [Envelope; N],
    cut: bool,
    /// `Style::CutBurst`: time left in the current burst, in ms.
    burst_ms: f32,
}

impl Feel {
    pub fn reset(&mut self) {
        *self = Feel::default();
    }

    /// One step. `l2` and `r2` are the controller's own trigger positions, 0 to 1.
    pub fn step(&mut self, p: &Params, t: &Telemetry, l2: f32, r2: f32, dt: f32) -> Out {
        let events = [&p.abs, &p.lock, &p.tc, &p.spin, &p.limiter];
        let targets = targets(p, t);
        let cut = t.max_rpm > 0.0 && t.rpm >= t.max_rpm - p.thresholds.cut_rpm;
        self.burst_ms = if cut && !self.cut { p.limiter.gap_ms } else { (self.burst_ms - dt * 1000.0).max(0.0) };
        self.cut = cut;
        for i in 0..N {
            self.env[i].advance(events[i], targets[i], dt);
        }
        let mut motor = 0.0f32;
        for i in 0..N {
            let (ev, env) = (events[i], &self.env[i]);
            if ev.style == Style::Grips && env.caught(ev) {
                motor = motor.max(env.level * ev.peak);
            }
        }
        let (left, right) =
            (self.trigger(p, &p.brake, l2, BRAKE_EVENTS, &events), self.trigger(p, &p.throttle, r2, THROTTLE_EVENTS, &events));
        Out {
            reduction: left.reduction.max(right.reduction),
            left,
            right,
            motor: (motor.clamp(0.0, 1.0) * 255.0).round() as u8,
            targets,
            levels: self.env.map(|e| e.level),
            cut: self.cut,
        }
    }

    fn trigger(&self, p: &Params, curve: &Curve, pos: f32, ids: &[usize], events: &[&Event; N]) -> TriggerOut {
        let candidates = ids.iter().copied().filter(|&i| {
            !matches!(events[i].style, Style::Off | Style::Grips) && self.env[i].level > 0.02
        });
        let owner = match p.coincide {
            Coincide::Strongest => candidates.max_by(|&a, &b| self.env[a].level.total_cmp(&self.env[b].level)),
            Coincide::Priority => candidates.min(),
        };
        let name = owner.map_or("", |i| EVENTS[i]);

        if let Some(i) = owner
            && events[i].style == Style::Vibrate
        {
            let (ev, e) = (events[i], self.env[i].level);
            let amps: [f32; 10] = std::array::from_fn(|n| e * lerp(ev.peak, ev.peak_end, n as f32 / 9.0));
            let q = amps.map(q8);
            // Below a feelable amplitude, the weight comes back instead.
            if q.iter().any(|&a| a > 0) {
                let hz = ev.hz.clamp(1.0, 255.0).round() as u8;
                return TriggerOut { effect: vibrate(q, hz), kind: "vibration", owner: name, zones: amps, reduction: 0 };
            }
        }

        // Issue #15: official-only beats over the held curve.
        let mut reduction = 0;
        if let Some(i) = owner {
            let (ev, env) = (events[i], &self.env[i]);
            match ev.style {
                Style::OffGap if env.in_gap(ev) => {
                    return TriggerOut { effect: OFF, kind: "off", owner: name, zones: [0.0; 10], reduction: 0 };
                }
                Style::CutBurst if self.cut || self.burst_ms > 0.0 => {
                    let amps = [env.level * ev.peak; 10];
                    let hz = ev.burst_hz.clamp(1.0, 255.0).round() as u8;
                    return TriggerOut { effect: vibrate(amps.map(q8), hz), kind: "vibration", owner: name, zones: amps, reduction: 0 };
                }
                Style::BurstGap if env.in_gap(ev) => {
                    let amps = [env.level * ev.peak; 10];
                    let hz = ev.burst_hz.clamp(1.0, 255.0).round() as u8;
                    return TriggerOut { effect: vibrate(amps.map(q8), hz), kind: "vibration", owner: name, zones: amps, reduction: 0 };
                }
                Style::PowerPulse if !env.caught(ev) => reduction = (ev.drop * env.level * 10.0).round() as u8,
                _ => {}
            }
        }

        let shape = |f: f32| match owner {
            None => f,
            Some(i) => {
                let (ev, env) = (events[i], &self.env[i]);
                let e = env.level;
                match ev.style {
                    Style::Pulse if env.caught(ev) => lerp(f, f.max(ev.peak), e * ev.push),
                    Style::Cut if self.cut => lerp(f, f.max(ev.peak), e * ev.push),
                    Style::Pulse | Style::Cut | Style::FallAway => f * (1.0 - ev.drop_at(pos, curve.wall_at) * e),
                    _ => f,
                }
            }
        };
        // Issue #9, on hardware: changing a held curve's strengths isn't felt by a still finger
        // (only heard), while the app-updated force physically moves the trigger. So a held curve
        // hands over to the app's force for as long as a pulse or fall-away event owns the trigger.
        let handover = owner.is_some_and(|i| matches!(events[i].style, Style::Pulse | Style::Cut | Style::FallAway));
        match p.weight_mode {
            WeightMode::Held if !handover => {
                let zones: [f32; 10] = std::array::from_fn(|n| shape(curve.at(n as f32 / 9.0)));
                TriggerOut { effect: weight(zones.map(q8)), kind: "weight", owner: name, zones, reduction }
            }
            WeightMode::Held | WeightMode::Follow => {
                let f = shape(curve.at(pos));
                let effect = match p.steps {
                    Steps::Zones => weight([q8(f); 10]),
                    Steps::Fine => simple_feedback((f * 255.0).round() as u8),
                };
                TriggerOut { effect, kind: "weight", owner: name, zones: [f; 10], reduction }
            }
        }
    }
}

/// How strongly each event is happening right now, 0 to 1, before fading.
fn targets(p: &Params, t: &Telemetry) -> [f32; N] {
    let th = &p.thresholds;
    let fade = if th.min_speed <= 0.0 { 1.0 } else { smoothstep(th.min_speed * 0.5, th.min_speed, t.speed) };
    let braking = if t.brake > 0.02 { 1.0 } else { 0.0 };
    let driving = if t.gas > 0.02 { 1.0 } else { 0.0 };
    let lock = -t.slip.iter().fold(0.0f32, |a, &s| a.min(s));
    let spin = t.slip.iter().fold(0.0f32, |a, &s| a.max(s));
    [
        if t.abs { braking } else { 0.0 },
        ramp(lock, th.lock_from, th.lock_full) * fade * braking,
        if t.tc { driving } else { 0.0 },
        ramp(spin, th.spin_from, th.spin_full) * fade * driving,
        // Issue #18: rpm against the redline, only on the throttle (a bad downshift overrevs with
        // the throttle shut), never in an electric car.
        if t.electric || t.max_rpm <= 0.0 {
            0.0
        } else {
            ramp(t.rpm - t.max_rpm, -th.limiter_from, -th.limiter_full) * driving
        },
    ]
}

fn q8(f: f32) -> u8 {
    (f * 8.0).round().clamp(0.0, 8.0) as u8
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

pub fn ramp(x: f32, from: f32, full: f32) -> f32 {
    if full <= from {
        return if x >= from { 1.0 } else { 0.0 };
    }
    ((x - from) / (full - from)).clamp(0.0, 1.0)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ramp(x, a, b);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The forces that ABS settles into with the brake this far down.
    fn abs_forces(push: f32, drop: f32, l2: f32) -> Vec<u8> {
        let mut p = Params { steps: Steps::Fine, ..Params::default() };
        (p.abs.push, p.abs.drop) = (push, p.abs.drop * drop);
        let t = Telemetry { speed: 120.0, brake: l2, abs: true, ..Default::default() };
        let mut feel = Feel::default();
        let forces: Vec<u8> = (0..200).map(|_| feel.step(&p, &t, l2, 0.0, 0.004).left.effect[2]).collect();
        forces[50..].iter().copied().collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Issue #101: the trial has to compare what the app really did.
    #[test]
    fn softer_versions_match_the_apps_gains() {
        assert_eq!(abs_forces(1.0, 1.0, 0.6), [32, 204]);
        assert_eq!(abs_forces(0.5, 0.5, 0.6), [97, 183]);
        assert_eq!(abs_forces(0.5, 0.5, 1.0), [153, 255]);
    }

    #[test]
    fn letting_go_further_only_changes_what_is_past_the_wall() {
        let e = Event { drop_end: Some(1.0), ..Event::default() };
        for (x, drop) in [(0.6, 0.8), (0.85, 0.8), (0.925, 0.9), (1.0, 1.0)] {
            assert!((e.drop_at(x, 0.85) - drop).abs() < 0.001, "at {x}");
        }
        assert_eq!(Event::default().drop_at(1.0, 0.85), 0.8);
    }
}
