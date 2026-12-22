//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod checks;
mod easing;
mod events;
mod frame;
mod limiter;
mod pages;
mod pulse;
mod state;
pub mod usb;

use std::time::Duration;

use checks::Checks;
use easing::Easing;
use events::Events;
use limiter::Limiter;
use pulse::{PulseNow, PulsingEvent};
use state::StateTracker;

pub use checks::{Implausible, PageKind, Unrecognised};
pub use frame::{Colour, ControllerFrame, Resistance, Rumble, Trigger, TriggerPositions};
pub use pages::{Pages, Version};
pub use pulse::{Pulse, SteadyPulse};
pub use state::State;

/// How long TC is still felt for after ACE's `tc` goes off, because it flickers.
const TC_HOLD: Duration = Duration::from_millis(100);

/// How the feedback feels. The default is the Balanced preset, which is the only one so far.
#[derive(Clone, Debug)]
pub struct Settings {
    pub brake_resistance: Resistance,
    pub throttle_resistance: Resistance,
    /// What the brake trigger does while ABS works.
    pub abs: SteadyPulse,
    /// What the brake trigger does while a wheel is locked, or nearly.
    pub wheel_lock: SteadyPulse,
    /// What the throttle trigger does while TC works.
    pub tc: SteadyPulse,
    /// What the throttle trigger does while a wheel spins.
    pub wheelspin: SteadyPulse,
    /// What the throttle trigger does on the limiter. It pushes back each time the engine cuts, so
    /// the rhythm is the car's own.
    pub limiter: Pulse,
}

impl Default for Settings {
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
            abs: SteadyPulse {
                pulse: Pulse {
                    force: 80,
                    depth: 80,
                    attack: Duration::from_millis(30),
                    release: Duration::from_millis(100),
                },
                frequency: 16,
                duty_cycle: 40,
            },
            wheel_lock: SteadyPulse {
                pulse: Pulse {
                    force: 80,
                    depth: 85,
                    attack: Duration::from_millis(50),
                    release: Duration::from_millis(135),
                },
                frequency: 8,
                duty_cycle: 40,
            },
            tc: SteadyPulse {
                pulse: Pulse {
                    force: 55,
                    depth: 60,
                    attack: Duration::from_millis(10),
                    release: Duration::from_millis(60),
                },
                frequency: 25,
                duty_cycle: 50,
            },
            wheelspin: SteadyPulse {
                pulse: Pulse {
                    force: 60,
                    depth: 70,
                    attack: Duration::from_millis(18),
                    release: Duration::from_millis(100),
                },
                frequency: 20,
                duty_cycle: 40,
            },
            limiter: Pulse {
                force: 78,
                depth: 80,
                attack: Duration::from_millis(30),
                release: Duration::from_millis(100),
            },
        }
    }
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
    abs: PulsingEvent,
    wheel_lock: PulsingEvent,
    tc: PulsingEvent,
    wheelspin: PulsingEvent,
    limiter: Limiter,
}

impl Default for Core {
    fn default() -> Self {
        Self {
            checks: Checks::default(),
            state: StateTracker::default(),
            easing: Easing::default(),
            events: Events::default(),
            abs: PulsingEvent::default(),
            wheel_lock: PulsingEvent::default(),
            tc: PulsingEvent::with_hold(TC_HOLD),
            wheelspin: PulsingEvent::default(),
            limiter: Limiter::default(),
        }
    }
}

impl Core {
    /// Works out what the controller should do at `now`, the time since the source started.
    ///
    /// Call it about every 4 ms with the latest pages and trigger positions.
    pub fn step(
        &mut self,
        now: Duration,
        pages: &Pages,
        positions: TriggerPositions,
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
        self.abs.update(now, &settings.abs.pulse, events.abs);
        self.wheel_lock
            .update(now, &settings.wheel_lock.pulse, events.wheel_lock);
        self.tc.update(now, &settings.tc.pulse, events.tc);
        self.wheelspin
            .update(now, &settings.wheelspin.pulse, events.wheelspin);
        self.limiter.update(now, &settings.limiter, &events);
        let brake_resistance = self.easing.trigger(settings.brake_resistance);
        let frame = ControllerFrame {
            brake_trigger: PulseNow::strongest(
                &[
                    self.abs.beating(&settings.abs),
                    self.wheel_lock.beating(&settings.wheel_lock),
                ],
                brake_resistance,
                positions.brake,
            ),
            throttle_trigger: PulseNow::strongest(
                &[
                    self.tc.beating(&settings.tc),
                    self.wheelspin.beating(&settings.wheelspin),
                    self.limiter.pulse(&settings.limiter),
                ],
                self.easing.trigger(settings.throttle_resistance),
                positions.throttle,
            ),
            ..ControllerFrame::default()
        };
        (status, frame)
    }
}
