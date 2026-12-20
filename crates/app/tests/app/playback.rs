//! Made-up recordings in, state changes and captured frames out.

use std::path::Path;
use std::time::Duration;

use crate::made_up::{self, MadeUp};
use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::recording::Recording;
use feedback_core::State::{self, Driving, Idle};

/// Plays a recording at full speed. Returns the state changes, in milliseconds, and the frames.
fn play_all(path: &Path) -> (Vec<(u128, State)>, Capture, Ending) {
    let mut changes = Vec::new();
    let mut capture = Capture::default();
    let recording = Recording::open(path).unwrap();
    let ending = play(recording, Speed::Max, &mut capture, |at, status| {
        changes.push((at.as_millis(), status.state));
    })
    .unwrap();
    (changes, capture, ending)
}

fn changes(recording: MadeUp, name: &str) -> Vec<(u128, State)> {
    play_all(&recording.save(name)).0
}

#[test]
fn steps_every_4_ms_until_the_recording_ends() {
    let path = MadeUp::new().status(1, 2).status(10, 2).save("steps");
    let (_, capture, ending) = play_all(&path);
    let times: Vec<_> = capture.frames.iter().map(|(at, _)| *at).collect();
    assert_eq!(times, [0, 4, 8, 12].map(Duration::from_millis));
    assert_eq!(ending, Ending::Complete);
}

#[test]
fn each_step_sees_only_the_latest_pages() {
    let recording = MadeUp::new()
        .status(3, 2)
        .status(13, 0)
        .status(15, 2)
        .status(17, 3);
    assert_eq!(
        changes(recording, "latest"),
        [(0, Idle), (4, Driving), (20, Idle)]
    );
}

#[test]
fn half_written_pages_are_never_used() {
    let recording = MadeUp::new()
        .half_written_status(1, 2)
        .status(9, 2)
        .half_written_status(17, 3)
        .status(25, 3);
    assert_eq!(
        changes(recording, "half-written"),
        [(0, Idle), (12, Driving), (28, Idle)]
    );
}

#[test]
fn idle_once_ace_exits_though_its_last_page_says_live() {
    let recording = MadeUp::new()
        .status(1, 2)
        .event(9, "game process exited")
        .status(20, 2);
    assert_eq!(
        changes(recording, "exit"),
        [(0, Idle), (4, Driving), (12, Idle)]
    );
}

#[test]
fn a_closed_page_is_gone_until_it_is_read_again() {
    let recording = MadeUp::new()
        .status(1, 2)
        .event(9, r"Local\acevo_pmf_graphics closed by recorder")
        .event(17, r"Local\acevo_pmf_graphics opened, size 8192")
        .status(21, 2);
    assert_eq!(
        changes(recording, "closed"),
        [(0, Idle), (4, Driving), (12, Idle), (24, Driving)]
    );
}

#[test]
fn a_recording_cut_off_anywhere_plays_up_to_the_cut() {
    let bytes = made_up::gzip(&MadeUp::new().status(1, 2).status(9, 3).uncompressed());
    for lost in [1, 8, 20] {
        let path = made_up::save("cut-file", &bytes[..bytes.len() - lost]);
        let (changes, _, ending) = play_all(&path);
        assert_eq!(ending, Ending::CutOff, "{lost} bytes lost");
        assert_eq!(changes[..2], [(0, Idle), (4, Driving)], "{lost} bytes lost");
    }
}

#[test]
fn a_recording_cut_off_inside_a_record_plays_up_to_the_cut() {
    let whole = MadeUp::new().status(1, 2).status(9, 3).uncompressed();
    for lost in [1, 8192, 8200, 8212] {
        let path = made_up::save("cut-record", &made_up::gzip(&whole[..whole.len() - lost]));
        let (changes, _, ending) = play_all(&path);
        assert_eq!(ending, Ending::CutOff, "{lost} bytes lost");
        assert_eq!(changes, [(0, Idle), (4, Driving)], "{lost} bytes lost");
    }
}
