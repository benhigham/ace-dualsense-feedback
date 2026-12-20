//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod frame;
mod pages;
mod state;

use std::time::Duration;

use state::StateTracker;

pub use frame::{Colour, ControllerFrame, Rumble, Trigger};
pub use pages::Pages;
pub use state::State;

/// What the player has chosen. There's nothing to choose yet.
#[derive(Clone, Debug, Default)]
pub struct Settings {}

/// What the window shows about the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
}

/// The whole app between its telemetry source and its connection.
#[derive(Debug, Default)]
pub struct Core {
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
        let state = self.state.update(now, pages);
        (Status { state }, ControllerFrame::default())
    }
}
