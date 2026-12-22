//! Panics in the log. What logs them covers the whole program, so nothing else can run in here.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::SystemTime;

use ace_dualsense_feedback::log::Log;

fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("panics-{name}"))
}

/// Runs one of the ignored tests below in a process of its own, and returns its log.
fn log_of(test: &str) -> String {
    let folder = folder(test);
    let _ = fs::remove_dir_all(&folder);
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--ignored", "--nocapture"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    // It's still printed as well.
    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(printed.contains("Jo Smith"), "{printed}");
    fs::read_to_string(folder.join("log.txt")).unwrap()
}

#[test]
fn a_panic_on_any_thread_is_logged_without_the_players_paths() {
    let log = log_of("panics_on_a_thread");
    let line = log.lines().nth(1).unwrap();
    assert!(
        line.starts_with("Panic in thread telemetry at panics.rs:"),
        "{log}"
    );
    assert!(line.ends_with(": Can't read <path>: not found"), "{log}");
    assert!(!log.contains("about to end"), "{log}");
}

/// Windows calls some of the app's functions, and a panic can't pass through Windows.
#[test]
fn a_panic_that_ends_the_app_at_once_says_so_first() {
    let log = log_of("panics_where_it_cannot_unwind");
    assert!(log.contains(": Can't read <path>: not found\n"), "{log}");
    assert!(log.ends_with("\nabout to end\n"), "{log}");
}

fn log_panics(name: &str) {
    let log = Log::start(&folder(name), SystemTime::now());
    log.log_panics({
        let log = log.clone();
        move || {
            log.write("about to end");
            log.finish();
        }
    });
}

fn fail() {
    panic!(r"Can't read C:\Users\Jo Smith\x: not found");
}

#[test]
#[ignore = "another test runs it"]
fn panics_on_a_thread() {
    log_panics("panics_on_a_thread");
    let thread = thread::Builder::new().name("telemetry".into()).spawn(fail);
    thread.unwrap().join().unwrap();
}

#[test]
#[ignore = "another test runs it"]
fn panics_where_it_cannot_unwind() {
    extern "C" fn called_by_windows() {
        fail();
    }
    log_panics("panics_where_it_cannot_unwind");
    called_by_windows();
}
