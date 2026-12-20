//! A real drive, fetched by `scripts/fetch-recordings.sh`.

use std::path::Path;
use std::time::Duration;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::recording::Recording;
use feedback_core::State::{Driving, Idle};
use feedback_core::{Colour, ControllerFrame, Rumble, Trigger};

const OFF: ControllerFrame = ControllerFrame {
    brake_trigger: Trigger::Off,
    throttle_trigger: Trigger::Off,
    lightbar: Colour {
        red: 0,
        green: 0,
        blue: 0,
    },
    rumble: Rumble { heavy: 0, light: 0 },
};

#[test]
fn light_collision_is_driving_until_the_pause_with_every_output_off() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../recordings/amg-collision-light-20261214-183145.acetrec");
    assert!(
        path.exists(),
        "the recording is missing: run scripts/fetch-recordings.sh first"
    );

    let mut capture = Capture::default();
    let mut changes = Vec::new();
    let recording = Recording::open(&path).unwrap();
    let ending = play(recording, Speed::Max, &mut capture, |at, status| {
        changes.push((at.as_secs_f64(), status.state));
    })
    .unwrap();

    // Idle is only the first step or two, before the recorder had opened the pages.
    let [(0.0, Idle), (driving, Driving), (paused, Idle)] = changes[..] else {
        panic!("expected Idle, Driving, Idle but got {changes:?}");
    };
    assert!(driving < 0.1, "Driving started at {driving} s");
    assert!((paused - 63.086).abs() < 0.02, "paused at {paused} s");

    assert_eq!(ending, Ending::Complete);
    assert!(
        capture.frames.len() > 16_000,
        "{} frames",
        capture.frames.len()
    );
    assert!(capture.frames.last().unwrap().0 > Duration::from_secs(65));
    for (at, frame) in &capture.frames {
        assert_eq!(*frame, OFF, "at {at:?}");
    }
}
