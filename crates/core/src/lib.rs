//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod checks;
mod easing;
mod frame;
mod pages;
mod pulse;
mod state;
pub mod usb;

use std::time::Duration;

use checks::Checks;
use easing::Easing;
use pulse::PulsingEvent;
use state::StateTracker;

pub use checks::{Implausible, PageKind, Unrecognised};
pub use frame::{Colour, ControllerFrame, Resistance, Rumble, Trigger, TriggerPositions};
pub use pages::{Pages, Version};
pub use pulse::Pulse;
pub use state::State;

/// How far ACE's brake has to be pressed, from 0 to 1, for the car to count as braking.
const BRAKING: f32 = 0.02;

/// How the feedback feels. The default is the Balanced preset, which is the only one so far.
#[derive(Clone, Debug)]
pub struct Settings {
    pub brake_resistance: Resistance,
    pub throttle_resistance: Resistance,
    /// What the brake trigger does while ABS works.
    pub abs: Pulse,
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
            abs: Pulse {
                force: 80,
                depth: 80,
                frequency: 16,
                duty_cycle: 40,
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
#[derive(Debug, Default)]
pub struct Core {
    checks: Checks,
    state: StateTracker,
    easing: Easing,
    /// Whether ABS was working in the last physics frame that could be used.
    abs_works: bool,
    abs: PulsingEvent,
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
            self.abs_works =
                (pages.values()).is_some_and(|values| values.abs > 0.0 && values.brake > BRAKING);
        }
        let driving = status.state == State::Driving;
        self.abs
            .update(now, &settings.abs, driving && self.abs_works);
        let brake_resistance = self.easing.trigger(settings.brake_resistance);
        let frame = ControllerFrame {
            brake_trigger: (self.abs).trigger(&settings.abs, brake_resistance, positions.brake),
            throttle_trigger: self.easing.trigger(settings.throttle_resistance),
            ..ControllerFrame::default()
        };
        (status, frame)
    }
}
