mod cli;
#[path = "../fake_controller/mod.rs"]
mod fake_controller;
mod log;
mod made_up;
mod playback;
mod presets;
mod recorder;
mod recordings;
mod tray;
mod usb;
mod window;

use std::path::Path;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::player_settings::LatestSettings;
use ace_dualsense_feedback::recording::Recording;
use feedback_core::{State, Status};

/// Plays a recording at full speed. Returns each change of status, in milliseconds, and the frames.
fn play_all(path: &Path) -> (Vec<(u128, Status)>, Capture, Ending) {
    play_all_into(Capture::default(), path)
}

/// As for `play_all`, with a connection whose capabilities can be changed.
fn play_all_into(capture: Capture, path: &Path) -> (Vec<(u128, Status)>, Capture, Ending) {
    play_all_with(&LatestSettings::default(), capture, path)
}

/// As for `play_all_into`, with the player's settings.
fn play_all_with(
    settings: &LatestSettings,
    mut capture: Capture,
    path: &Path,
) -> (Vec<(u128, Status)>, Capture, Ending) {
    let mut changes = Vec::new();
    let recording = Recording::open(path).unwrap();
    let played = play(
        recording,
        Speed::Max,
        &mut capture,
        settings,
        None,
        |at, status| {
            changes.push((at.as_millis(), status));
        },
    )
    .unwrap();
    (changes, capture, played.ending)
}

/// The changes of state among changes of status.
fn states(changes: &[(u128, Status)]) -> Vec<(u128, State)> {
    let mut states: Vec<_> = changes
        .iter()
        .map(|(at, status)| (*at, status.state))
        .collect();
    states.dedup_by_key(|(_, state)| *state);
    states
}
