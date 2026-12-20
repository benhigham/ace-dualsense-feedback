//! A real drive, fetched by `scripts/fetch-recordings.sh`.

use std::path::Path;
use std::time::Duration;

use ace_dualsense_feedback::playback::Ending;
use feedback_core::State::{Driving, Idle};
use feedback_core::{Colour, ControllerFrame, Rumble, Trigger};

use crate::play_all;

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

    let (changes, capture, ending) = play_all(&path);

    // Idle is only the first step or two, before the recorder had opened the pages.
    let [(0, Idle), (driving, Driving), (paused, Idle)] = changes[..] else {
        panic!("expected Idle, Driving, Idle but got {changes:?}");
    };
    assert!(driving < 100, "Driving started at {driving} ms");
    assert!((63_066..=63_106).contains(&paused), "paused at {paused} ms");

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
