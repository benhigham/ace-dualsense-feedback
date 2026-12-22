//! The controller for as long as the app runs. The app only has it some of the time, so that other
//! games can use it the rest of the time.

use std::ffi::CString;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::log::Log;
use crate::message::CONNECT_IT;
use crate::usb::{Device, Usb};

/// How many times to try to release the controller as the app ends, and how far apart. A write can
/// take a second to fail, and after Ctrl+C Windows only waits about 5 seconds.
const CLOSE_TRIES: u32 = 3;
const CLOSE_EVERY: Duration = Duration::from_millis(100);

/// Tells controllers apart for as long as they're connected. On Windows it's the device's path,
/// which has a serial number in it. It has no `Debug`, so that it's never logged by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Id(pub CString);

/// The computer's USB ports.
pub trait Ports: Send {
    type Device;

    /// Every controller that's connected via USB, in any order. This only looks: it mustn't open
    /// them in a way that other programs could notice.
    fn connected(&mut self) -> io::Result<Vec<Id>>;

    fn open(&mut self, id: &Id) -> io::Result<Self::Device>;
}

/// Finds the controller, and lets go of it. With more than one, it keeps to the first one it found
/// for as long as that's connected. Clones share it, so that any thread can close it.
pub struct Controller<D> {
    finder: Arc<Mutex<Finder<D>>>,
    held: Arc<Mutex<Held<D>>>,
}

struct Finder<D> {
    ports: Box<dyn Ports<Device = D>>,
    /// The last one found.
    chosen: Option<Id>,
}

impl<D> Finder<D> {
    fn choose(&mut self) -> io::Result<Option<&Id>> {
        let mut connected = self.ports.connected()?;
        if !(self.chosen.as_ref()).is_some_and(|chosen| connected.contains(chosen)) {
            self.chosen = (!connected.is_empty()).then(|| connected.swap_remove(0));
        }
        Ok(self.chosen.as_ref())
    }
}

struct Held<D> {
    /// It stays here if it couldn't be released, so that closing tries again.
    usb: Option<Usb<D>>,
    closed: bool,
}

impl<D> Clone for Controller<D> {
    fn clone(&self) -> Self {
        Self {
            finder: self.finder.clone(),
            held: self.held.clone(),
        }
    }
}

impl<D: Device> Controller<D> {
    /// This doesn't look for one yet.
    pub fn new(ports: impl Ports<Device = D> + 'static) -> Self {
        Self {
            finder: Arc::new(Mutex::new(Finder {
                ports: Box::new(ports),
                chosen: None,
            })),
            held: Arc::new(Mutex::new(Held {
                usb: None,
                closed: false,
            })),
        }
    }

    /// Looks for a controller to take, without taking it. If there isn't one, there's nothing left
    /// to release either.
    pub fn is_connected(&self) -> io::Result<bool> {
        let connected = self.finder().choose()?.is_some();
        if !connected {
            self.forget();
        }
        Ok(connected)
    }

    /// Finds the controller and connects to it. Nothing is written to it yet. The error is
    /// `NotFound` if there isn't one.
    pub fn take(&self) -> io::Result<Usb<D>> {
        // Looking can take a while, and closing mustn't wait for it.
        let device = {
            let mut finder = self.finder();
            match finder.choose()?.cloned() {
                Some(id) => finder.ports.open(&id)?,
                None => {
                    self.forget();
                    let problem = format!("no controller found. {CONNECT_IT}");
                    return Err(io::Error::new(io::ErrorKind::NotFound, problem));
                }
            }
        };
        let usb = Usb::new(device);
        let mut held = self.held();
        if held.closed {
            return Err(io::Error::other("the app is closing"));
        }
        // The last one is only still here if it couldn't be released, and it may be another
        // controller. If it's been unplugged this fails again, which mustn't stop the new one.
        let _ = Self::release(&mut held);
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

    /// With no controller connected, there's nothing left to release.
    fn forget(&self) {
        self.held().usb = None;
    }

    fn release(held: &mut Held<D>) -> io::Result<()> {
        if let Some(usb) = &held.usb {
            usb.release()?;
            held.usb = None;
        }
        Ok(())
    }

    fn finder(&self) -> MutexGuard<'_, Finder<D>> {
        self.finder.lock().unwrap_or_else(PoisonError::into_inner)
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
        let mut result = self.controller.close();
        for _ in 1..CLOSE_TRIES {
            if result.is_ok() {
                return;
            }
            thread::sleep(CLOSE_EVERY);
            result = self.controller.close();
        }
        if let Err(error) = result {
            self.log.write_and_print(&not_released(&error));
        }
    }
}

impl<D: Device> Drop for CloseOnDrop<D> {
    fn drop(&mut self) {
        self.close();
    }
}
