//! The controller for as long as the app runs. The app only has it some of the time, so that other
//! games can use it the rest of the time.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::log::Log;
use crate::usb::{Device, Usb};

/// Finds the controller, and lets go of it. Clones share it, so that any thread can close it.
pub struct Controller<D> {
    find: Arc<dyn Fn() -> io::Result<D> + Send + Sync>,
    held: Arc<Mutex<Held<D>>>,
}

struct Held<D> {
    /// It stays here if it couldn't be released, so that closing tries again.
    usb: Option<Usb<D>>,
    closed: bool,
}

impl<D> Clone for Controller<D> {
    fn clone(&self) -> Self {
        Self {
            find: self.find.clone(),
            held: self.held.clone(),
        }
    }
}

impl<D: Device> Controller<D> {
    /// Nothing is looked for until it's taken.
    pub fn new(find: impl Fn() -> io::Result<D> + Send + Sync + 'static) -> Self {
        Self {
            find: Arc::new(find),
            held: Arc::new(Mutex::new(Held {
                usb: None,
                closed: false,
            })),
        }
    }

    /// Finds the controller and connects to it. Nothing is written to it yet.
    pub fn take(&self) -> io::Result<Usb<D>> {
        // Looking can take a while, and closing mustn't wait for it.
        let usb = Usb::new((self.find)()?);
        let mut held = self.held();
        if held.closed {
            return Err(io::Error::other("the app is closing"));
        }
        held.usb = Some(usb.clone());
        Ok(usb)
    }

    /// Releases the controller if the app has it. Nothing more is written until it's taken again.
    pub fn let_go(&self) -> io::Result<()> {
        Self::release(&mut self.held())
    }

    /// Lets go for good, whatever any other thread does afterwards. If it fails, it can be called
    /// again.
    pub fn close(&self) -> io::Result<()> {
        let mut held = self.held();
        held.closed = true;
        Self::release(&mut held)
    }

    fn release(held: &mut Held<D>) -> io::Result<()> {
        if let Some(usb) = &held.usb {
            usb.release()?;
            held.usb = None;
        }
        Ok(())
    }

    /// A panic on another thread mustn't stop the controller from being released.
    fn held(&self) -> MutexGuard<'_, Held<D>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What to tell the player when the controller couldn't be released.
pub(crate) fn not_released(error: &io::Error) -> String {
    format!("Couldn't release the controller, so unplug it if a trigger stays stiff: {error}")
}

/// Closes the controller when it's dropped, which most panics do too.
pub struct CloseOnDrop<D: Device> {
    controller: Controller<D>,
    log: Log,
}

impl<D: Device> CloseOnDrop<D> {
    /// If closing fails, the log says so, as well as the terminal.
    pub fn new(controller: &Controller<D>, log: &Log) -> Self {
        Self {
            controller: controller.clone(),
            log: log.clone(),
        }
    }

    pub fn close(&self) {
        if let Err(error) = self.controller.close() {
            self.log.write_and_print(&not_released(&error));
        }
    }
}

impl<D: Device> Drop for CloseOnDrop<D> {
    fn drop(&mut self) {
        self.close();
    }
}
