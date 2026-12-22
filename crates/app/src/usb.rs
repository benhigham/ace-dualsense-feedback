//! The direct USB connection. Only the device itself is Windows-only.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use feedback_core::usb::{self, InputReport, RELEASE, Report};
use feedback_core::{Capabilities, ControllerFrame, TriggerPositions};

use crate::connection::Connection;

/// How many input reports can go by before one of them has to say that the app's last full report
/// arrived. It takes up to about 16 ms, and they're 4 ms apart, so this is twice that.
const ECHO_WITHIN: u32 = 8;

/// What the reports go to and come from: a DualSense, or a fake one in the tests.
pub trait Device {
    /// Writes a report, padded with zeros to the length the device asks for.
    fn write(&mut self, report: &Report) -> io::Result<()>;

    /// The oldest input report that hasn't been read yet. If there isn't one, it waits up to this
    /// long for the next.
    fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>>;
}

impl<D: Device + ?Sized> Device for Box<D> {
    fn write(&mut self, report: &Report) -> io::Result<()> {
        (**self).write(report)
    }

    fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>> {
        (**self).read(wait)
    }
}

/// Turns the triggers off. The controller would otherwise keep its resistance after the app has
/// gone. It needs nothing but the device, so a program that isn't driving it can call this too.
pub fn release(device: &mut impl Device) -> io::Result<()> {
    device.write(&RELEASE)
}

/// Drives a DualSense over USB. Clones share the controller, so that any thread can release it.
pub struct Usb<D>(Arc<Shared<D>>);

struct Shared<D> {
    /// Whether it has been asked to release the controller, even if that failed.
    releasing: AtomicBool,
    driven: Mutex<Driven<D>>,
}

struct Driven<D> {
    device: D,
    /// The last report in full, even if only its changes were written. It's `None` if the controller
    /// may be doing something else, because nothing has been written yet or another program has
    /// written since.
    last_sent: Option<Report>,
    /// How many more input reports can come from before the last full report arrived. Until then,
    /// they can still show another program's write that it has already replaced.
    echo_within: u32,
    /// From the last input report. Until the first one arrives, neither trigger is pressed.
    positions: TriggerPositions,
}

impl<D> Clone for Usb<D> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<D: Device> Usb<D> {
    pub fn new(device: D) -> Self {
        Self(Arc::new(Shared {
            releasing: AtomicBool::new(false),
            driven: Mutex::new(Driven {
                device,
                last_sent: None,
                echo_within: 0,
                positions: TriggerPositions::default(),
            }),
        }))
    }

    /// Lets go of the controller for good: this is the last report it gets, whatever is sent
    /// afterwards. If it fails, it can be called again.
    pub fn release(&self) -> io::Result<()> {
        // First, so that a thread that keeps using the controller makes way.
        self.0.releasing.store(true, SeqCst);
        let mut driven = self.driven();
        if driven.last_sent != Some(RELEASE) {
            release(&mut driven.device)?;
            driven.last_sent = Some(RELEASE);
        }
        Ok(())
    }

    /// Waits up to this long for the controller's next input report, and returns whether there was
    /// one. Once it's being released, there never is, and this doesn't wait.
    pub fn wait_for_report(&mut self, wait: Duration) -> io::Result<bool> {
        let read = self.unless_releasing(|driven| driven.read(wait));
        Ok(read.transpose()?.unwrap_or(false))
    }

    /// Does nothing once it's being released.
    fn unless_releasing<T>(&self, act: impl FnOnce(&mut Driven<D>) -> T) -> Option<T> {
        let releasing = || self.0.releasing.load(SeqCst);
        if releasing() {
            return None;
        }
        let mut driven = self.driven();
        // It may have been released while this waited for its turn.
        (!releasing()).then(|| act(&mut driven))
    }

    /// A panic on another thread mustn't stop the controller from being released.
    fn driven(&self) -> MutexGuard<'_, Driven<D>> {
        (self.0.driven.lock()).unwrap_or_else(PoisonError::into_inner)
    }
}

impl<D: Device> Driven<D> {
    /// Returns whether there was a report.
    fn read(&mut self, wait: Duration) -> io::Result<bool> {
        let input = self.device.read(wait)?;
        if let Some(input) = &input {
            self.positions = usb::trigger_positions(input).unwrap_or(self.positions);
            match usb::is_ours(input) {
                Some(true) => self.echo_within = 0,
                Some(false) if self.echo_within > 0 => self.echo_within -= 1,
                // Another program has written, so the next frame is written in full.
                Some(false) => self.last_sent = None,
                None => {}
            }
        }
        Ok(input.is_some())
    }

    fn send(&mut self, report: Report) -> io::Result<()> {
        let changes = match &self.last_sent {
            Some(last) => usb::changes(&report, last),
            None => {
                self.echo_within = ECHO_WITHIN;
                Some(report)
            }
        };
        if let Some(changes) = changes {
            self.device.write(&changes)?;
            self.last_sent = Some(report);
        }
        Ok(())
    }
}

impl<D: Device> Connection for Usb<D> {
    /// The controller can't say whether it has the force mode, so the player's setting has to.
    fn capabilities(&self) -> Capabilities {
        Capabilities::ALL
    }

    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>> {
        // Several can be waiting if the last step was late, and only the latest counts.
        while self.wait_for_report(Duration::ZERO)? {}
        Ok(Some(self.driven().positions))
    }

    /// The controller holds what it was last told, so only changes are written, except that a force
    /// is written every time. If another program has written since, everything is.
    fn send(&mut self, _at: Duration, frame: ControllerFrame) -> io::Result<()> {
        let report = usb::report(&frame);
        let sent = self.unless_releasing(|driven| driven.send(report));
        sent.unwrap_or(Ok(()))
    }
}
