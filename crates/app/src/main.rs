// Without this, Windows would open a terminal beside the window.
#![windows_subsystem = "windows"]

use std::env;
use std::ffi::OsString;
#[cfg(windows)]
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
#[cfg(windows)]
use std::io::Write;
#[cfg(windows)]
use std::ops::ControlFlow;
#[cfg(windows)]
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
#[cfg(windows)]
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(windows)]
use std::time::SystemTime;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::connection::Connection;
#[cfg(windows)]
use ace_dualsense_feedback::controller::pause_or_log;
use ace_dualsense_feedback::controller::{CloseOnDrop, Controller, Id, Ports};
use ace_dualsense_feedback::dualsense::UsbPorts;
#[cfg(windows)]
use ace_dualsense_feedback::live;
#[cfg(windows)]
use ace_dualsense_feedback::log;
use ace_dualsense_feedback::log::Log;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::player_settings::{self, LatestSettings, PlayerSettings};
use ace_dualsense_feedback::recorder::Recorder;
use ace_dualsense_feedback::recording::Recording;
use ace_dualsense_feedback::status::AppStatus;
use ace_dualsense_feedback::test_controller::TestPort;
use ace_dualsense_feedback::usb::{Device, Usb};
use ace_dualsense_feedback::watchdog::{self, Watchdog};
use ace_dualsense_feedback::window::{self, Closed, Remote};
#[cfg(windows)]
use ace_dualsense_feedback::{OnlyCopy, PcChange};
use feedback_core::{Capabilities, ControllerFrame, State, Status, TriggerPositions, Version};

const USAGE: &str = "\
Usage: ace-dualsense-feedback [--play <file> [--to capture|usb] [--speed 1|max]]

Without options, it reads live telemetry from ACE, which only works on Windows.

  --play <file>    Play a recording as if ACE were running
  --to capture     Send the controller frames to the capture connection (the default)
  --to usb         Send them to the first DualSense connected via USB (Windows only)
  --speed 1|max    Play in real time with the window (the default), or as fast as possible without";

enum Args {
    #[cfg(windows)]
    Live,
    Play {
        path: PathBuf,
        to: To,
        speed: Speed,
    },
}

/// Which connection to play into.
#[derive(Clone, Copy)]
enum To {
    Capture,
    Usb,
}

fn main() -> ExitCode {
    // Before anything else, because the watchdog mustn't join the app's terminal: closing that
    // would end them both.
    if let Some(result) = act_as_watchdog() {
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    #[cfg(windows)]
    ace_dualsense_feedback::print_in_terminal();
    let args = match parse(env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!("{problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match args {
        #[cfg(windows)]
        Args::Live => run_live(),
        Args::Play { path, to, speed } => {
            // Opened before the window, so that nothing flashes up for a file that can't be played.
            let recording = match Recording::open(&path) {
                Ok(recording) => recording,
                Err(error) => return cannot_play(&path, &error),
            };
            #[cfg(windows)]
            let only_copy = match to {
                To::Capture => None,
                To::Usb => match claim_only_copy() {
                    Ok(only_copy) => Some(only_copy),
                    Err(ending) => return ending,
                },
            };
            let (connection, close_on_drop) = match connect(to) {
                Ok(connected) => connected,
                Err(error) => {
                    eprintln!("Can't use --to usb: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let play = move |watcher: Option<&Watcher>| match play_recording(
                recording, speed, connection, watcher,
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => cannot_play(&path, &error),
            };
            match speed {
                Speed::Real => with_window(
                    move |watcher| play(Some(&watcher)),
                    close_on_drop,
                    #[cfg(windows)]
                    only_copy,
                ),
                Speed::Max => play(None),
            }
        }
    }
}

/// Does the watchdog's work, or its launcher's, if that's what this program was started for.
fn act_as_watchdog() -> Option<io::Result<()>> {
    let mut args = env::args_os().skip(1);
    match args.next()?.to_str()? {
        watchdog::OPTION => Some(watchdog::watch(io::stdin().lock(), ports())),
        watchdog::LAUNCH_OPTION => Some(watchdog::launch(&args.next()?)),
        _ => None,
    }
}

fn cannot_play(path: &Path, error: &io::Error) -> ExitCode {
    eprintln!("Can't play {}: {error}", path.display());
    ExitCode::FAILURE
}

/// The controller, or what a test has in place of it.
type AnyDevice = Box<dyn Device + Send>;

/// The computer's USB ports, or what a test has in place of them.
enum AnyPorts {
    Usb(UsbPorts),
    Test(TestPort),
}

impl Ports for AnyPorts {
    type Device = AnyDevice;

    fn connected(&mut self) -> io::Result<Vec<Id>> {
        match self {
            Self::Usb(ports) => ports.connected(),
            Self::Test(ports) => ports.connected(),
        }
    }

    fn open(&mut self, id: &Id) -> io::Result<AnyDevice> {
        Ok(match self {
            Self::Usb(ports) => Box::new(ports.open(id)?),
            Self::Test(ports) => Box::new(ports.open(id)?),
        })
    }
}

/// The file that stands in for the controller in the tests, so that they never touch a real one.
fn test_controller() -> Option<PathBuf> {
    env::var_os("ACE_FEEDBACK_TEST_CONTROLLER").map(PathBuf::from)
}

/// Where to find the controller.
fn ports() -> AnyPorts {
    match test_controller() {
        Some(path) => AnyPorts::Test(TestPort(path)),
        None => AnyPorts::Usb(UsbPorts::default()),
    }
}

/// Makes sure that no other copy of the app uses the controller. If one does, it opens its
/// window, and this one has to end with the code that this returns.
#[cfg(windows)]
fn claim_only_copy() -> Result<OnlyCopy, ExitCode> {
    // Tests with a controller each can run beside each other, and beside a player's copy.
    let scope = test_controller().map_or_else(String::new, |path| {
        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        format!(" in test {:x}", hasher.finish())
    });
    match OnlyCopy::claim(&scope) {
        Ok(Some(only_copy)) => Ok(only_copy),
        Ok(None) => {
            // Unlike `println!`, this doesn't panic if nothing can be printed.
            let _ = writeln!(
                io::stdout(),
                "The app is already running, so its window has opened instead"
            );
            Err(ExitCode::SUCCESS)
        }
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            tell_player(
                "The app is already running as an administrator or another user, so this copy \
                 can't open its window. Open it from the tray or taskbar instead.",
            );
            Err(ExitCode::FAILURE)
        }
        Err(error) => {
            tell_player(&format!(
                "The app can't tell whether it's already running, so it has to close: {error}"
            ));
            Err(ExitCode::FAILURE)
        }
    }
}

/// Finds the controller when it's needed, and has it released if the app dies. The app still works
/// without that.
fn controller(log: &Log) -> Controller<AnyDevice> {
    let controller = Controller::new(ports());
    match Watchdog::start() {
        Ok(watchdog) => controller.watch_with(watchdog),
        Err(error) => log.write_and_print(&format!(
            "The watchdog can't start, so a trigger could stay stiff if the app crashes: {error}"
        )),
    }
    controller
}

/// Closes the controller when Ctrl+C or closing the terminal ends the app.
#[cfg(windows)]
fn close_on_ctrl_c(controller: &Controller<AnyDevice>, log: &Log) -> io::Result<()> {
    let ended = CloseOnDrop::new(controller, log);
    ace_dualsense_feedback::before_terminal_ends_app(move || ended.close())
}

/// Lets go of the controller before Windows sleeps, shuts down or signs out. After waking, it can
/// be taken again.
#[cfg(windows)]
fn pause_with_pc(controller: &Controller<AnyDevice>, log: &Log) {
    let result = ace_dualsense_feedback::on_pc_change({
        let (controller, log) = (controller.clone(), log.clone());
        move |pc| match pc {
            PcChange::Stopping => pause_or_log(&controller, &log),
            PcChange::CarryingOn => controller.resume(),
        }
    });
    if let Err(error) = result {
        log.write_and_print(&format!(
            "Sleep and shutdown won't release the controller: {error}"
        ));
    }
}

/// The connection that a recording is played into.
enum PlaybackConnection {
    Capture(Capture),
    Usb(Usb<AnyDevice>),
}

impl Connection for PlaybackConnection {
    fn capabilities(&self) -> Capabilities {
        match self {
            Self::Capture(capture) => capture.capabilities(),
            Self::Usb(usb) => usb.capabilities(),
        }
    }

    fn trigger_positions(&mut self) -> io::Result<Option<TriggerPositions>> {
        match self {
            Self::Capture(capture) => capture.trigger_positions(),
            Self::Usb(usb) => usb.trigger_positions(),
        }
    }

    fn send(&mut self, at: Duration, frame: ControllerFrame) -> io::Result<()> {
        match self {
            Self::Capture(capture) => capture.send(at, frame),
            Self::Usb(usb) => usb.send(at, frame),
        }
    }
}

/// Opens the connection. The controller, if there is one, is released when the second value is
/// dropped, which most panics do too, when Ctrl+C or closing the terminal ends the app, and when
/// Windows sleeps or shuts down. The watchdog covers the rest.
fn connect(to: To) -> io::Result<(PlaybackConnection, Option<CloseOnDrop<AnyDevice>>)> {
    if let To::Capture = to {
        return Ok((PlaybackConnection::Capture(Capture::default()), None));
    }
    let log = Log::default();
    let controller = controller(&log);
    let close_on_drop = CloseOnDrop::new(&controller, &log);
    #[cfg(windows)]
    {
        close_on_ctrl_c(&controller, &log)?;
        pause_with_pc(&controller, &log);
    }
    let connection = PlaybackConnection::Usb(controller.take()?);
    Ok((connection, Some(close_on_drop)))
}

/// What follows the telemetry when there's a window.
struct Watcher {
    statuses: Sender<AppStatus>,
    recorder: Recorder,
    /// What the player has chosen in the window or the tray.
    settings: LatestSettings,
}

impl Watcher {
    fn show(&self, status: AppStatus) {
        // It fails once the window has closed or couldn't open, and then nobody is looking.
        let _ = self.statuses.send(status);
    }
}

/// The thread that follows the telemetry, so that the window can never delay it, and what the
/// window needs to show it.
struct Follower<T> {
    thread: JoinHandle<T>,
    statuses: Receiver<AppStatus>,
    recorder: Recorder,
    settings: PlayerSettings,
}

impl<T: Send + 'static> Follower<T> {
    fn start(follow: impl FnOnce(Watcher) -> T + Send + 'static) -> Self {
        let folder = player_settings::folder();
        let settings = PlayerSettings::load(&folder);
        let recorder = Recorder::new(folder);
        let (sender, statuses) = mpsc::channel();
        let watcher = Watcher {
            statuses: sender,
            recorder: recorder.clone(),
            settings: settings.latest(),
        };
        Self {
            thread: thread::spawn(move || follow(watcher)),
            statuses,
            recorder,
            settings,
        }
    }
}

/// Shows a recording's statuses in the window. The app ends when the player quits or `follow`
/// returns, once the controller has been released and any recording has been saved.
fn with_window(
    follow: impl FnOnce(Watcher) -> ExitCode + Send + 'static,
    close_on_drop: Option<CloseOnDrop<AnyDevice>>,
    #[cfg(windows)] only_copy: Option<OnlyCopy>,
) -> ExitCode {
    let Follower {
        thread,
        statuses,
        recorder,
        settings,
    } = Follower::start(follow);
    let on_open = |remote: Remote| {
        #[cfg(windows)]
        if let Some(only_copy) = &only_copy {
            only_copy.when_opened_again(move || remote.open());
        }
        #[cfg(not(windows))]
        drop(remote);
    };
    let closed = window::run(
        statuses,
        recorder.clone(),
        settings,
        Log::default(),
        on_open,
    );
    if let Err(error) = &closed {
        eprintln!("Carrying on without the window, because it can't open: {error}");
    }
    let ending = match closed {
        Ok(Closed::ByPlayer) => ExitCode::SUCCESS,
        // A panic has already been printed.
        Ok(Closed::StatusesEnded) | Err(_) => thread.join().unwrap_or(ExitCode::FAILURE),
    };
    // Saving can take a while. The trigger shouldn't stay stiff for that long, and the player can
    // open the app again.
    drop(close_on_drop);
    #[cfg(windows)]
    drop(only_copy);
    recorder.finish_saving();
    ending
}

/// Why live telemetry stopped without the player asking.
#[cfg(windows)]
enum Stopped {
    NoWindow(eframe::Error),
    Panicked,
}

/// Follows ACE until the player quits. A player who opened the app has no terminal, so anything
/// that ends it early is shown in a message box too.
#[cfg(windows)]
fn run_live() -> ExitCode {
    // Before the log, which belongs to the copy that's running.
    let only_copy = match claim_only_copy() {
        Ok(only_copy) => Arc::new(only_copy),
        Err(ending) => return ending,
    };
    let log = Log::start(&player_settings::folder(), SystemTime::now());
    let controller = controller(&log);
    if let Err(error) = close_on_ctrl_c(&controller, &log) {
        log.write_and_print(&format!("Ctrl+C won't release the controller: {error}"));
    }
    pause_with_pc(&controller, &log);
    log.log_panics({
        let close_on_drop = CloseOnDrop::new(&controller, &log);
        let only_copy = only_copy.clone();
        move || {
            close_on_drop.close();
            // The player can open the app again without closing the message box.
            only_copy.release();
            // The message box has its own thread, because the one that panicked may have been
            // handling Windows' messages, and the box would make it handle more.
            let _ = thread::spawn(say_it_panicked).join();
        }
    });
    let result = panic::catch_unwind({
        let (controller, log) = (controller.clone(), log.clone());
        AssertUnwindSafe(|| follow_with_window(controller, log, &only_copy))
    });
    // It may not have got that far, and the player can open the app again without closing the
    // message box.
    only_copy.release();
    let ending = match result.unwrap_or(Err(Stopped::Panicked)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Stopped::NoWindow(error)) => {
            let problem = format!("The app can't open its window, so it has to close: {error}");
            log.write(&problem);
            tell_player(&problem);
            ExitCode::FAILURE
        }
        Err(Stopped::Panicked) => {
            say_it_panicked();
            ExitCode::FAILURE
        }
    };
    log.finish();
    ending
}

#[cfg(windows)]
fn follow_with_window(
    controller: Controller<AnyDevice>,
    log: Log,
    only_copy: &OnlyCopy,
) -> Result<(), Stopped> {
    let close_on_drop = CloseOnDrop::new(&controller, &log);
    let Follower {
        thread,
        statuses,
        recorder,
        settings,
    } = Follower::start({
        let log = log.clone();
        move |watcher| follow_ace(&watcher, controller, log)
    });
    let test_window = test_window();
    if test_window.is_some() {
        only_copy.when_opened_again(|| {
            println!("Opening the window");
            true
        });
    }
    let closed = match test_window.as_deref() {
        Some("broken") => Err(eframe::Error::AppCreation("broken for a test".into())),
        Some("quits") => {
            let _ = io::stdin().read_line(&mut String::new());
            Ok(Closed::ByPlayer)
        }
        Some(_) => Ok(Closed::StatusesEnded),
        None => window::run(statuses, recorder.clone(), settings, log, |remote| {
            only_copy.when_opened_again(move || remote.open());
        }),
    };
    let result = match closed {
        Ok(Closed::ByPlayer) => Ok(()),
        Ok(Closed::StatusesEnded) => thread.join().map_err(|_| Stopped::Panicked),
        Err(error) => Err(Stopped::NoWindow(error)),
    };
    // Saving can take a while. The triggers shouldn't stay stiff for that long, and the player can
    // open the app again.
    drop(close_on_drop);
    only_copy.release();
    recorder.finish_saving();
    result
}

/// What the tests have in place of the window: `none`, one that's `broken`, or one that `quits` when
/// it gets a line of input. Some computers can't open the real one, and nobody is there to close a
/// message box.
#[cfg(windows)]
fn test_window() -> Option<String> {
    env::var("ACE_FEEDBACK_TEST_WINDOW").ok()
}

#[cfg(windows)]
fn say_it_panicked() {
    tell_player(&format!(
        "Something went wrong in the app, so it has stopped. The details should be in \
         {}, which you can attach to a problem report.",
        log::SHOWN_PATH
    ));
}

/// Prints a problem, and shows it in a message box.
#[cfg(windows)]
fn tell_player(problem: &str) {
    // Unlike `eprintln!`, this doesn't panic if nothing can be printed.
    let _ = writeln!(io::stderr(), "{problem}");
    if test_window().is_none() {
        ace_dualsense_feedback::show_message(problem);
    }
}

fn parse(args: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mut args = args.peekable();
    #[cfg(windows)]
    if args.peek().is_none() {
        return Ok(Args::Live);
    }
    let mut play = None;
    let mut to = To::Capture;
    let mut speed = Speed::Real;
    while let Some(flag) = args.next() {
        let flag = flag.to_string_lossy();
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match &*flag {
            "--play" => play = Some(PathBuf::from(value()?)),
            "--to" => {
                to = match value()?.to_str() {
                    Some("capture") => To::Capture,
                    Some("usb") => To::Usb,
                    _ => return Err("--to can only be capture or usb".into()),
                }
            }
            "--speed" => {
                speed = match value()?.to_str() {
                    Some("1") => Speed::Real,
                    Some("max") => Speed::Max,
                    _ => return Err("--speed can only be 1 or max".into()),
                }
            }
            _ => return Err(format!("Unknown option: {flag}")),
        }
    }
    let path = play.ok_or("--play is missing")?;
    Ok(Args::Play { path, to, speed })
}

fn play_recording(
    recording: Recording,
    speed: Speed,
    mut connection: PlaybackConnection,
    watcher: Option<&Watcher>,
) -> io::Result<()> {
    let mut report = Report::default();
    let recorder = watcher.map(|watcher| &watcher.recorder);
    // Without a window, it's the same for every developer.
    let settings = watcher.map_or_else(LatestSettings::default, |watcher| watcher.settings.clone());
    let played = play(
        recording,
        speed,
        &mut connection,
        &settings,
        recorder,
        |at, status| {
            report.status(at, status);
            if let Some(watcher) = watcher {
                watcher.show(status.into());
            }
        },
    )?;
    let end = seconds(played.lasted);
    match connection {
        PlaybackConnection::Capture(capture) => {
            println!("{end}  End, {} frames captured", capture.frames.len())
        }
        PlaybackConnection::Usb(_) => println!("{end}  End"),
    }
    if played.ending == Ending::CutOff {
        eprintln!(
            "The recording is cut off at {}, so the drive ended early",
            end.trim()
        );
    }
    Ok(())
}

/// Prints and logs each change of state, and each problem with the telemetry when it's first seen.
#[derive(Default)]
struct Report {
    log: Log,
    /// The state last printed.
    state: Option<State>,
    /// Whether the telemetry was unrecognised at the last step.
    unrecognised: bool,
    /// Each untested version is only mentioned once, even if ACE restarts.
    warned: Vec<Version>,
}

impl Report {
    fn say(&self, line: &str) {
        self.log.write(line);
        println!("{line}");
    }

    fn status(&mut self, at: Duration, status: Status) {
        let at = seconds(at);
        if self.state.replace(status.state) != Some(status.state) {
            self.say(&format!("{at}  {:?}", status.state));
        }
        if let Some(reason) = status.unrecognised
            && !self.unrecognised
        {
            self.say(&format!(
                "{at}  Unrecognised telemetry: {reason}. Idle until ACE restarts"
            ));
        }
        self.unrecognised = status.unrecognised.is_some();
        if let Some(version) = status.untested_version
            && !self.warned.contains(&version)
        {
            self.say(&format!(
                "{at}  Untested ACE version {version}: \
                 if the feedback feels wrong, please report it"
            ));
            self.warned.push(version);
        }
    }
}

/// Prints and logs each change of status, and how well the loop kept time after each drive. Runs
/// until the app ends.
#[cfg(windows)]
fn follow_ace(watcher: &Watcher, controller: Controller<AnyDevice>, log: Log) {
    // A panic here releases the controller at once, however long the window takes to close.
    let _close_on_drop = CloseOnDrop::new(&controller, &log);
    println!("Reading live telemetry from ACE. Quit the app to stop.");
    let mut report = Report {
        log,
        ..Report::default()
    };
    let mut sent = None;
    live::run(&watcher.recorder, &watcher.settings, &controller, |step| {
        let was = report.state;
        report.status(step.at, step.status.core);
        if sent.replace(step.status) != Some(step.status) {
            watcher.show(step.status);
        }
        for news in &step.news {
            report.say(&format!("{}  {news}", seconds(step.at)));
        }
        if step.status.core.state == State::Idle && was.is_some_and(|was| was != State::Idle) {
            let drive = step.drive;
            report.say(&format!(
                "Drive lasted {:.1} s: {} steps, longest gap {:.1} ms, {} late, \
                 {} physics frames read",
                drive.lasted.as_secs_f64(),
                drive.steps,
                drive.longest_gap.as_secs_f64() * 1000.0,
                drive.late,
                drive.physics_frames
            ));
        }
        ControlFlow::Continue(())
    });
}

fn seconds(time: Duration) -> String {
    format!("{:8.3} s", time.as_secs_f64())
}
