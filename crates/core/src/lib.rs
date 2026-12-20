//! Turns ACE's raw telemetry pages into controller frames, as set out in ADR 0001.
//!
//! This crate does no I/O: it never reads the clock or touches a file or device. The caller passes
//! in the time and the latest pages, and gets back the status and one controller frame.

mod frame;
mod pages;

use std::time::Duration;

pub use frame::{Colour, ControllerFrame, Rumble, Trigger};
pub use pages::Pages;

/// What the player has chosen. There's nothing to choose yet.
#[derive(Clone, Debug, Default)]
pub struct Settings {}

/// Whether effects should run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Paused, in a menu, watching a replay, or ACE is closed.
    #[default]
    Idle,
    /// ACE is live. Until Resuming is added, that includes the moments just after a pause.
    Driving,
}

/// What the window shows about the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
}

/// The whole app between its telemetry source and its connection.
#[derive(Debug, Default)]
pub struct Core {}

impl Core {
    /// Works out what the controller should do at `now`, the time since the source started.
    ///
    /// Call it about every 4 ms with the latest pages. Nothing depends on `now` or `settings` yet.
    pub fn step(
        &mut self,
        _now: Duration,
        pages: &Pages,
        _settings: &Settings,
    ) -> (Status, ControllerFrame) {
        let state = if pages.ace_running && pages.status() == Some(pages::LIVE) {
            State::Driving
        } else {
            State::Idle
        };
        (Status { state }, ControllerFrame::default())
    }
}
