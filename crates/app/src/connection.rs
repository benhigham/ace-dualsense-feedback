use std::io;
use std::time::Duration;

use feedback_core::{Capabilities, ControllerFrame, TriggerPositions};

/// How the app reaches the controller.
pub trait Connection {
    /// What it can do, so that the core never asks for anything else.
    fn capabilities(&self) -> Capabilities;

    /// Where the controller's triggers are now, or `None` if there's no controller to ask. It never
    /// waits for the controller.
    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>>;

    /// Takes the frame for the step at this time. It's called on every step, so what to do about a
    /// frame that's the same as the last one is up to the connection.
    fn send(&mut self, at: Duration, frame: ControllerFrame) -> io::Result<()>;
}
