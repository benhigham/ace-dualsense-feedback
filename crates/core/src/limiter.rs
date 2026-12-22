use std::time::Duration;

use crate::events::Events;
use crate::pulse::{Pulse, PulseNow, PulsingEvent};

/// How long the limiter stays active after an engine cut. Near the redline without cuts, the
/// trigger would only lose resistance. On the limiter, 95% of the gaps between cuts are under
/// 100 ms, so this joins them up.
const ACTIVE_AFTER_CUT: Duration = Duration::from_millis(150);

/// Follows the limiter, whose pulse pushes back while the engine cuts and lets go between cuts.
#[derive(Debug, Default)]
pub(crate) struct Limiter {
    event: PulsingEvent,
    /// When it stops being active, unless the engine cuts again. `None` while it isn't active.
    active_until: Option<Duration>,
    engine_cut: bool,
}

impl Limiter {
    pub(crate) fn update(&mut self, now: Duration, pulse: &Pulse, events: &Events) {
        // It may have ended partway through a late step, so it starts to fade out from then.
        if let Some(ended) = self.active_until.take_if(|until| *until <= now) {
            self.event.update(ended, pulse, 0.0);
        }
        self.engine_cut = events.engine_cut;
        if self.engine_cut {
            self.active_until = Some(now + ACTIVE_AFTER_CUT);
        }
        let strength = match self.active_until {
            Some(_) => events.near_redline,
            None => 0.0,
        };
        self.event.update(now, pulse, strength);
    }

    /// The pulse as it is now.
    pub(crate) fn pulse(&self, pulse: &Pulse) -> PulseNow {
        self.event.pushing_back_if(self.engine_cut, pulse)
    }
}
