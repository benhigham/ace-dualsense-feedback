use std::time::Duration;

use crate::frame::Trigger;

/// How an event's pulse feels. The forces and the duty cycle are percentages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    /// The force each beat starts by pushing back with, unless the resistance is higher.
    pub force: u8,
    /// How much of the resistance goes when the trigger lets go.
    pub depth: u8,
    /// Beats a second.
    pub frequency: u8,
    /// How much of each beat is spent pushing back.
    pub duty_cycle: u8,
    /// How long it takes to fade in.
    pub attack: Duration,
    /// How long it takes to fade out.
    pub release: Duration,
}

/// Follows one event on one trigger from step to step, fading its pulse in and out.
#[derive(Debug, Default)]
pub(crate) struct PulsingEvent {
    /// How far the pulse has faded in, from 0 to 1.
    level: f32,
    /// How long it has been felt for, which is what the beats follow. It carries on through a gap
    /// that's too short for the pulse to fade out.
    felt_for: Duration,
    /// Whether the event was happening at the last step.
    happening: bool,
    last_step: Duration,
}

impl PulsingEvent {
    /// As with resistance easing in, the time since the last step went by as things were then.
    pub(crate) fn update(&mut self, now: Duration, pulse: &Pulse, happening: bool) {
        let elapsed = now.saturating_sub(self.last_step);
        self.level = match self.happening {
            true => (self.level + elapsed.div_duration_f32(pulse.attack)).min(1.0),
            false => (self.level - elapsed.div_duration_f32(pulse.release)).max(0.0),
        };
        self.felt_for = match self.level > 0.0 {
            true => self.felt_for + elapsed,
            false => Duration::ZERO,
        };
        self.happening = happening;
        self.last_step = now;
    }

    /// What a trigger at `position` does, given what it would do without the event.
    pub(crate) fn trigger(&self, pulse: &Pulse, without: Trigger, position: f32) -> Trigger {
        if self.level == 0.0 {
            return without;
        }
        let share = |percent: u8| f32::from(percent) / 100.0;
        let resistance = without.force_at(position);
        let through_beat =
            (self.felt_for.as_secs_f64() * f64::from(pulse.frequency)).fract() as f32;
        let force = if through_beat < share(pulse.duty_cycle) {
            resistance + (share(pulse.force) - resistance).max(0.0) * self.level
        } else {
            resistance * (1.0 - share(pulse.depth) * self.level)
        };
        Trigger::Force((force * 255.0).round() as u8)
    }
}
