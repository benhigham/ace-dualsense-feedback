//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod checks;
mod frame;
mod pages;
mod state;
pub mod usb;

use std::time::Duration;

use checks::Checks;
use state::StateTracker;

pub use checks::{Implausible, PageKind, Unrecognised};
pub use frame::{Colour, ControllerFrame, Resistance, Rumble, Trigger};
pub use pages::{Pages, Version};
pub use state::State;

/// The brake trigger's resistance in the Balanced preset, which is the only one so far.
const BALANCED_BRAKE: Resistance = Resistance {
    initial: 35,
    at_wall: 75,
    end: 100,
    wall: 85,
};

/// What the player has chosen. There's nothing to choose yet.
#[derive(Clone, Debug, Default)]
pub struct Settings {}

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
}

impl Core {
    /// Works out what the controller should do at `now`, the time since the source started.
    ///
    /// Call it about every 4 ms with the latest pages. Nothing depends on `settings` yet.
    pub fn step(
        &mut self,
        now: Duration,
        pages: &Pages,
        _settings: &Settings,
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
        let frame = ControllerFrame {
            brake_trigger: match status.state {
                State::Driving | State::Resuming => Trigger::Resistance(BALANCED_BRAKE),
                State::Idle => Trigger::Off,
            },
            ..ControllerFrame::default()
        };
        (status, frame)
    }
}
