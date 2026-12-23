use std::time::Duration;

use crate::effect::{EffectNow, FeltEvent};
use crate::events::Events;
use crate::styles::{Burst, LimiterEffect, LimiterStyle};

/// How long the limiter stays active after an engine cut. Near the redline without cuts, the
/// trigger would only lose resistance. On the limiter, 95% of the gaps between cuts are under
/// 100 ms, so this joins them up.
const ACTIVE_AFTER_CUT: Duration = Duration::from_millis(150);

/// Follows the limiter, whose rhythm is the engine's own cuts.
#[derive(Debug, Default)]
pub(crate) struct Limiter {
    event: FeltEvent,
    /// When it stops being active, unless the engine cuts again. `None` while it isn't active.
    active_until: Option<Duration>,
    engine_cut: bool,
    /// How long the last engine cut's burst has gone on for. It only counts while the limiter is
    /// strong enough to vibrate, so that fading in doesn't cut a burst short.
    burst_for: Duration,
    last_step: Duration,
}

impl Limiter {
    /// The gain is the player's one for trigger effects, as a share.
    pub(crate) fn update(
        &mut self,
        now: Duration,
        effect: &LimiterEffect,
        gain: f32,
        events: &Events,
    ) {
        if self.event.amplitude(burst_of(effect).amplitude, gain) > 0 {
            self.burst_for += now.saturating_sub(self.last_step);
        }
        self.last_step = now;
        if events.engine_cut && !self.engine_cut {
            self.burst_for = Duration::ZERO;
        }
        // It may have ended partway through a late step, so it starts to fade out from then.
        if let Some(ended) = self.active_until.take_if(|until| *until <= now) {
            self.event.update(ended, &effect.fade, 0.0);
        }
        self.engine_cut = events.engine_cut;
        if self.engine_cut {
            self.active_until = Some(now + ACTIVE_AFTER_CUT);
        }
        let strength = match self.active_until {
            Some(_) => events.near_redline,
            None => 0.0,
        };
        self.event.update(now, &effect.fade, strength);
    }

    /// The effect as it is now.
    pub(crate) fn effect(&self, effect: &LimiterEffect, force_mode: bool) -> EffectNow {
        let pulses = effect.style == LimiterStyle::Pulse && force_mode;
        self.event.effect(if pulses {
            effect.pulse.doing(self.engine_cut)
        } else {
            let burst = burst_of(effect);
            burst.doing(self.engine_cut || self.burst_for < burst.duration)
        })
    }
}

/// The burst it plays, if it doesn't pulse.
fn burst_of(effect: &LimiterEffect) -> &Burst {
    match effect.style {
        LimiterStyle::Pulse => &Burst::ON_EACH_CUT,
        LimiterStyle::Burst => &effect.burst,
    }
}
