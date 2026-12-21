use std::env;
use std::ffi::OsString;
use std::io;
#[cfg(windows)]
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use ace_dualsense_feedback::app_settings::{self, AppSettings};
use ace_dualsense_feedback::capture::Capture;
#[cfg(windows)]
use ace_dualsense_feedback::live;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::recorder::Recorder;
use ace_dualsense_feedback::recording::Recording;
use ace_dualsense_feedback::window::{self, Closed};
use feedback_core::{State, Status, Version};

const USAGE: &str = "\
Usage: ace-dualsense-feedback [--play <file> [--to capture] [--speed 1|max]]

Without options, it reads live telemetry from ACE, which only works on Windows.

  --play <file>    Play a recording as if ACE were running
  --to capture     Send the controller frames to the capture connection (the default)
  --speed 1|max    Play in real time with the window (the default), or as fast as possible without";

enum Args {
    #[cfg(windows)]
    Live,
    Play {
        path: PathBuf,
        speed: Speed,
    },
}

fn main() -> ExitCode {
    let args = match parse(env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!("{problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match args {
        #[cfg(windows)]
        Args::Live => with_window(|watcher| {
            follow_ace(&watcher);
            ExitCode::SUCCESS
        }),
        Args::Play { path, speed } => {
            // Opened before the window, so that nothing flashes up for a file that can't be played.
            let recording = match Recording::open(&path) {
                Ok(recording) => recording,
                Err(error) => return cannot_play(&path, &error),
            };
            let play =
                move |watcher: Option<&Watcher>| match play_recording(recording, speed, watcher) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => cannot_play(&path, &error),
                };
            match speed {
                Speed::Real => with_window(move |watcher| play(Some(&watcher))),
                Speed::Max => play(None),
            }
        }
    }
}

fn cannot_play(path: &Path, error: &io::Error) -> ExitCode {
    eprintln!("Can't play {}: {error}", path.display());
    ExitCode::FAILURE
}

/// What follows the telemetry when there's a window.
struct Watcher {
    statuses: Sender<Status>,
    recorder: Recorder,
}

impl Watcher {
    fn show(&self, status: Status) {
        // It fails once the window has closed or couldn't open, and then nobody is looking.
        let _ = self.statuses.send(status);
    }
}

/// Runs the telemetry on its own thread, so that the window can never delay it, and shows the
/// statuses it sends. The app ends when the player quits or `follow` returns, once any recording
/// has been saved.
fn with_window(follow: impl FnOnce(Watcher) -> ExitCode + Send + 'static) -> ExitCode {
    let folder = app_settings::folder();
    let settings = AppSettings::load(&folder);
    let recorder = Recorder::new(folder);
    let (sender, statuses) = mpsc::channel();
    let watcher = Watcher {
        statuses: sender,
        recorder: recorder.clone(),
    };
    let follower = thread::spawn(move || follow(watcher));
    let closed = window::run(statuses, recorder.clone(), settings);
    if let Err(error) = &closed {
        eprintln!("Carrying on without the window, because it can't open: {error}");
    }
    let ending = match closed {
        Ok(Closed::ByPlayer) => ExitCode::SUCCESS,
        // A panic has already been printed.
        Ok(Closed::StatusesEnded) | Err(_) => follower.join().unwrap_or(ExitCode::FAILURE),
    };
    recorder.finish_saving();
    ending
}

fn parse(args: impl Iterator<Item = OsString>) -> Result<Args, String> {
    let mut args = args.peekable();
    #[cfg(windows)]
    if args.peek().is_none() {
        return Ok(Args::Live);
    }
    let mut play = None;
    let mut speed = Speed::Real;
    while let Some(flag) = args.next() {
        let flag = flag.to_string_lossy();
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match &*flag {
            "--play" => play = Some(PathBuf::from(value()?)),
            "--to" => match value()?.to_str() {
                Some("capture") => {}
                _ => return Err("--to can only be capture so far".into()),
            },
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
    Ok(Args::Play { path, speed })
}

fn play_recording(recording: Recording, speed: Speed, watcher: Option<&Watcher>) -> io::Result<()> {
    let mut capture = Capture::default();
    let mut report = Report::default();
    let recorder = watcher.map(|watcher| &watcher.recorder);
    let ending = play(recording, speed, &mut capture, recorder, |at, status| {
        report.status(at, status);
        if let Some(watcher) = watcher {
            watcher.show(status);
        }
    })?;
    let end = capture.frames.last().map_or(Duration::ZERO, |(at, _)| *at);
    println!(
        "{}  End, {} frames captured",
        seconds(end),
        capture.frames.len()
    );
    if ending == Ending::CutOff {
        eprintln!(
            "The recording is cut off at {}, so the drive ended early",
            seconds(end).trim()
        );
    }
    Ok(())
}

/// Prints each change of state, and each problem with the telemetry when it's first seen.
#[derive(Default)]
struct Report {
    /// The state last printed.
    state: Option<State>,
    /// Whether the telemetry was unrecognised at the last step.
    unrecognised: bool,
    /// Each untested version is only mentioned once, even if ACE restarts.
    warned: Vec<Version>,
}

impl Report {
    fn status(&mut self, at: Duration, status: Status) {
        let at = seconds(at);
        if self.state.replace(status.state) != Some(status.state) {
            println!("{at}  {:?}", status.state);
        }
        if let Some(reason) = status.unrecognised
            && !self.unrecognised
        {
            println!("{at}  Unrecognised telemetry: {reason}. Idle until ACE restarts");
        }
        self.unrecognised = status.unrecognised.is_some();
        if let Some(version) = status.untested_version
            && !self.warned.contains(&version)
        {
            println!(
                "{at}  Untested ACE version {version}: \
                 if the feedback feels wrong, please report it"
            );
            self.warned.push(version);
        }
    }
}

/// Prints each change of status, and how well the loop kept time after each drive. Runs until the
/// app ends.
#[cfg(windows)]
fn follow_ace(watcher: &Watcher) {
    println!("Reading live telemetry from ACE. Quit from the tray icon or press Ctrl+C to stop.");
    let mut report = Report::default();
    let mut sent = None;
    live::run(&watcher.recorder, |step| {
        let was = report.state;
        report.status(step.at, step.status);
        if sent.replace(step.status) != Some(step.status) {
            watcher.show(step.status);
        }
        if step.status.state == State::Idle && was.is_some_and(|was| was != State::Idle) {
            let drive = step.drive;
            println!(
                "Drive lasted {:.1} s: {} steps, longest gap {:.1} ms, {} late, \
                 {} physics frames read",
                drive.lasted.as_secs_f64(),
                drive.steps,
                drive.longest_gap.as_secs_f64() * 1000.0,
                drive.late,
                drive.physics_frames
            );
        }
        ControlFlow::Continue(())
    });
}

fn seconds(time: Duration) -> String {
    format!("{:8.3} s", time.as_secs_f64())
}
