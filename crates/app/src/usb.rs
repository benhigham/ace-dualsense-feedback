//! The direct USB connection. Only the device itself is Windows-only.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use feedback_core::usb::{self, InputReport, RELEASE, Report};
use feedback_core::{Capabilities, ControllerFrame, TriggerPositions};

use crate::connection::Connection;

/// What the reports go to and come from: a DualSense, or a fake one in the tests.
pub trait Device {
    /// Writes a report, padded with zeros to the length the device asks for.
    fn write(&mut self, report: &Report) -> io::Result<()>;

    /// The oldest input report that hasn't been read yet, if there is one. It never waits.
    fn read(&mut self) -> io::Result<Option<InputReport>>;
}

/// Drives a DualSense over USB. Clones share the controller, so that any thread can release it.
pub struct Usb<D>(Arc<Mutex<Shared<D>>>);

struct Shared<D> {
    device: D,
    /// The last report in full, even if only its changes were written.
    last_sent: Option<Report>,
    /// From the last input report. Until the first one arrives, neither trigger is pressed.
    positions: TriggerPositions,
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
            positions: TriggerPositions::default(),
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
    /// The controller can't say whether it has the force mode, so the player's setting has to.
    fn capabilities(&self) -> Capabilities {
        Capabilities::ALL
    }

    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>> {
        self.with(|shared| {
            // Once it's released, unplugging it isn't a problem any more.
            if !shared.releasing {
                // Several can be waiting if the last step was late, and only the latest counts.
                while let Some(input) = shared.device.read()? {
                    shared.positions = usb::trigger_positions(&input).unwrap_or(shared.positions);
                }
            }
            Ok(Some(shared.positions))
        })
    }

    /// The controller holds what it was last told, so only changes are written, except that a force
    /// is written every time.
    fn send(&mut self, _at: Duration, frame: ControllerFrame) -> io::Result<()> {
        let report = usb::report(&frame);
        self.with(|shared| {
            if shared.releasing {
                return Ok(());
            }
            let changes = match &shared.last_sent {
                Some(last) => usb::changes(&report, last),
                None => Some(report),
            };
            let Some(changes) = changes else {
                return Ok(());
            };
            shared.device.write(&changes)?;
            shared.last_sent = Some(report);
            Ok(())
        })
    }
}
