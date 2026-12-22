//! The direct USB connection. Only the device itself is Windows-only.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use feedback_core::ControllerFrame;
use feedback_core::usb::{self, RELEASE, Report};

use crate::connection::Connection;

/// What takes the reports: a DualSense, or a fake one in the tests.
pub trait Device {
    /// Writes a report, padded with zeros to the length the device asks for.
    fn write(&mut self, report: &Report) -> io::Result<()>;
}

/// Drives a DualSense over USB. Clones share the controller, so that any thread can release it.
pub struct Usb<D>(Arc<Mutex<Shared<D>>>);

struct Shared<D> {
    device: D,
    last_sent: Option<Report>,
    /// Whether it has been asked to release the controller, even if that failed.
    releasing: bool,
}

impl<D> Clone for Usb<D> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<D: Device> Usb<D> {
    pub fn new(device: D) -> Self {
        Self(Arc::new(Mutex::new(Shared {
            device,
            last_sent: None,
            releasing: false,
        })))
    }

    /// Lets go of the controller for good: this is the last report it gets, whatever is sent
    /// afterwards. The controller would otherwise keep its resistance after the app has gone. If it
    /// fails, it can be called again.
    pub fn release(&self) -> io::Result<()> {
        self.with(|shared| {
            if shared.last_sent == Some(RELEASE) {
                return Ok(());
            }
            shared.releasing = true;
            shared.device.write(&RELEASE)?;
            shared.last_sent = Some(RELEASE);
            Ok(())
        })
    }

    /// A panic on another thread mustn't stop the controller from being released.
    fn with<T>(&self, act: impl FnOnce(&mut Shared<D>) -> T) -> T {
        act(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl<D: Device> Connection for Usb<D> {
    /// The controller holds what it was last told, so a report is only written when it changes.
    fn send(&mut self, _at: Duration, frame: ControllerFrame) -> io::Result<()> {
        let report = usb::report(&frame);
        self.with(|shared| {
            if shared.releasing || shared.last_sent == Some(report) {
                return Ok(());
            }
            shared.device.write(&report)?;
            shared.last_sent = Some(report);
            Ok(())
        })
    }
}
