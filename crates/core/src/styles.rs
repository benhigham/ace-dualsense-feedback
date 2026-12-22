use std::time::Duration;

use crate::effect::{Doing, EffectNow, FeltEvent};

/// How ABS or TC can be felt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AidStyle {
    Pulse,
    Burst,
    /// The trigger goes loose.
    Vibration,
}

/// How a wheel losing grip can be felt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlipStyle {
    Pulse,
    Burst,
    /// The trigger goes loose.
    Vibration,
    /// The more the wheel slips, the more resistance goes.
    ResistanceDrop,
}

/// How the limiter can be felt. The engine cuts set the rhythm, so it has no frequency to vibrate
/// at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimiterStyle {
    Pulse,
    Burst,
}

/// What a trigger does while ABS or TC works. It keeps the settings of the styles that aren't
/// chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AidEffect {
    pub style: AidStyle,
    pub steady: Steady,
}

/// What a trigger does while a wheel locks or spins. It keeps the settings of the styles that aren't
/// chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlipEffect {
    pub style: SlipStyle,
    pub steady: Steady,
    /// How much of the resistance a resistance drop takes away in full, as a percentage.
    pub drop_depth: u8,
}

/// What a trigger does on the limiter. It keeps the settings of the style that isn't chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimiterEffect {
    pub style: LimiterStyle,
    pub fade: Fade,
    /// It pushes back while the engine cuts and lets go between cuts.
    pub pulse: Pulse,
    /// It vibrates while the engine cuts, for at least the burst's duration.
    pub burst: Burst,
}

/// The settings that events with their own frequency have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steady {
    pub fade: Fade,
    /// Beats a second, or the frequency of the vibration in Hz.
    pub frequency: u8,
    pub pulse: Pulse,
    /// How much of each beat a pulse spends pushing back, as a percentage.
    pub duty_cycle: u8,
    /// Each beat starts with one.
    pub burst: Burst,
    /// The amplitude of the vibration style, as a percentage.
    pub vibration_amplitude: u8,
}

/// How long an effect takes to come and go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fade {
    /// How long it takes to fade in.
    pub attack: Duration,
    /// How long it takes to fade out.
    pub release: Duration,
}

/// How a pulse feels, as percentages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    /// The force it pushes back with, unless the resistance is higher.
    pub force: u8,
    /// How much of the resistance goes when the trigger lets go.
    pub depth: u8,
}

/// A short vibration, with the trigger's resistance back as soon as it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burst {
    /// As a percentage.
    pub amplitude: u8,
    pub duration: Duration,
    /// In Hz.
    pub frequency: u8,
}

impl Burst {
    /// What ABS and TC play instead of a pulse without the force mode.
    pub(crate) const IN_EACH_BEAT: Self = Self {
        amplitude: 100,
        duration: Duration::from_millis(20),
        frequency: 60,
    };
    /// What the limiter plays instead of a pulse without the force mode.
    pub(crate) const ON_EACH_CUT: Self = Self {
        duration: Duration::from_millis(15),
        ..Self::IN_EACH_BEAT
    };

    fn doing(&self, bursting: bool) -> Doing {
        match bursting {
            true => Doing::Vibrating {
                amplitude: self.amplitude,
                frequency: self.frequency,
            },
            false => Doing::Nothing,
        }
    }
}

/// The amplitude that wheel lock and wheelspin vibrate with instead of a pulse without the force
/// mode.
pub(crate) const FALLBACK_VIBRATION: u8 = 90;

impl Pulse {
    fn doing(&self, pushing_back: bool) -> Doing {
        match pushing_back {
            true => Doing::PushingBack { force: self.force },
            false => Doing::LettingGo { depth: self.depth },
        }
    }
}

impl Steady {
    /// How long each beat lasts. Slower than once a second isn't possible.
    fn beat(&self) -> Duration {
        Duration::from_secs(1) / u32::from(self.frequency.max(1))
    }

    fn pulse(&self, event: &FeltEvent) -> Doing {
        let beat = self.beat();
        (self.pulse).doing(event.time_into_beat(beat) < beat * u32::from(self.duty_cycle) / 100)
    }

    fn burst(&self, event: &FeltEvent, burst: &Burst) -> Doing {
        burst.doing(event.time_into_beat(self.beat()) < burst.duration)
    }

    fn vibration(&self, amplitude: u8) -> Doing {
        Doing::Vibrating {
            amplitude,
            frequency: self.frequency,
        }
    }
}

impl AidEffect {
    pub(crate) fn now(&self, event: &FeltEvent, force_mode: bool) -> EffectNow {
        let steady = &self.steady;
        event.effect(match self.style {
            AidStyle::Pulse if force_mode => steady.pulse(event),
            AidStyle::Pulse => steady.burst(event, &Burst::IN_EACH_BEAT),
            AidStyle::Burst => steady.burst(event, &steady.burst),
            AidStyle::Vibration => steady.vibration(steady.vibration_amplitude),
        })
    }
}

impl SlipEffect {
    pub(crate) fn now(&self, event: &FeltEvent, force_mode: bool) -> EffectNow {
        let steady = &self.steady;
        let depth = self.drop_depth;
        event.effect(match self.style {
            SlipStyle::Pulse if force_mode => steady.pulse(event),
            SlipStyle::Pulse => steady.vibration(FALLBACK_VIBRATION),
            SlipStyle::Burst => steady.burst(event, &steady.burst),
            SlipStyle::Vibration => steady.vibration(steady.vibration_amplitude),
            // A finger that keeps still can't feel the held curve change, so it's the second choice.
            SlipStyle::ResistanceDrop if force_mode => Doing::LettingGo { depth },
            SlipStyle::ResistanceDrop => Doing::WeakeningCurve { depth },
        })
    }
}

impl LimiterEffect {
    /// `since_cut` is how long ago the last engine cut began, while it could be felt.
    pub(crate) fn now(
        &self,
        event: &FeltEvent,
        engine_cut: bool,
        since_cut: Duration,
        force_mode: bool,
    ) -> EffectNow {
        let burst = |burst: &Burst| burst.doing(engine_cut || since_cut < burst.duration);
        event.effect(match self.style {
            LimiterStyle::Pulse if force_mode => self.pulse.doing(engine_cut),
            LimiterStyle::Pulse => burst(&Burst::ON_EACH_CUT),
            LimiterStyle::Burst => burst(&self.burst),
        })
    }
}
