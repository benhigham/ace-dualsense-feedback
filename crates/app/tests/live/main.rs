//! Live telemetry from a fake ACE in another process. ACE's pages and process have fixed names, so
//! only one of these tests runs at a time.
#![cfg(windows)]

mod exe;
mod fake_ace;
#[path = "../fake_controller/mod.rs"]
mod fake_controller;
mod lines;
#[path = "../app/made_up.rs"]
#[expect(dead_code, reason = "the other tests use the rest")]
mod made_up;

use std::fs;
use std::mem;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ace_dualsense_feedback::controller::Controller;
use ace_dualsense_feedback::live::{self, DriveTiming};
use ace_dualsense_feedback::player_settings::LatestSettings;
use ace_dualsense_feedback::recorder::Recorder;
use ace_dualsense_feedback::recording::{Content, PageKind, Recording};
use feedback_core::State::{self, Driving, Idle, Resuming};
use feedback_core::usb::RELEASE;

use fake_ace::{FakeAce, LIVE, OFF, PAUSED, pages_that_exist};
use fake_controller::{BALANCED, FakeDevice, FakePorts, OFF as LOOSE};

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
    controller_found: bool,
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

    /// Without a controller.
    fn start_with(recorder: Recorder) -> Self {
        Self::start_with_controller(recorder, FakePorts::default().controller())
    }

    fn start_with_device(device: &FakeDevice) -> Self {
        let controller = FakePorts::with(device).controller();
        Self::start_with_controller(Recorder::new("not used".into()), controller)
    }

    fn start_with_controller(recorder: Recorder, controller: Controller<FakeDevice>) -> Self {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(Mutex::new(false));
        let hold_up = Arc::new(Mutex::new(Duration::ZERO));
        let thread = thread::spawn({
            let (seen, stop, hold_up) = (seen.clone(), stop.clone(), hold_up.clone());
            move || {
                live::run(&recorder, &LatestSettings::default(), &controller, |step| {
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
                        state: step.status.core.state,
                        drive: step.drive,
                        controller_found: step.status.controller_found,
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

/// Waits until the controller has been given something.
fn wait_until(device: &FakeDevice, what: &str, given: impl Fn(&FakeDevice) -> bool) {
    let started = Instant::now();
    while !given(device) {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "never {what}, only {:?}",
            device.effects().last()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_triggers_follow_the_car_until_ace_closes() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    let app = App::start_with_device(&device);
    app.wait_for("ACE closed", |seen| !seen.ace_running);
    thread::sleep(Duration::from_millis(700));
    assert!(device.reports().is_empty(), "written before ACE started");

    for _ in 0..2 {
        let mut ace = FakeAce::start();
        ace.menu();
        ace.load();
        app.wait_for("a loaded session", |seen| seen.counter.is_some());
        wait_until(&device, "off", |device| {
            device.effects().last() == Some(&LOOSE)
        });
        ace.drive();
        wait_until(&device, "driving", |device| {
            device.effects().last() == Some(&BALANCED)
        });
        ace.pause();
        wait_until(&device, "paused", |device| {
            device.effects().last() == Some(&LOOSE)
        });
        assert_ne!(device.reports().last(), Some(&RELEASE), "let go by a pause");
        ace.resume();
        wait_until(&device, "resumed", |device| {
            device.effects().last() == Some(&BALANCED)
        });
        ace.kill();
        wait_until(&device, "let go", |device| {
            device.reports().last() == Some(&RELEASE)
        });
        let written = device.reports().len();
        app.wait_for("ACE closed", |seen| !seen.ace_running);
        thread::sleep(Duration::from_millis(700));
        assert_eq!(device.reports().len(), written, "written after letting go");
    }
}

#[test]
fn each_input_report_makes_one_step_until_they_stop() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    let app = App::start_with_device(&device);
    let _ace = FakeAce::start();
    app.wait_for("ACE running", |seen| seen.ace_running);
    let steps_since = |last: &mut usize| {
        let steps = app.seen.lock().unwrap().len();
        steps - mem::replace(last, steps)
    };

    // About twice as often as the timer.
    let started = Instant::now();
    let mut last = 0;
    steps_since(&mut last);
    for report in 1..=1000 {
        device.press(0, 0);
        let next = started + Duration::from_millis(2) * report;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    // Reports that come together only make one, on a small computer that's fallen behind.
    let steps = steps_since(&mut last);
    assert!((900..=1010).contains(&steps), "{steps} for 1000 reports");

    thread::sleep(Duration::from_secs(2));
    let steps = steps_since(&mut last);
    assert!((400..=510).contains(&steps), "{steps} in 2 s of no reports");
}

#[test]
fn a_controller_that_is_slow_and_then_fails_never_holds_up_the_telemetry() {
    let _guard = one_at_a_time();
    let device = FakeDevice {
        write_takes: Duration::from_millis(300),
        unplugged_after: Some(2),
        ..FakeDevice::default()
    };
    let app = App::start_with_device(&device);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    app.wait_for("a loaded session", |seen| seen.counter.is_some());
    // Otherwise the resistance could ease all the way in during this write, and need only one more.
    wait_until(&device, "off", |device| device.effects() == [LOOSE]);
    let before = ace.drive();
    app.wait_for("the failure", |seen| !seen.controller_found);
    thread::sleep(Duration::from_secs(1));
    let written = u64::try_from(ace.pause() - before).unwrap();
    let pause = app.wait_for("the pause", |seen| seen.status == Some(PAUSED));

    let drive = pause.last().unwrap().drive;
    assert!(drive.longest_gap >= Duration::from_millis(300), "{drive:?}");
    let read = drive.physics_frames;
    assert!(read * 100 >= written * 98, "{read} of {written}");
    // The timer has taken over.
    assert!(pause.len() > 200, "{} steps", pause.len());
    assert!(pause.iter().all(|seen| !seen.controller_found));
    assert_eq!(device.reports().len(), 2);
}

#[test]
fn a_release_that_fails_when_ace_closes_is_tried_again() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    let app = App::start_with_device(&device);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_until(&device, "driving", |device| {
        device.effects().last() == Some(&BALANCED)
    });
    device.refusing.store(true, Relaxed);
    ace.kill();
    app.wait_for("ACE closed", |seen| !seen.ace_running && seen.state == Idle);
    thread::sleep(Duration::from_millis(100));
    device.refusing.store(false, Relaxed);
    wait_until(&device, "let go", |device| {
        device.reports().last() == Some(&RELEASE)
    });
}

#[test]
fn a_controller_replugged_mid_drive_gets_its_resistance_back() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    let app = App::start_with_device(&device);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    for _ in 0..2 {
        wait_until(&device, "driving", |device| {
            device.effects().last() == Some(&BALANCED)
        });
        app.wait_for("Driving with it", |seen| {
            seen.state == Driving && seen.controller_found
        });
        device.unplug();
        app.wait_for("it lost", |seen| !seen.controller_found);
        let before = device.reports().len();
        thread::sleep(Duration::from_millis(1500));

        device.plug_in();
        let gone = app.wait_for("it found", |seen| seen.controller_found);
        let (last, gone) = gone.split_last().unwrap();
        assert!(gone.iter().all(|seen| seen.state == Driving));
        assert_eq!(last.state, Driving);
        let frames = last.drive.physics_frames - gone[0].drive.physics_frames;
        // ACE writes about 500 in 1.5 s.
        assert!(frames > 400, "only {frames} physics frames");

        wait_until(&device, "driving again", |device| {
            let effects = &device.effects()[before..];
            effects.last() == Some(&BALANCED)
        });
        let effects = &device.effects()[before..];
        assert_eq!(effects[0], LOOSE, "it should ease in");
        for pair in effects.windows(2) {
            assert_ne!(pair[1], LOOSE);
        }
        assert!(effects.len() > 5, "it should ease in: {effects:?}");
    }
}

/// Sends input reports for as long as this takes.
fn press_for(device: &FakeDevice, time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        device.press(0, 0);
        thread::sleep(Duration::from_millis(4));
    }
}

#[test]
fn the_triggers_are_only_taken_back_while_ace_runs() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    let app = App::start_with_device(&device);
    app.wait_for("ACE closed", |seen| !seen.ace_running);
    device.written_by_another([0; 4]);
    press_for(&device, Duration::from_millis(300));
    assert!(device.reports().is_empty(), "taken back before ACE started");

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    press_for(&device, Duration::from_secs(2));
    assert_eq!(device.effects().last(), Some(&BALANCED));
    let settled = device.reports().len();
    press_for(&device, Duration::from_millis(500));
    assert_eq!(device.reports().len(), settled, "its own writes set it off");

    device.written_by_another([0; 4]);
    press_for(&device, Duration::from_millis(500));
    assert_eq!(device.reports().len(), settled + 1);
    assert_eq!(device.reports()[settled][1] & 0x0C, 0x0C, "both triggers");
    assert_eq!(device.effects()[settled], BALANCED);

    ace.kill();
    app.wait_for("ACE closed", |seen| !seen.ace_running && seen.state == Idle);
    wait_until(&device, "let go", |device| {
        device.reports().last() == Some(&RELEASE)
    });
    let written = device.reports().len();
    device.written_by_another([0; 4]);
    press_for(&device, Duration::from_millis(500));
    assert_eq!(device.reports().len(), written, "taken back afterwards");
}

#[test]
fn a_missing_controller_is_noticed_without_ace_and_never_written_to() {
    let _guard = one_at_a_time();
    let device = FakeDevice::default();
    device.unplug();
    let app = App::start_with_device(&device);
    for _ in 0..2 {
        app.wait_for("it missing", |seen| !seen.controller_found);
        device.plug_in();
        app.wait_for("it found", |seen| seen.controller_found);
        device.unplug();
    }
    assert!(device.reports().is_empty());
}
