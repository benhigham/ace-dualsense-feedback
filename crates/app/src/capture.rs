use std::io;
use std::time::Duration;

use feedback_core::{ControllerFrame, TriggerPositions};

use crate::connection::Connection;

/// A connection with no controller. It keeps every frame, so tests and developers can check them.
#[derive(Debug, Default)]
pub struct Capture {
    pub frames: Vec<(Duration, ControllerFrame)>,
}

impl Connection for Capture {
    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>> {
        Ok(None)
    }

    fn send(&mut self, at: Duration, frame: ControllerFrame) -> io::Result<()> {
        self.frames.push((at, frame));
        Ok(())
    }
}
