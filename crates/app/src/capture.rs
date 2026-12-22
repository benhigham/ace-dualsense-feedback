use std::io;
use std::time::Duration;

use feedback_core::{Capabilities, ControllerFrame, TriggerPositions};

use crate::connection::Connection;

/// A connection with no controller. It keeps every frame, so tests and developers can check them.
#[derive(Debug)]
pub struct Capture {
    pub frames: Vec<(Duration, ControllerFrame)>,
    /// What it claims to be able to do, which is everything unless it's changed.
    pub capabilities: Capabilities,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            capabilities: Capabilities::ALL,
        }
    }
}

impl Connection for Capture {
    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>> {
        Ok(None)
    }

    fn send(&mut self, at: Duration, frame: ControllerFrame) -> io::Result<()> {
        self.frames.push((at, frame));
        Ok(())
    }
}
