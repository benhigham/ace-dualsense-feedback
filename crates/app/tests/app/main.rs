mod cli;
mod made_up;
mod playback;
mod real_recording;

use std::path::Path;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::recording::Recording;
use feedback_core::State;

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
