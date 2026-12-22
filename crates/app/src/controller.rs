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
use crate::watchdog::Watchdog;

/// How many times to try to release the controller when there won't be another chance, and how far
/// apart. A write can take a second to fail, and Windows only waits about 5 seconds after Ctrl+C or
/// before shutting down. Before sleep it's about 2, so the last try can come too late.
const RELEASE_TRIES: u32 = 3;
const RELEASE_EVERY: Duration = Duration::from_millis(100);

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
    /// Whether it has to be left alone for now.
    paused: bool,
    /// How many pauses there have been.
    pauses: u32,
    /// Always knows whether `usb` is there.
    watchdog: Option<Watchdog>,
}

impl<D> Held<D> {
    fn hold(&mut self, id: &Id, usb: Usb<D>) {
        if let Some(watchdog) = &mut self.watchdog {
            watchdog.has(id);
        }
        self.usb = Some(usb);
    }

    fn forget(&mut self) {
        if self.usb.is_some()
            && let Some(watchdog) = &mut self.watchdog
        {
            // Before closing the device, which can take a while. If the app were killed first, the
            // watchdog would release a controller that another program may be using by then.
            watchdog.has_let_go();
        }
        self.usb = None;
    }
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
                paused: false,
                pauses: 0,
                watchdog: None,
            })),
        }
    }

    /// Has this watchdog release the controller if the app can't. Call it before taking one.
    pub fn watch_with(&self, watchdog: Watchdog) {
        self.held().watchdog = Some(watchdog);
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
        let (id, device) = {
            let mut finder = self.finder();
            match finder.choose()?.cloned() {
                Some(id) => {
                    let device = finder.ports.open(&id)?;
                    (id, device)
                }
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
        if held.paused {
            return Err(io::Error::other(
                "the PC is going to sleep or shutting down",
            ));
        }
        // The last one is only still here if it couldn't be released, and it may be another
        // controller. If it's been unplugged this fails again, which mustn't stop the new one.
        let _ = Self::release(&mut held);
        held.hold(&id, usb.clone());
        Ok(usb)
    }

    /// Releases the controller if the app has it. Nothing more is written until it's taken again.
    pub fn let_go(&self) -> io::Result<()> {
        Self::release(&mut self.held())
    }

    /// Lets go until `resume`, whatever any other thread does in between. If it fails, it can be
    /// called again.
    pub fn pause(&self) -> io::Result<()> {
        let mut held = self.held();
        if !held.paused {
            held.paused = true;
            held.pauses += 1;
        }
        Self::release(&mut held)
    }

    /// Lets the controller be taken again after a pause.
    pub fn resume(&self) {
        self.held().paused = false;
    }

    /// How many pauses there have been, or `None` during one. If the number has changed, whatever
    /// was taken before has been released, even if the pause was too short to notice.
    pub fn pauses(&self) -> Option<u32> {
        let held = self.held();
        (!held.paused).then_some(held.pauses)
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
        self.held().forget();
    }

    fn release(held: &mut Held<D>) -> io::Result<()> {
        if let Some(usb) = &held.usb {
            usb.release()?;
            held.forget();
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

/// Tries a few times, because a write can fail when the controller is still there.
pub(crate) fn try_to_release(mut release: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut result = release();
    for _ in 1..RELEASE_TRIES {
        if result.is_ok() {
            break;
        }
        thread::sleep(RELEASE_EVERY);
        result = release();
    }
    result
}

/// What to tell the player when the controller couldn't be released.
pub(crate) fn not_released(error: &io::Error) -> String {
    format!("Couldn't release the controller, so unplug it if a trigger stays stiff: {error}")
}

/// Pauses the controller, trying a few times. If that fails, the log says so.
pub fn pause_or_log<D: Device>(controller: &Controller<D>, log: &Log) {
    if let Err(error) = try_to_release(|| controller.pause()) {
        log.write_and_print(&not_released(&error));
    }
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
        if let Err(error) = try_to_release(|| self.controller.close()) {
            self.log.write_and_print(&not_released(&error));
        }
    }
}

impl<D: Device> Drop for CloseOnDrop<D> {
    fn drop(&mut self) {
        self.close();
    }
}
