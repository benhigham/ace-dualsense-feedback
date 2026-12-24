//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod checks;
mod easing;
mod effect;
mod events;
mod frame;
mod limiter;
mod pages;
mod state;
mod styles;
pub mod usb;

use std::time::Duration;

use checks::Checks;
use easing::Easing;
use effect::{EffectNow, FeltEvent, share};
use events::Events;
use limiter::Limiter;
use state::StateTracker;
use styles::VIBRATION_AMPLITUDE;

pub use checks::{Implausible, PageKind, Unrecognised};
pub use frame::{Colour, ControllerFrame, Resistance, Rumble, Trigger, TriggerPositions};
pub use pages::{Pages, Version};
pub use state::State;
pub use styles::{
    AidEffect, AidStyle, Burst, Fade, LimiterEffect, LimiterStyle, Pulse, SlipEffect, SlipStyle,
    SteadySettings,
};

/// How long TC is still felt for after ACE's `tc` goes off, because it flickers.
const TC_HOLD: Duration = Duration::from_millis(100);

/// Everything the player can change that the core needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub preset: Preset,
    pub gains: Gains,
    /// Whether the player lets the app use the force mode. Without it, pulses stay chosen, but
    /// something else plays instead, and a resistance drop changes the held curve.
    pub force_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preset: Preset::default(),
            gains: Gains::default(),
            force_mode: true,
        }
    }
}

/// The player's own levels, as percentages, which stay the same whichever preset is in use. The
/// default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gains {
    /// Scales the brake trigger's held curve, but not the forces of its effects.
    pub brake_resistance: u8,
    /// The same for the throttle trigger.
    pub throttle_resistance: u8,
    /// Scales the force, depth or amplitude of every effect on a trigger. Below 100%, a pulse's
    /// force comes down towards the resistance.
    pub trigger_effects: u8,
}

impl Gains {
    /// The highest that a gain can go.
    pub const MAX: u8 = 150;
}

impl Default for Gains {
    fn default() -> Self {
        Self {
            brake_resistance: 100,
            throttle_resistance: 100,
            trigger_effects: 100,
        }
    }
}

/// How the feedback feels on every output. The default is Balanced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub brake_resistance: Resistance,
    pub throttle_resistance: Resistance,
    /// What the brake trigger does while ABS works.
    pub abs: AidEffect,
    /// What the brake trigger does while a wheel is locked, or nearly.
    pub wheel_lock: SlipEffect,
    /// What the throttle trigger does while TC works.
    pub tc: AidEffect,
    /// What the throttle trigger does while a wheel spins.
    pub wheelspin: SlipEffect,
    /// What the throttle trigger does on the limiter.
    pub limiter: LimiterEffect,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            brake_resistance: Resistance {
                initial: 35,
                at_wall: 75,
                end: 100,
                wall: 85,
            },
            throttle_resistance: Resistance {
                initial: 20,
                at_wall: 45,
                end: 60,
                wall: 90,
            },
            abs: AidEffect {
                style: AidStyle::Pulse,
                steady: SteadySettings {
                    fade: Fade {
                        attack: Duration::from_millis(30),
                        release: Duration::from_millis(100),
                    },
                    frequency: 16,
                    pulse: Pulse {
                        force: 80,
                        depth: 80,
                    },
                    duty_cycle: 40,
                    burst: Burst::IN_EACH_BEAT,
                    vibration_amplitude: VIBRATION_AMPLITUDE,
                },
            },
            wheel_lock: SlipEffect {
                style: SlipStyle::Pulse,
                steady: SteadySettings {
                    fade: Fade {
                        attack: Duration::from_millis(50),
                        release: Duration::from_millis(135),
                    },
                    frequency: 8,
                    pulse: Pulse {
                        force: 80,
                        depth: 85,
                    },
                    duty_cycle: 40,
                    burst: Burst::IN_EACH_BEAT,
                    vibration_amplitude: VIBRATION_AMPLITUDE,
                },
                drop_depth: 100,
            },
            tc: AidEffect {
                style: AidStyle::Pulse,
                steady: SteadySettings {
                    fade: Fade {
                        attack: Duration::from_millis(10),
                        release: Duration::from_millis(60),
                    },
                    frequency: 25,
                    pulse: Pulse {
                        force: 55,
                        depth: 60,
                    },
                    duty_cycle: 50,
                    burst: Burst::IN_EACH_BEAT,
                    vibration_amplitude: VIBRATION_AMPLITUDE,
                },
            },
            wheelspin: SlipEffect {
                style: SlipStyle::Pulse,
                steady: SteadySettings {
                    fade: Fade {
                        attack: Duration::from_millis(18),
                        release: Duration::from_millis(100),
                    },
                    frequency: 20,
                    pulse: Pulse {
                        force: 60,
                        depth: 70,
                    },
                    duty_cycle: 40,
                    burst: Burst::IN_EACH_BEAT,
                    vibration_amplitude: VIBRATION_AMPLITUDE,
                },
                drop_depth: 100,
            },
            limiter: LimiterEffect {
                style: LimiterStyle::Pulse,
                fade: Fade {
                    attack: Duration::from_millis(30),
                    release: Duration::from_millis(100),
                },
                pulse: Pulse {
                    force: 78,
                    depth: 80,
                },
                burst: Burst::ON_EACH_CUT,
            },
        }
    }
}

/// What a connection can do. The core plays something else in place of what it can't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Whether it can send `Trigger::Force`.
    pub force_mode: bool,
}

impl Capabilities {
    pub const ALL: Self = Self { force_mode: true };
}

/// What the window shows about the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// Whether ACE's process is running. The state is Idle without it, and often with it.
    pub ace_running: bool,
    /// Why ACE's telemetry wasn't recognised, if it wasn't. The state is then Idle until ACE's
    /// process restarts.
    pub unrecognised: Option<Unrecognised>,
    /// Whether the telemetry's layout is known to be the one the app expects, because this version
    /// of ACE has been tested or its values have made sense while live. It stays so until ACE's
    /// process ends. Without this, nothing may be wrong, but the checks haven't had a chance yet.
    pub layout_checked: bool,
    /// ACE's version, if the app hasn't been tested with it. Everything still runs.
    pub untested_version: Option<Version>,
}

/// The whole app between its telemetry source and its connection.
#[derive(Debug)]
pub struct Core {
    checks: Checks,
    state: StateTracker,
    easing: Easing,
    /// What was happening in the last physics frame that could be used.
    events: Events,
    abs: FeltEvent,
    wheel_lock: FeltEvent,
    tc: FeltEvent,
    wheelspin: FeltEvent,
    limiter: Limiter,
}

impl Default for Core {
    fn default() -> Self {
        Self {
            checks: Checks::default(),
            state: StateTracker::default(),
            easing: Easing::default(),
            events: Events::default(),
            abs: FeltEvent::default(),
            wheel_lock: FeltEvent::default(),
            tc: FeltEvent::with_hold(TC_HOLD),
            wheelspin: FeltEvent::default(),
            limiter: Limiter::default(),
        }
    }
}

impl Core {
    /// Says that a controller has just been connected, so its triggers are loose. Resistance eases
    /// in from nothing at the next step, even mid-drive.
    pub fn controller_connected(&mut self) {
        self.easing = Easing::default();
    }

    /// Works out what the controller should do at `now`, the time since the source started.
    ///
    /// Call it about every 4 ms with the latest pages and trigger positions. The frame only has a
    /// `Trigger::Force` if both the capabilities and the settings allow the force mode.
    pub fn step(
        &mut self,
        now: Duration,
        pages: &Pages,
        positions: TriggerPositions,
        capabilities: Capabilities,
        settings: &Settings,
    ) -> (Status, ControllerFrame) {
        let verdict = self.checks.check(now, pages);
        let state = self.state.update(now, pages, verdict.frame_is_plausible);
        let status = Status {
            state: match verdict.unrecognised {
                Some(_) => State::Idle,
                None => state,
            },
            ace_running: pages.ace_running,
            unrecognised: verdict.unrecognised,
            layout_checked: verdict.layout_checked,
            untested_version: verdict.untested_version,
        };
        self.easing.update(now, status.state != State::Idle);
        if verdict.frame_is_plausible {
            self.events =
                (pages.values()).map_or_else(Events::default, |values| Events::of(&values));
        }
        let events = match status.state {
            State::Driving => self.events,
            State::Idle | State::Resuming => Events::default(),
        };
        let preset = &settings.preset;
        let gains = &settings.gains;
        let effects_gain = share(gains.trigger_effects);
        (preset.abs.steady).update(&mut self.abs, now, events.abs);
        (preset.wheel_lock.steady).update(&mut self.wheel_lock, now, events.wheel_lock);
        (preset.tc.steady).update(&mut self.tc, now, events.tc);
        (preset.wheelspin.steady).update(&mut self.wheelspin, now, events.wheelspin);
        (self.limiter).update(now, &preset.limiter, effects_gain, &events);
        let force_mode = capabilities.force_mode && settings.force_mode;
        let held = |resistance, gain| self.easing.trigger(resistance, share(gain));
        let frame = ControllerFrame {
            brake_trigger: EffectNow::strongest(
                &[
                    preset.abs.now(&self.abs, force_mode),
                    preset.wheel_lock.now(&self.wheel_lock, force_mode),
                ],
                effects_gain,
                held(preset.brake_resistance, gains.brake_resistance),
                positions.brake,
            ),
            throttle_trigger: EffectNow::strongest(
                &[
                    preset.tc.now(&self.tc, force_mode),
                    preset.wheelspin.now(&self.wheelspin, force_mode),
                    self.limiter.effect(&preset.limiter, force_mode),
                ],
                effects_gain,
                held(preset.throttle_resistance, gains.throttle_resistance),
                positions.throttle,
            ),
            ..ControllerFrame::default()
        };
        (status, frame)
    }
}
