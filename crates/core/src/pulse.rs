use std::time::Duration;

use crate::frame::Trigger;

/// How an event's pulse feels. The force and the depth are percentages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    /// The force it pushes back with, unless the resistance is higher.
    pub force: u8,
    /// How much of the resistance goes when the trigger lets go.
    pub depth: u8,
    /// How long it takes to fade in.
    pub attack: Duration,
    /// How long it takes to fade out.
    pub release: Duration,
}

/// A pulse that beats at its own rate. Each beat pushes back and then lets go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteadyPulse {
    pub pulse: Pulse,
    /// Beats a second.
    pub frequency: u8,
    /// How much of each beat is spent pushing back, as a percentage.
    pub duty_cycle: u8,
}

/// Follows one event on one trigger from step to step, fading its pulse in and out.
#[derive(Debug, Default)]
pub(crate) struct PulsingEvent {
    /// How far the pulse has faded in, from 0 to 1.
    level: f32,
    /// How long it carries on for when the event stops, before it fades out.
    hold: Duration,
    /// How much of the hold is left.
    hold_left: Duration,
    /// How strongly the event last happened, from 0 to 1, which is as far as it fades in.
    strength: f32,
    /// Whether the event was happening at the last step.
    happening: bool,
    /// How long it has been felt for, which is what the beats follow. It carries on through a gap
    /// that's too short for the pulse to fade out.
    felt_for: Duration,
    last_step: Duration,
}

impl PulsingEvent {
    /// An event that ACE may report with gaps of up to `hold`, which aren't felt.
    pub(crate) fn with_hold(hold: Duration) -> Self {
        Self {
            hold,
            ..Self::default()
        }
    }

    /// Takes how strongly the event is happening now, from 0 to 1. As with resistance easing in, the
    /// time since the last step went by as things were then.
    pub(crate) fn update(&mut self, now: Duration, pulse: &Pulse, strength: f32) {
        let elapsed = now.saturating_sub(self.last_step);
        let held = if self.happening {
            self.hold_left = self.hold;
            elapsed
        } else {
            let held = elapsed.min(self.hold_left);
            self.hold_left -= held;
            held
        };
        self.fade(pulse, self.strength, held);
        self.fade(pulse, 0.0, elapsed - held);
        self.felt_for = match self.level > 0.0 {
            true => self.felt_for + elapsed,
            false => Duration::ZERO,
        };
        self.happening = strength > 0.0;
        if self.happening {
            self.strength = strength;
        }
        self.last_step = now;
    }

    /// Moves the level towards `target` for as long as `time`.
    fn fade(&mut self, pulse: &Pulse, target: f32, time: Duration) {
        self.level = if self.level < target {
            (self.level + time.div_duration_f32(pulse.attack)).min(target)
        } else {
            (self.level - time.div_duration_f32(pulse.release)).max(target)
        };
    }

    /// The pulse as it is now, if it beats at its own rate.
    pub(crate) fn beating(&self, steady: &SteadyPulse) -> PulseNow {
        let through_beat =
            (self.felt_for.as_secs_f64() * f64::from(steady.frequency)).fract() as f32;
        self.pushing_back_if(through_beat < share(steady.duty_cycle), &steady.pulse)
    }

    /// The pulse as it is now, if something else decides when it pushes back.
    pub(crate) fn pushing_back_if(&self, pushing_back: bool, pulse: &Pulse) -> PulseNow {
        PulseNow {
            level: self.level,
            pushing_back,
            pulse: *pulse,
        }
    }
}

/// What one event's pulse is doing at this step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PulseNow {
    /// How far it has faded in, from 0 to 1.
    level: f32,
    /// Whether it's pushing back, rather than letting go.
    pushing_back: bool,
    pulse: Pulse,
}

impl PulseNow {
    /// What a trigger at `position` does with whichever of its events is felt the most, given what it
    /// would do without any. In a tie the last one wins, so put the event that matters more after the other.
    pub(crate) fn strongest(events: &[Self], without: Trigger, position: f32) -> Trigger {
        (events.iter())
            .max_by(|a, b| a.level.total_cmp(&b.level))
            .map_or(without, |event| event.trigger(without, position))
    }

    /// What a trigger at `position` does, given what it would do without the event.
    fn trigger(&self, without: Trigger, position: f32) -> Trigger {
        if self.level == 0.0 {
            return without;
        }
        let resistance = without.force_at(position);
        let force = if self.pushing_back {
            resistance + (share(self.pulse.force) - resistance).max(0.0) * self.level
        } else {
            resistance * (1.0 - share(self.pulse.depth) * self.level)
        };
        Trigger::Force((force * 255.0).round() as u8)
    }
}

fn share(percent: u8) -> f32 {
    f32::from(percent) / 100.0
}
