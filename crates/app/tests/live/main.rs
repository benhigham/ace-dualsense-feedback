//! Live telemetry from a fake ACE in another process. ACE's pages and process have fixed names, so
//! only one of these tests runs at a time.
#![cfg(windows)]

mod exe;
mod fake_ace;
mod lines;

use std::fs;
use std::mem;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ace_dualsense_feedback::live::{self, DriveTiming};
use ace_dualsense_feedback::recorder::Recorder;
use ace_dualsense_feedback::recording::{Content, PageKind, Recording};
use feedback_core::State::{self, Driving, Idle, Resuming};

use fake_ace::{FakeAce, LIVE, OFF, PAUSED, pages_that_exist};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    // A test that failed doesn't affect the next one.
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What reached the core in one step, and what it made of it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    ace_running: bool,
    static_page: bool,
    /// From the graphics page, if it's open.
    status: Option<i32>,
    /// From the physics page, if it's open.
    counter: Option<i32>,
    graphics_counter: Option<i32>,
    /// Whether the physics page is all from one frame. The fake ACE writes the counter at its start
    /// and then at its end, so the end is only ever later if the counter moved during the copy.
    whole: bool,
    state: State,
    drive: DriveTiming,
}

/// The app's live telemetry, running on its own thread while a test tells the fake ACE what to do.
struct App {
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<Mutex<bool>>,
    /// How long to hold up the next step for.
    hold_up: Arc<Mutex<Duration>>,
    thread: Option<JoinHandle<()>>,
}

impl App {
    fn start() -> Self {
        Self::start_with(Recorder::new("not used".into()))
    }

    fn start_with(recorder: Recorder) -> Self {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(Mutex::new(false));
        let hold_up = Arc::new(Mutex::new(Duration::ZERO));
        let thread = thread::spawn({
            let (seen, stop, hold_up) = (seen.clone(), stop.clone(), hold_up.clone());
            move || {
                live::run(&recorder, |step| {
                    let int = |page: &[u8], at: usize| {
                        i32::from_le_bytes(page[at..at + 4].try_into().unwrap())
                    };
                    seen.lock().unwrap().push(Seen {
                        ace_running: step.pages.ace_running,
                        static_page: step.pages.static_page.is_some(),
                        status: step.pages.graphics.map(|page| int(page, 4)),
                        counter: step.pages.counter(),
                        graphics_counter: step.pages.graphics.map(|page| int(page, 0)),
                        whole: (step.pages.physics)
                            .is_none_or(|page| int(page, page.len() - 4) <= int(page, 0)),
                        state: step.status.state,
                        drive: step.drive,
                    });
                    thread::sleep(mem::take(&mut *hold_up.lock().unwrap()));
                    match *stop.lock().unwrap() {
                        true => ControlFlow::Break(()),
                        false => ControlFlow::Continue(()),
                    }
                });
            }
        });
        Self {
            seen,
            stop,
            hold_up,
            thread: Some(thread),
        }
    }

    /// Waits for a step like this, then returns every step since the last wait, up to that one.
    fn wait_for(&self, what: &str, wanted: impl Fn(&Seen) -> bool) -> Vec<Seen> {
        let started = Instant::now();
        loop {
            let mut seen = self.seen.lock().unwrap();
            if let Some(found) = seen.iter().position(&wanted) {
                return seen.drain(..=found).collect();
            }
            let last = seen.last().copied();
            drop(seen);
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "never saw {what}, only {last:?}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        *self.stop.lock().unwrap() = true;
        let result = self.thread.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

#[test]
fn follows_ace_through_a_drive_a_pause_a_quit_and_a_kill() {
    let _guard = one_at_a_time();
    let app = App::start();

    let closed = app.wait_for("ACE closed", |seen| !seen.ace_running);
    assert_eq!(closed.last().unwrap().state, Idle);
    thread::sleep(Duration::from_millis(700));
    assert_eq!(pages_that_exist(), 0, "the app created a page");

    let mut ace = FakeAce::start();
    let loading = app.wait_for("ACE running", |seen| seen.ace_running);
    let loaded = *loading.last().unwrap();
    assert_eq!((loaded.status, loaded.counter), (None, None));
    assert!(!loaded.static_page);

    ace.menu();
    let menu = app.wait_for("the menu", |seen| {
        seen.status == Some(OFF) && seen.static_page
    });
    assert!(menu.iter().all(|seen| seen.counter.is_none()));

    ace.load();
    let loaded = app.wait_for("a loaded session", |seen| seen.counter.is_some());
    assert_eq!(loaded.last().unwrap().state, Idle);

    let before = ace.drive();
    let start = app.wait_for("Driving", |seen| seen.state == Driving);
    assert!(start.last().unwrap().counter > Some(before));

    thread::sleep(Duration::from_secs(1));
    let last = ace.pause();
    let drive = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));
    let paused = drive.last().unwrap();
    assert_eq!(paused.state, Idle);
    assert_eq!(paused.counter, Some(last), "the last frame of the drive");
    assert!(drive.is_sorted_by_key(|seen| seen.counter));

    // Long enough for the counter to run on, as it does in ACE.
    thread::sleep(Duration::from_millis(600));
    let still = ace.resume();
    let resume = app.wait_for("Driving again", |seen| seen.state == Driving);
    assert!(
        resume.last().unwrap().counter > Some(still),
        "Driving before the values were back"
    );
    let resuming = resume.iter().filter(|seen| seen.state == Resuming);
    assert!(resuming.clone().count() > 50);
    assert!(resuming.clone().all(|seen| seen.status == Some(LIVE)));

    ace.quit();
    app.wait_for("the menu", |seen| {
        seen.status == Some(OFF) && seen.state == Idle
    });
    let quit = app.wait_for("ACE closed", |seen| !seen.ace_running);
    assert_closed(quit.last().unwrap());

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    app.wait_for("Driving", |seen| seen.state == Driving);
    ace.kill();
    let killed = app.wait_for("ACE closed", |seen| !seen.ace_running);
    assert_closed(killed.last().unwrap());

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    app.wait_for("Driving", |seen| seen.state == Driving);
}

fn assert_closed(seen: &Seen) {
    assert_eq!(seen.state, Idle);
    assert_eq!((seen.status, seen.counter), (None, None));
    assert!(!seen.static_page);
    assert_eq!(pages_that_exist(), 0, "the app kept a page open");
}

#[test]
fn pages_that_change_while_being_read_reach_the_core_whole_and_in_order() {
    let _guard = one_at_a_time();
    let app = App::start();
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.rush();
    app.wait_for("Driving", |seen| seen.state == Driving);
    thread::sleep(Duration::from_secs(2));
    ace.pause();
    let rush = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));

    let counters = rush.iter().map(|seen| seen.counter);
    assert!(counters.is_sorted_by(|a, b| a <= b));
    assert!(rush.iter().all(|seen| seen.whole));
    // The fake ACE writes each frame to the physics page first. If the app read that page first
    // too, it could miss a frame there and then see it on the graphics page. After a pause, the
    // core would see the new status before the counter's last move, and take that move for a fresh
    // one.
    let behind = rush
        .iter()
        .find(|seen| seen.counter < seen.graphics_counter);
    assert!(
        behind.is_none(),
        "physics was read before graphics: {behind:?}"
    );
}

#[test]
fn a_drive_shows_how_well_the_loop_kept_time() {
    let _guard = one_at_a_time();
    let app = App::start();
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    let menu = app.wait_for("a loaded session", |seen| seen.counter.is_some());
    assert_eq!(menu.last().unwrap().drive, DriveTiming::default());

    let before = ace.drive();
    thread::sleep(Duration::from_secs(3));
    *app.hold_up.lock().unwrap() = Duration::from_millis(50);
    thread::sleep(Duration::from_secs(3));
    let written = u64::try_from(ace.pause() - before).unwrap();
    let pause = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));
    let drive = pause.last().unwrap().drive;

    let read = drive.physics_frames;
    assert!(read <= written, "{read} of {written}");
    assert!(read * 100 >= written * 98, "{read} of {written}");
    assert!(
        (5.9..7.0).contains(&drive.lasted.as_secs_f64()),
        "{drive:?}"
    );
    // Every 4 ms would be 1,500. The fake ACE and the tests can slow a small computer down.
    assert!((1200..1800).contains(&drive.steps), "{drive:?}");
    assert!(drive.longest_gap >= Duration::from_millis(50), "{drive:?}");
    assert!((1..drive.steps / 10).contains(&drive.late), "{drive:?}");

    thread::sleep(Duration::from_millis(100));
    let paused = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));
    assert_eq!(paused.last().unwrap().drive, drive, "it stays while Idle");

    ace.resume();
    let resumed = app.wait_for("Resuming", |seen| seen.state == Resuming);
    assert_eq!(
        resumed.last().unwrap().drive.steps,
        1,
        "each drive starts again"
    );
}

#[test]
fn a_drive_can_be_saved_while_it_goes_on() {
    let _guard = one_at_a_time();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("live-saved");
    let _ = fs::remove_dir_all(&folder);
    let recorder = Recorder::new(folder);
    recorder.set_on(true);
    let app = App::start_with(recorder.clone());
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    app.wait_for("a loaded session", |seen| seen.counter.is_some());
    let before = ace.drive();
    app.wait_for("Driving", |seen| seen.state == Driving);

    // Saves one after another, for as long as the drive lasts.
    let (sender, saved) = mpsc::channel();
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(500));
        let sender = sender.clone();
        recorder.save(move |result| sender.send(result.unwrap()).unwrap());
    }
    let last = ace.pause();
    let pause = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));
    let drive = pause.last().unwrap().drive;
    assert!(drive.late < drive.steps / 100, "{drive:?}");

    recorder.finish_saving();
    recorder.save(move |result| sender.send(result.unwrap()).unwrap());
    recorder.finish_saving();
    let whole = saved.try_iter().last().unwrap();
    let mut recording = Recording::open(&whole).unwrap();
    let mut counters = Vec::new();
    while let Some(record) = recording.next_record().unwrap() {
        if let Content::Page(PageKind::Physics, page) = record.content {
            counters.push(i32::from_le_bytes(page[..4].try_into().unwrap()));
        }
    }
    counters.retain(|counter| (before..=last).contains(counter));
    counters.dedup();
    assert!(counters.is_sorted());
    let written = (last - before) as usize;
    assert!(
        counters.len() * 100 >= written * 98,
        "{} of {written}",
        counters.len()
    );
}
