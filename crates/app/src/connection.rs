use std::io;
use std::time::Duration;

use feedback_core::ControllerFrame;

/// How the app reaches the controller.
pub trait Connection {
    /// Takes the frame for the step at this time. It's called on every step, so what to do about a
    /// frame that's the same as the last one is up to the connection.
    fn send(&mut self, at: Duration, frame: ControllerFrame) -> io::Result<()>;
}
