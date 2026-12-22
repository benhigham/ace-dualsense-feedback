//! The log file that live runs write. The app itself only writes it on Windows.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use ace_dualsense_feedback::log::Log;

/// A folder that doesn't exist yet.
fn new_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("log-{name}"));
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap()
}

#[test]
fn each_run_starts_with_the_version_and_the_time_in_utc() {
    let folder = new_folder("start");
    // 29 February 2028, then the last second of 2026.
    for started in [1_835_438_706, 1_798_761_599] {
        let log = Log::start(&folder, at(started));
        log.write("   0.000 s  Idle");
        log.finish();
    }
    assert_eq!(
        read(&folder, "log.txt").lines().collect::<Vec<_>>(),
        [
            "ACE DualSense Feedback 0.1.0, started 2028-02-29 12:05:06 UTC",
            "   0.000 s  Idle",
            "ACE DualSense Feedback 0.1.0, started 2026-12-31 23:59:59 UTC",
            "   0.000 s  Idle",
        ]
    );
}

const MB: u64 = 1_000_000;

/// Checks that nothing but the log and one older file is there, and that neither is too big.
fn assert_within_limit(folder: &Path) {
    let mut names = Vec::new();
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap();
        assert!(file.metadata().unwrap().len() <= MB, "{file:?}");
        names.push(file.file_name().into_string().unwrap());
    }
    names.sort();
    assert_eq!(names, ["log-old.txt", "log.txt"]);
}

#[test]
fn one_long_run_stays_within_the_limit() {
    let folder = new_folder("long-run");
    let log = Log::start(&folder, at(0));
    let filler = "x".repeat(10_000);
    for number in 0..350 {
        log.write(&format!("{number} {filler}"));
        if number % 100 == 0 {
            log.finish();
        }
    }
    log.write("the last line");
    log.finish();
    assert_within_limit(&folder);
    let [older, newer] = ["log-old.txt", "log.txt"].map(|name| read(&folder, name));
    // Otherwise a long run would lose its version once the limit has been reached twice.
    for text in [&older, &newer] {
        assert!(text.starts_with("ACE DualSense Feedback 0.1.0, started 1970-01-01"));
    }
    assert!(newer.ends_with("\nthe last line\n"));
    let number = |line: &str| line.split_once(' ').unwrap().0.parse::<u32>().unwrap();
    assert_eq!(
        number(older.lines().last().unwrap()) + 1,
        number(newer.lines().nth(1).unwrap()),
        "nothing is lost in between"
    );
}

#[test]
fn many_runs_stay_within_the_limit() {
    let folder = new_folder("many-runs");
    for _ in 0..25 {
        let log = Log::start(&folder, at(0));
        for _ in 0..10 {
            log.write(&"x".repeat(9_990));
        }
        log.finish();
    }
    assert_within_limit(&folder);
}

#[test]
fn one_enormous_line_stays_within_the_limit() {
    let folder = new_folder("long-line");
    let log = Log::start(&folder, at(0));
    log.write(&"é".repeat(2_000_000));
    log.finish();
    let text = read(&folder, "log.txt");
    assert!(text.len() < 20_000);
    assert!(text.contains("éé"));
}

/// A folder in the older file's place stops the log from being renamed.
#[test]
fn stays_within_the_limit_even_if_the_older_file_cannot_be_replaced() {
    let folder = new_folder("no-rename");
    fs::create_dir_all(folder.join("log-old.txt/in the way")).unwrap();
    let log = Log::start(&folder, at(0));
    for _ in 0..150 {
        log.write(&"x".repeat(9_990));
    }
    log.write("the last line");
    log.finish();
    let text = read(&folder, "log.txt");
    assert!(text.len() as u64 <= MB);
    assert!(text.ends_with("the last line\n"));
}

#[test]
fn a_log_that_cannot_be_written_does_no_harm() {
    let folder = new_folder("unwritable");
    fs::create_dir_all(folder.join("log.txt")).unwrap();
    fs::write(folder.join("file"), "").unwrap();
    for folder in [folder.clone(), folder.join("file")] {
        let log = Log::start(&folder, at(0));
        log.write("   0.000 s  Idle");
        log.finish();
    }
    assert!(folder.join("log.txt").is_dir());
}

/// They can have the player's Windows username in them.
#[test]
fn paths_are_left_out() {
    let folder = new_folder("paths");
    let log = Log::start(&folder, at(0));
    for line in [
        r"Can't open C:\Users\Jo Smith\AppData\x.json: Access is denied",
        r#"called `Result::unwrap()` on an `Err` value: "D:\\Users\\Jo Smith\\x" (os error 5)"#,
        r"C:/Users/Jo Smith/x.dll",
        r"\\?\C:\Users\Jo Smith\x",
        r"\\?\UNC\server\Jo Smith\x",
        r"\\server\Jo Smith\x",
        r"\Users\Jo Smith\x",
        r"file:///C:/Users/Jo Smith/x",
        "See https://example.com/help: 1/2 done at 12:30",
    ] {
        log.write(line);
    }
    log.finish();
    let text = read(&folder, "log.txt");
    assert!(!text.contains("Jo") && !text.contains("Smith"), "{text}");
    for kept in [
        "\nCan't open <path>: Access is denied\n",
        "\ncalled `Result::unwrap()` on an `Err` value: \"<path>\" (os error 5)\n",
        "\nSee https://example.com/help: 1/2 done at 12:30\n",
    ] {
        assert!(text.contains(kept), "{text}");
    }
}
