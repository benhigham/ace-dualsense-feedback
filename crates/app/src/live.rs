//! Reads ACE's telemetry while it's running, and steps the core with it.
//!
//! Reading has its own thread, so that stepping can follow the controller's reports, and a slow
//! controller never holds up reading. They share the latest pages and a count of the physics frames
//! read.

mod search;

use std::io;
use std::mem;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use feedback_core::{
    Capabilities, ControllerFrame, Core, Pages, Settings, State, TriggerPositions,
};

use crate::connection::Connection;
use crate::controller::{Controller, not_released};
use crate::player_settings::LatestSettings;
use crate::recorder::{Recorder, Tap};
use crate::status::AppStatus;
use crate::telemetry::{Latest, STEP};
use crate::usb::{Device, Usb};
use crate::windows::{self, Process, SharedPage};

use search::{Look, Saw, Search};

const ACE: &str = "AssettoCorsaEVO.exe";

/// How often to look for ACE while it isn't running. Each look lists every process.
const FIND_EVERY: Duration = Duration::from_millis(500);

/// How often to try pages that aren't open. The physics page only appears once a session has
/// loaded.
const OPEN_EVERY: Duration = Duration::from_millis(100);

/// How long after a step the controller's next report can come before a timer takes over. Reports
/// are about as far apart as steps, but not exactly.
const REPORT_WITHIN: Duration = Duration::from_millis(8);

/// How many times to try to release the controller, and how far apart. A write can fail when the
/// controller is still there, and then a trigger would stay stiff.
const RELEASE_TRIES: u32 = 5;
const RELEASE_EVERY: Duration = Duration::from_secs(1);

const READ_EVERY: Duration = Duration::from_millis(1);

/// What went into one step of the core, and what came out.
pub struct Step<'a> {
    /// The time since the app started.
    pub at: Duration,
    pub pages: Pages<'a>,
    pub status: AppStatus,
    /// The drive so far, or the last one while Idle.
    pub drive: DriveTiming,
    /// What has just happened to the controller, in words for the log.
    pub news: Vec<String>,
}

/// How well the loop kept time over one drive. Here a drive runs from leaving Idle until it's Idle
/// again, so a pause ends it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriveTiming {
    pub lasted: Duration,
    pub steps: u32,
    /// The longest time from one step to the next.
    pub longest_gap: Duration,
    /// How many steps came so late that at least one was missed.
    pub late: u32,
    /// How many physics frames were read. ACE writes about 333 a second.
    pub physics_frames: u64,
}

/// Follows ACE, calling `on_step` after each step of the core until it says to stop. The recorder
/// gets everything that's read, because steps are too far apart to see every physics frame. The
/// player can change the settings meanwhile, and the next step has them.
///
/// The app has the controller for as long as ACE is running, whenever it's connected, except
/// between `Controller::pause` and `resume`. It may still have it when this returns or panics, so
/// close it afterwards.
pub fn run<D: Device + Send + 'static>(
    recorder: &Recorder,
    latest_settings: &LatestSettings,
    controller: &Controller<D>,
    mut on_step: impl FnMut(&Step) -> ControlFlow<()>,
) {
    windows::stay_at_full_speed();
    windows::raise_thread_priority();
    let started = Instant::now();
    let reader = Reader::start(recorder.tap());
    let mut settings = Settings::default();
    let mut core = Core::default();
    let mut timer = DriveTimer::default();
    let mut live = LiveController::new(controller);
    loop {
        let (latest, physics_frames) = reader.latest();
        let at = started.elapsed();
        let pages = latest.pages();
        if live.follow(pages.ace_running) {
            core.controller_connected();
        }
        let (positions, capabilities) = live.ready();
        latest_settings.update(&mut settings);
        let (status, frame) = core.step(at, &pages, positions, capabilities, &settings);
        live.send(at, frame);
        recorder.follow(&status);
        let step = Step {
            at,
            pages,
            status: AppStatus {
                core: status,
                controller_found: live.is_found(),
            },
            drive: timer.step(at, status.state, physics_frames),
            news: mem::take(&mut live.news),
        };
        if on_step(&step).is_break() {
            return;
        }
        live.wait();
    }
}

/// The controller while ACE is running, if there is one. It sets the pace too.
struct LiveController<'a, D> {
    controller: &'a Controller<D>,
    search: Search<D>,
    /// Whether there's a controller that works, once the app knows.
    found: Option<bool>,
    usb: Option<Usb<D>>,
    /// While the app should have the controller, how many times that has been paused before.
    wanted: Option<u32>,
    /// Whether the controller's reports set the pace. The timer does when they stop.
    reporting: bool,
    timer: Pace,
    /// How many more times to try to release it, and when to try next.
    release_tries: u32,
    next_release: Instant,
    /// What has happened since the last step.
    news: Vec<String>,
}

impl<'a, D: Device + Send + 'static> LiveController<'a, D> {
    fn new(controller: &'a Controller<D>) -> Self {
        Self {
            controller,
            search: Search::start(controller.clone()),
            found: None,
            usb: None,
            wanted: None,
            reporting: false,
            timer: Pace::new(STEP),
            release_tries: 0,
            next_release: Instant::now(),
            news: Vec::new(),
        }
    }

    /// Has the controller only while ACE is running, and not while the PC sleeps or shuts down.
    /// Returns whether it has just been connected to.
    fn follow(&mut self, ace_running: bool) -> bool {
        let wanted = self.controller.pauses().filter(|_| ace_running);
        let is_wanted = wanted.is_some();
        if wanted != mem::replace(&mut self.wanted, wanted) {
            if is_wanted {
                // From before a pause that was too short to notice.
                self.usb = None;
                // Taking it releases it first if that's still to do.
                self.release_tries = 0;
                self.search.look_for(Look::ToTake, Duration::ZERO);
            } else {
                self.let_go();
                self.search.look_for(Look::Only, Duration::ZERO);
            }
        } else if self.release_tries > 0 && Instant::now() >= self.next_release {
            self.try_release();
        }
        let mut connected = false;
        while let Some(saw) = self.search.saw() {
            match saw {
                Saw::Taken(usb) if is_wanted => {
                    self.usb = Some(usb);
                    self.reporting = true;
                    connected = true;
                }
                // ACE closed, or a pause started, while it was being taken.
                Saw::Taken(_) => self.let_go(),
                Saw::NotTaken(error) if is_wanted => self.not_found(&error),
                Saw::Connected if !is_wanted => self.is_working(),
                Saw::NotConnected(error) if !is_wanted => self.not_found(&error),
                // From before that changed.
                Saw::NotTaken(_) | Saw::Connected | Saw::NotConnected(_) => {}
            }
        }
        connected
    }

    /// What the next step needs to know about the controller.
    fn ready(&mut self) -> (TriggerPositions, Capabilities) {
        let positions = self.with_usb(|usb| usb.trigger_positions()).flatten();
        let capabilities = (self.usb.as_ref()).map_or(Capabilities::ALL, Usb::capabilities);
        (positions.unwrap_or_default(), capabilities)
    }

    fn send(&mut self, at: Duration, frame: ControllerFrame) {
        // One that's connected but can't be written to doesn't count.
        if self.with_usb(|usb| usb.send(at, frame)).is_some() {
            self.is_working();
        }
    }

    /// Until the app has looked, there's no reason to say that anything is wrong.
    fn is_found(&self) -> bool {
        self.found.unwrap_or(true)
    }

    fn is_working(&mut self) {
        if self.found.replace(true) != Some(true) {
            self.news.push("Controller found".into());
        }
    }

    fn not_found(&mut self, error: &io::Error) {
        if self.found.replace(false) != Some(false) {
            self.news.push(match error.kind() {
                io::ErrorKind::NotFound => "Controller not found".into(),
                _ => format!("Controller not found: {error}"),
            });
        }
    }

    fn lost(&mut self, error: &io::Error) {
        if self.found.replace(false) != Some(false) {
            self.news.push(format!("Controller lost: {error}"));
        }
        self.usb = None;
        // It has probably been unplugged, but if it hasn't, a trigger could be stiff. If this fails
        // and there's still a controller, it's tried again when that's taken or ACE closes.
        let _ = self.controller.let_go();
        self.search.look_for(Look::ToTake, search::EVERY);
    }

    /// Waits until the next step is due.
    fn wait(&mut self) {
        // The timer is more exact than a wait for a report that doesn't come.
        let wait = match self.reporting {
            true => REPORT_WITHIN,
            false => {
                self.timer.wait();
                Duration::ZERO
            }
        };
        self.reporting = (self.with_usb(|usb| usb.wait_for_report(wait))).unwrap_or(false);
        if self.reporting || !wait.is_zero() {
            self.timer.restart();
        }
    }

    /// Does nothing without a controller. If this fails, the app carries on without it and looks
    /// for it again.
    fn with_usb<T>(&mut self, act: impl FnOnce(&mut Usb<D>) -> io::Result<T>) -> Option<T> {
        match act(self.usb.as_mut()?) {
            Ok(done) => Some(done),
            Err(error) => {
                self.lost(&error);
                None
            }
        }
    }

    fn let_go(&mut self) {
        self.usb = None;
        self.release_tries = RELEASE_TRIES;
        self.try_release();
    }

    /// Only the last failure is news.
    fn try_release(&mut self) {
        self.release_tries -= 1;
        if let Err(error) = self.controller.let_go() {
            self.next_release = Instant::now() + RELEASE_EVERY;
            if self.release_tries == 0 {
                self.news.push(not_released(&error));
            }
        } else {
            self.release_tries = 0;
        }
    }
}

/// Measures each drive as the steps go by.
#[derive(Default)]
struct DriveTimer {
    drive: DriveTiming,
    in_drive: bool,
    last_step: Duration,
    last_physics_frames: u64,
}

impl DriveTimer {
    /// The step that ends a drive still counts, in case it was late.
    fn step(&mut self, at: Duration, state: State, physics_frames: u64) -> DriveTiming {
        let was_in_drive = mem::replace(&mut self.in_drive, state != State::Idle);
        if self.in_drive && !was_in_drive {
            self.drive = DriveTiming::default();
        }
        let gap = at - mem::replace(&mut self.last_step, at);
        let new_frames = physics_frames - self.last_physics_frames;
        self.last_physics_frames = physics_frames;
        if self.in_drive || was_in_drive {
            self.drive.lasted += gap;
            self.drive.steps += 1;
            self.drive.longest_gap = self.drive.longest_gap.max(gap);
            self.drive.late += u32::from(gap >= 2 * STEP);
            self.drive.physics_frames += new_frames;
        }
        self.drive
    }
}

/// The thread that reads ACE's pages. It stops when this is dropped.
struct Reader {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Latest>,
    /// How many physics frames have been read since the app started.
    physics_frames: AtomicU64,
    stopping: AtomicBool,
}

impl Reader {
    fn start(tap: Tap) -> Self {
        let shared = Arc::new(Shared::default());
        let thread = thread::spawn({
            let shared = shared.clone();
            move || shared.read(tap)
        });
        Self {
            shared,
            thread: Some(thread),
        }
    }

    /// The latest pages, and how many physics frames have been read so far. If reading has panicked,
    /// so does this, because the pages would never change again.
    fn latest(&self) -> (Latest, u64) {
        let stopped = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        assert!(!stopped, "reading the telemetry has stopped");
        let latest = self.shared.latest.lock().unwrap().clone();
        (latest, self.shared.physics_frames.load(Relaxed))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            // A panic has already been printed.
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn read(&self, mut tap: Tap) {
        windows::raise_thread_priority();
        let started = Instant::now();
        while !self.stopping.load(Relaxed) {
            if let Some(ace) = Process::find(ACE) {
                self.read_until_exit(&ace, started, &mut tap);
                *self.latest.lock().unwrap() = Latest::default();
                tap.offer(started.elapsed(), &Pages::default());
            }
            thread::sleep(FIND_EVERY);
        }
    }

    /// Closes the pages before it returns, because Windows would keep them for as long as they're
    /// open here.
    fn read_until_exit(&self, ace: &Process, started: Instant, tap: &mut Tap) {
        let mut pages = OpenPages::default();
        let mut next = Latest::default();
        let mut pace = Pace::new(READ_EVERY);
        let mut last_tried = None;
        let mut counter = None;
        while ace.is_running() && !self.stopping.load(Relaxed) {
            if last_tried.is_none_or(|at: Instant| at.elapsed() >= OPEN_EVERY) {
                pages.open_missing();
                last_tried = Some(Instant::now());
            }
            if pages.copy_to(&mut next) {
                let last = mem::replace(&mut counter, next.pages().counter());
                if counter.is_some() && counter != last {
                    self.physics_frames.fetch_add(1, Relaxed);
                }
                tap.offer(started.elapsed(), &next.pages());
                mem::swap(&mut *self.latest.lock().unwrap(), &mut next);
            }
            if pages.any_open() {
                pace.wait();
            } else {
                thread::sleep(OPEN_EVERY);
            }
        }
    }
}

#[derive(Default)]
struct OpenPages {
    graphics: Option<SharedPage>,
    physics: Option<SharedPage>,
    static_page: Option<SharedPage>,
}

impl OpenPages {
    fn open_missing(&mut self) {
        let open = |page: &mut Option<_>, name| {
            if page.is_none() {
                *page = SharedPage::open(name);
            }
        };
        open(&mut self.graphics, r"Local\acevo_pmf_graphics");
        open(&mut self.physics, r"Local\acevo_pmf_physics");
        open(&mut self.static_page, r"Local\acevo_pmf_static");
    }

    fn any_open(&self) -> bool {
        self.graphics.is_some() || self.physics.is_some() || self.static_page.is_some()
    }

    /// Returns false if any page was half-written. None of them should be used then, because a new
    /// status must never go with an old physics page.
    fn copy_to(&self, latest: &mut Latest) -> bool {
        let copy = |page: &Option<SharedPage>, bytes: &mut Option<Vec<u8>>| match page {
            Some(page) => page.copy_to(bytes.get_or_insert_default()),
            None => {
                *bytes = None;
                true
            }
        };
        latest.ace_running = true;
        // Graphics has to come before physics. When ACE goes live, the counter's last move comes
        // just before the new status, and the core must never see that move as a later one.
        copy(&self.graphics, &mut latest.graphics)
            && copy(&self.physics, &mut latest.physics)
            && copy(&self.static_page, &mut latest.static_page)
    }
}

/// Keeps a loop to a steady pace. The standard library's sleep uses Windows' high-resolution timer.
struct Pace {
    every: Duration,
    next: Instant,
}

impl Pace {
    fn new(every: Duration) -> Self {
        Self {
            every,
            next: Instant::now(),
        }
    }

    /// Counts the next turn from now.
    fn restart(&mut self) {
        self.next = Instant::now();
    }

    /// Waits for the next turn. A loop that has fallen behind carries on from now, and doesn't rush
    /// to catch up.
    fn wait(&mut self) {
        let now = Instant::now();
        self.next = (self.next + self.every).max(now);
        thread::sleep(self.next - now);
    }
}
