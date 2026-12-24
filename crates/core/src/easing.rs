use std::time::Duration;

use crate::frame::{Resistance, Trigger};

/// How long resistance takes to ease all the way in or off.
const EASE: Duration = Duration::from_millis(300);

/// Eases resistance in and off, so that the triggers never snap on or off.
#[derive(Debug, Default)]
pub(crate) struct Easing {
    /// How far in it is: `EASE` is full resistance.
    eased_in: Duration,
    /// Whether the last step's state had resistance.
    has_resistance: bool,
    last_step: Duration,
}

impl Easing {
    /// The time since the last step went by in the state it had then. So a change of state starts
    /// easing from where it had got to, however long the step took.
    pub(crate) fn update(&mut self, now: Duration, has_resistance: bool) {
        let elapsed = now.saturating_sub(self.last_step);
        self.eased_in = match self.has_resistance {
            true => (self.eased_in + elapsed).min(EASE),
            false => self.eased_in.saturating_sub(elapsed),
        };
        self.has_resistance = has_resistance;
        self.last_step = now;
    }

    /// A trigger with as much of its resistance as has eased in.
    pub(crate) fn trigger(&self, resistance: Resistance) -> Trigger {
        if self.eased_in.is_zero() {
            return Trigger::Off;
        }
        let share = self.eased_in.div_duration_f32(EASE);
        Trigger::Resistance(resistance.scaled(share))
    }
}
