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
    pub on: bool,
    pub style: AidStyle,
    pub steady: SteadySettings,
}

/// What a trigger does while a wheel locks or spins. It keeps the settings of the styles that aren't
/// chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlipEffect {
    pub on: bool,
    pub style: SlipStyle,
    pub steady: SteadySettings,
    /// How much of the resistance a resistance drop takes away in full, as a percentage.
    pub drop_depth: u8,
}

/// What a trigger does on the limiter. It keeps the settings of the style that isn't chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimiterEffect {
    pub on: bool,
    pub style: LimiterStyle,
    pub fade: Fade,
    /// It pushes back while the engine cuts and lets go between cuts.
    pub pulse: Pulse,
    /// It vibrates while the engine cuts, for at least the burst's duration each time.
    pub burst: Burst,
}

/// The settings that events with their own frequency have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteadySettings {
    pub fade: Fade,
    /// Beats a second, or the frequency of the vibration in Hz.
    pub frequency: u8,
    pub pulse: Pulse,
    /// How much of each beat a pulse spends pushing back, as a percentage.
    pub duty_cycle: u8,
    /// It vibrates at the start of each beat.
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
    /// How much of the way from the resistance up to that force it really pushes. Less is softer.
    pub push: u8,
    /// How much of the resistance goes when the trigger lets go.
    pub depth: u8,
    /// What the depth changes to between the wall and full press. Near full press the resistance can
    /// be higher than the force, so letting go is all that's left to feel.
    pub depth_at_full_press: u8,
}

/// How a burst feels: short vibrations, with the trigger's resistance back between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burst {
    /// As a percentage.
    pub amplitude: u8,
    /// How long each vibration lasts.
    pub duration: Duration,
    /// In Hz.
    pub frequency: u8,
}

impl Burst {
    /// Balanced's burst for events with their own frequency. It's also what ABS and TC play instead
    /// of a pulse without the force mode, whatever the settings are.
    pub(crate) const IN_EACH_BEAT: Self = Self {
        amplitude: 100,
        duration: Duration::from_millis(20),
        frequency: 60,
    };
    /// The same for the limiter.
    pub(crate) const ON_EACH_CUT: Self = Self {
        duration: Duration::from_millis(15),
        ..Self::IN_EACH_BEAT
    };

    pub(crate) fn doing(&self, vibrating: bool) -> Doing {
        match vibrating {
            true => Doing::Vibrating {
                amplitude: self.amplitude,
                frequency: self.frequency,
            },
            false => Doing::Nothing,
        }
    }
}

/// Balanced's amplitude for the vibration style. It's also what wheel lock and wheelspin vibrate
/// with instead of a pulse without the force mode, whatever the settings are.
pub(crate) const VIBRATION_AMPLITUDE: u8 = 90;

impl Pulse {
    pub(crate) fn doing(&self, pushing_back: bool) -> Doing {
        match pushing_back {
            true => Doing::PushingBack {
                force: self.force,
                push: self.push,
            },
            false => Doing::LettingGo {
                depth: self.depth,
                at_full_press: self.depth_at_full_press,
            },
        }
    }
}

impl SteadySettings {
    /// How long each beat lasts. Slower than once a second isn't possible.
    fn beat(&self) -> Duration {
        Duration::from_secs(1) / u32::from(self.frequency.max(1))
    }

    /// Follows an event from one step to the next.
    pub(crate) fn update(&self, event: &mut FeltEvent, now: Duration, strength: f32) {
        event.set_beat(self.beat());
        event.update(now, &self.fade, strength);
    }

    fn pulse(&self, event: &FeltEvent) -> Doing {
        let pushing_back = self.beat() * u32::from(self.duty_cycle) / 100;
        self.pulse.doing(event.time_into_beat() < pushing_back)
    }

    fn burst(&self, event: &FeltEvent, burst: &Burst) -> Doing {
        burst.doing(event.time_into_beat() < burst.duration)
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
        let doing = match self.style {
            AidStyle::Pulse if force_mode => steady.pulse(event),
            AidStyle::Pulse => steady.burst(event, &Burst::IN_EACH_BEAT),
            AidStyle::Burst => steady.burst(event, &steady.burst),
            AidStyle::Vibration => steady.vibration(steady.vibration_amplitude),
        };
        event.effect(self.on, doing)
    }
}

impl SlipEffect {
    pub(crate) fn now(&self, event: &FeltEvent, force_mode: bool) -> EffectNow {
        let steady = &self.steady;
        let depth = self.drop_depth;
        let doing = match self.style {
            SlipStyle::Pulse if force_mode => steady.pulse(event),
            SlipStyle::Pulse => steady.vibration(VIBRATION_AMPLITUDE),
            SlipStyle::Burst => steady.burst(event, &steady.burst),
            SlipStyle::Vibration => steady.vibration(steady.vibration_amplitude),
            // A finger that keeps still can't feel the held curve change, so it's the second choice.
            SlipStyle::ResistanceDrop if force_mode => Doing::LettingGo {
                depth,
                at_full_press: depth,
            },
            SlipStyle::ResistanceDrop => Doing::WeakeningCurve { depth },
        };
        event.effect(self.on, doing)
    }
}
