//! The app run from the command line, as a developer would.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{self, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::usb::{RELEASE, Report};

use crate::made_up::{self, MadeUp};

/// On Linux it has no display, so no window opens during the tests.
fn app(args: &[&str]) -> Output {
    app_with_data(
        &Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-data"),
        args,
    )
}

/// The app, with this folder in place of the one that has the player's settings and log in it.
fn app_with_data(folder: &Path, args: &[&str]) -> Output {
    command(folder, args).output().unwrap()
}

fn command(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ace-dualsense-feedback"));
    command
        .args(args)
        .env("APPDATA", folder)
        .env("XDG_DATA_HOME", folder)
        .env("ACE_FEEDBACK_TEST_CONTROLLER", folder.join("controller"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET");
    command
}

fn play(path: &Path, speed: &str) -> Output {
    app(&[
        "--play",
        path.to_str().unwrap(),
        "--to",
        "capture",
        "--speed",
        speed,
    ])
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn prints_each_state_change_with_its_time() {
    let path = MadeUp::new()
        .status(1, 2)
        .counter_runs(6, 1500)
        .status(1500, 3)
        .save("cli-changes");
    let output = play(&path, "max");
    assert!(output.status.success());
    assert_eq!(text(&output.stderr), "");
    let lines: Vec<_> = text(&output.stdout).lines().collect();
    assert_eq!(
        lines[..4],
        [
            "   0.000 s  Idle",
            "   0.004 s  Resuming",
            "   0.008 s  Driving",
            "   1.500 s  Idle"
        ]
    );
}

#[test]
fn speed_1_plays_in_real_time_and_max_does_not_wait() {
    let path = MadeUp::new().status(1, 2).status(1000, 3).save("cli-speed");
    let time = |speed| {
        let started = Instant::now();
        assert!(play(&path, speed).status.success());
        started.elapsed()
    };
    assert!(time("1") >= Duration::from_secs(1));
    assert!(time("max") < Duration::from_secs(1));
}

#[test]
#[cfg(target_os = "linux")]
fn plays_on_without_a_window_when_there_is_no_display() {
    let path = MadeUp::new().status(1, 2).status(20, 3).save("cli-window");
    let output = play(&path, "1");
    assert!(output.status.success());
    assert!(text(&output.stdout).contains("End, "), "{output:?}");
    assert!(
        text(&output.stderr).contains("Carrying on without the window"),
        "{output:?}"
    );
}

#[test]
fn says_why_it_cannot_play_to_a_controller() {
    let path = MadeUp::new().status(1, 3).save("cli-usb");
    let args = ["--play", path.to_str().unwrap(), "--to", "usb"];
    let output = app(&[&args[..], &["--speed", "max"]].concat());
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("Can't use --to usb"),
        "{output:?}"
    );
}

#[test]
fn playing_to_a_controller_ends_by_releasing_it() {
    let path = (MadeUp::new().status(1, 2).counter_runs(6, 600)).save("cli-usb-release");
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-usb-data");
    fs::create_dir_all(&data).unwrap();
    let controller = data.join("controller");
    for speed in ["1", "max"] {
        fs::write(&controller, []).unwrap();
        let args = ["--play", path.to_str().unwrap(), "--to", "usb"];
        let output = app_with_data(&data, &[&args[..], &["--speed", speed]].concat());
        assert!(output.status.success(), "{output:?}");
        let written = fs::read(&controller).unwrap();
        let reports: &[Report] = written.as_chunks().0;
        let (last, others) = reports.split_last().unwrap();
        assert_eq!(*last, RELEASE);
        assert_eq!(others.last().unwrap()[22], 0x21, "it had resistance");
    }
}

/// The reports that a controller has got.
fn reports(controller: &Path) -> Vec<Report> {
    fs::read(controller).unwrap().as_chunks().0.to_vec()
}

fn wait_until(what: &str, within: Duration, mut happened: impl FnMut() -> bool) {
    let started = Instant::now();
    while !happened() {
        assert!(started.elapsed() < within, "not {what} within {within:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn killing_the_app_while_it_plays_to_a_controller_releases_it() {
    let path = (MadeUp::new().status(1, 2).counter_runs(6, 10_000)).save("cli-usb-kill");
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-usb-kill-data");
    fs::create_dir_all(&data).unwrap();
    let controller = data.join("controller");
    fs::write(&controller, []).unwrap();
    let args = ["--play", path.to_str().unwrap(), "--to", "usb"];
    let mut process = (command(&data, &args).stdout(Stdio::null()))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("resisting", Duration::from_secs(5), || {
        (reports(&controller).last()).is_some_and(|report| report[22] == 0x21)
    });
    process.kill().unwrap();
    wait_until("released", Duration::from_secs(1), || {
        reports(&controller).last() == Some(&RELEASE)
    });
    process.wait().unwrap();
}

/// The app's process ID could go to another program once it has ended. This test's own process
/// stands in for one, because it's still running when the watchdog has to act.
#[test]
fn the_watchdog_does_not_wait_for_whatever_has_the_apps_process_id_now() {
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-watchdog-data");
    fs::create_dir_all(&data).unwrap();
    let controller = data.join("controller");
    // What the app last said, and how many reports the controller should get.
    for (said, expected) in [(&b"test\0"[..], 1), (b"test\0\0", 0), (b"", 0), (b"tes", 0)] {
        fs::write(&controller, []).unwrap();
        let mut watchdog = command(&data, &["--watchdog", &process::id().to_string()])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut app = watchdog.stdin.take().unwrap();
        app.write_all(said).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(
            watchdog.try_wait().unwrap().is_none(),
            "ended before the app"
        );
        assert_eq!(
            reports(&controller).len(),
            0,
            "written before the app ended"
        );
        drop(app);
        wait_until("ended", Duration::from_secs(5), || {
            watchdog.try_wait().unwrap().is_some()
        });
        assert_eq!(reports(&controller), vec![RELEASE; expected], "{said:?}");
    }
}

#[test]
fn says_when_a_recording_is_cut_off() {
    let bytes = made_up::gzip(&MadeUp::new().status(1, 2).status(9, 3).uncompressed());
    let path = made_up::save("cli-cut", &bytes[..bytes.len() - 1]);
    let output = play(&path, "max");
    assert!(output.status.success());
    assert!(text(&output.stdout).contains("Resuming"));
    assert!(
        text(&output.stderr).contains("cut off at 0.012 s"),
        "{output:?}"
    );
}

#[test]
fn says_when_a_file_is_not_a_recording() {
    let text_file = made_up::save("cli-text", b"Not a recording, just a note to myself.");
    let empty = made_up::save("cli-empty", b"");
    let other_gzip = made_up::save("cli-gzip", &made_up::gzip(b"Some other compressed file."));
    for path in [text_file, empty, other_gzip] {
        let output = play(&path, "max");
        assert!(!output.status.success());
        assert!(
            text(&output.stderr).contains("isn't an ACE recording"),
            "{output:?}"
        );
        assert!(
            text(&output.stderr).contains(path.to_str().unwrap()),
            "{output:?}"
        );
    }
}

#[test]
fn says_when_a_file_cannot_be_read() {
    let output = play(Path::new("no-such-file.acetrec"), "max");
    assert!(!output.status.success());
    assert!(
        text(&output.stderr).contains("no-such-file.acetrec"),
        "{output:?}"
    );
}

#[test]
fn explains_itself_when_the_arguments_are_wrong() {
    let mut bad: Vec<&[&str]> = vec![
        &["--play"],
        &["--to", "capture"],
        &["--play", "x", "--to", "dsx"],
        &["--play", "x", "--speed", "2"],
        &["--wat"],
    ];
    // On Windows, this reads live telemetry.
    if !cfg!(windows) {
        bad.push(&[]);
    }
    for args in bad {
        let output = app(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(text(&output.stderr).contains("--play <file>"), "{args:?}");
        // It's only for the app itself.
        assert!(!text(&output.stderr).contains("--watchdog"), "{args:?}");
    }
}

#[test]
fn says_when_a_recording_is_cut_off_before_the_drive_starts() {
    let whole = MadeUp::new().uncompressed();
    for kept in [8, 10, 20] {
        let path = made_up::save("cli-header", &made_up::gzip(&whole[..kept]));
        let output = play(&path, "max");
        assert!(!output.status.success());
        assert!(
            text(&output.stderr).contains("cut off before the drive starts"),
            "{output:?}"
        );
    }
}

#[test]
fn warns_once_about_each_untested_ace_version_and_keeps_running() {
    let path = MadeUp::new()
        .versions(0, "1.0", "0.11")
        .status(1, 2)
        .counter_runs(6, 500)
        .event(500, "game process exited")
        .event(600, "game process started or found")
        .versions(600, "1.0", "0.11")
        .status(601, 2)
        .counter_runs(606, 1000)
        .versions(1000, "1.0", "0.12")
        .counter_runs(1000, 1500)
        .save("cli-untested");
    let output = play(&path, "max");
    assert!(output.status.success());
    let warnings: Vec<_> = text(&output.stdout)
        .lines()
        .filter(|line| line.contains("Untested"))
        .collect();
    assert_eq!(
        warnings,
        [
            "   0.000 s  Untested ACE version 0.11: if the feedback feels wrong, please report it",
            "   1.000 s  Untested ACE version 0.12: if the feedback feels wrong, please report it",
        ]
    );
    assert!(text(&output.stdout).contains("Driving"));
}

#[test]
fn says_why_the_telemetry_was_not_recognised() {
    let path = MadeUp::new()
        .versions(0, "2.0", "0.12")
        .status(1, 2)
        .counter_runs(6, 500)
        .save("cli-unrecognised");
    let output = play(&path, "max");
    assert!(output.status.success());
    let lines: Vec<_> = text(&output.stdout).lines().collect();
    assert_eq!(
        lines[..3],
        [
            "   0.000 s  Idle",
            "   0.000 s  Unrecognised telemetry: ACE's telemetry format is 2.0, not 1.0. \
             Idle until ACE restarts",
            "   0.000 s  Untested ACE version 0.12: if the feedback feels wrong, please report it",
        ]
    );
    assert!(!text(&output.stdout).contains("Driving"));
}

#[test]
fn playing_a_recording_leaves_the_log_alone() {
    let path = MadeUp::new().status(1, 2).status(20, 3).save("cli-log");
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli-log-data");
    let _ = fs::remove_dir_all(&data);
    let folder = data.join("ACE DualSense Feedback");
    let play_both = || {
        for speed in ["1", "max"] {
            let args = ["--play", path.to_str().unwrap(), "--speed", speed];
            assert!(app_with_data(&data, &args).status.success());
        }
    };
    play_both();
    assert!(!folder.join("log.txt").exists());

    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("log.txt"), "from a live run").unwrap();
    play_both();
    let log = fs::read_to_string(folder.join("log.txt")).unwrap();
    assert_eq!(log, "from a live run");
}
