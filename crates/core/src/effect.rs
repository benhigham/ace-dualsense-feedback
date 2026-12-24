use std::time::Duration;

use crate::frame::Trigger;
use crate::styles::Fade;

/// Follows one event on one trigger from step to step, fading its effect in and out.
#[derive(Debug, Default)]
pub(crate) struct FeltEvent {
    /// How far the effect has faded in, from 0 to 1.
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
    /// that's too short for the effect to fade out.
    felt_for: Duration,
    /// How long each beat lasts, if it has its own frequency.
    beat: Option<Duration>,
    last_step: Duration,
}

impl FeltEvent {
    /// An event that ACE may report with gaps of up to `hold`, which aren't felt.
    pub(crate) fn with_hold(hold: Duration) -> Self {
        Self {
            hold,
            ..Self::default()
        }
    }

    /// Takes how strongly the event is happening now, from 0 to 1. As with resistance easing in, the
    /// time since the last step went by as things were then.
    pub(crate) fn update(&mut self, now: Duration, fade: &Fade, strength: f32) {
        let elapsed = now.saturating_sub(self.last_step);
        let held = if self.happening {
            self.hold_left = self.hold;
            elapsed
        } else {
            let held = elapsed.min(self.hold_left);
            self.hold_left -= held;
            held
        };
        self.fade(fade, self.strength, held);
        self.fade(fade, 0.0, elapsed - held);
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
    fn fade(&mut self, fade: &Fade, target: f32, time: Duration) {
        self.level = if self.level < target {
            (self.level + time.div_duration_f32(fade.attack)).min(target)
        } else {
            (self.level - time.div_duration_f32(fade.release)).max(target)
        };
    }

    /// Sets how long each beat lasts. If that changes, the current beat carries on from as far
    /// through as it was.
    pub(crate) fn set_beat(&mut self, beat: Duration) {
        if let Some(last) = self.beat.replace(beat)
            && last != beat
        {
            let through = self.time_into(last).div_duration_f64(last);
            self.felt_for = beat.mul_f64(through);
        }
    }

    /// The amplitude, from 0 to 8, of a vibration that has this one at full strength, as a
    /// percentage. At 0, the event is too weak to be felt. The gain is a share.
    pub(crate) fn amplitude(&self, full: u8, gain: f32) -> u8 {
        amplitude_at(self.level, full, gain)
    }

    /// How far it is into its current beat. The first one starts when it's first felt.
    pub(crate) fn time_into_beat(&self) -> Duration {
        self.beat
            .map_or(Duration::ZERO, |beat| self.time_into(beat))
    }

    fn time_into(&self, beat: Duration) -> Duration {
        // Whole nanoseconds, because rounding could move a beat to the next step.
        Duration::from_nanos((self.felt_for.as_nanos() % beat.as_nanos()) as u64)
    }

    /// The event's effect, given what it does at full strength.
    pub(crate) fn effect(&self, doing: Doing) -> EffectNow {
        EffectNow {
            level: self.level,
            doing,
        }
    }
}

/// What an effect does to a trigger at full strength. The amounts are percentages.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Doing {
    /// Leaves the trigger with its held curve, as between bursts.
    Nothing,
    /// Pushes back with a force, unless the resistance is higher. It takes the force mode.
    PushingBack { force: u8 },
    /// Takes away a share of the resistance. It takes the force mode.
    LettingGo { depth: u8 },
    /// Takes away a share of the resistance by changing the held curve.
    WeakeningCurve { depth: u8 },
    Vibrating {
        amplitude: u8,
        /// In Hz.
        frequency: u8,
    },
}

/// What one event's effect is doing at this step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EffectNow {
    /// How far it has faded in, from 0 to 1.
    level: f32,
    doing: Doing,
}

impl EffectNow {
    /// What a trigger at `position` does with whichever of its effects is felt the most, given what
    /// it would do without any. In a tie the last one wins, so put the one that matters most last.
    /// The gain is a share, and scales what the effect does but not what the trigger does without
    /// it.
    pub(crate) fn strongest(
        effects: &[Self],
        gain: f32,
        without: Trigger,
        position: f32,
    ) -> Trigger {
        (effects.iter())
            .max_by(|a, b| a.level.total_cmp(&b.level))
            .map_or(without, |effect| effect.trigger(gain, without, position))
    }

    /// What a trigger at `position` does, given what it would do without the event.
    fn trigger(&self, gain: f32, without: Trigger, position: f32) -> Trigger {
        if self.level == 0.0 || gain == 0.0 {
            return without;
        }
        let resistance = without.force_at(position);
        let force = |force: f32| Trigger::Force((force * 255.0).round() as u8);
        // The share of the resistance that's left when up to `depth` of it goes.
        let left_without = |depth| 1.0 - scaled(depth, gain) * self.level;
        match self.doing {
            Doing::Nothing => without,
            Doing::PushingBack { force: full } => {
                // A gain below 100% brings the force down towards the resistance, not towards 0,
                // which would soon be below it. Then the trigger would only let go.
                let above = (scaled(full, gain.max(1.0)) - resistance).max(0.0) * gain.min(1.0);
                force(resistance + above * self.level)
            }
            Doing::LettingGo { depth } => force(resistance * left_without(depth)),
            Doing::WeakeningCurve { depth } => match without {
                Trigger::Resistance(curve) => {
                    Trigger::Resistance(curve.capped().scaled(left_without(depth)))
                }
                other => other,
            },
            Doing::Vibrating {
                amplitude,
                frequency,
            } => match amplitude_at(self.level, amplitude, gain) {
                // It would make the trigger go loose without being felt.
                0 => without,
                amplitude => Trigger::Vibration {
                    amplitude,
                    frequency,
                },
            },
        }
    }
}

/// The nearest amplitude that the controller has, from 0 to 8.
fn amplitude_at(level: f32, full: u8, gain: f32) -> u8 {
    (scaled(full, gain) * level * 8.0).round() as u8
}

/// A percentage with a gain, as a share of the most there is.
fn scaled(percent: u8, gain: f32) -> f32 {
    (share(percent) * gain).min(1.0)
}

pub(crate) fn share(percent: u8) -> f32 {
    f32::from(percent) / 100.0
}
