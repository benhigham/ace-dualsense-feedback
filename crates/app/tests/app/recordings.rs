//! All 24 real recordings, fetched by `scripts/fetch-recordings.sh`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::connection::Connection;
use ace_dualsense_feedback::playback::Ending;
use ace_dualsense_feedback::recording::{Content, PageKind, Recording};
use ace_dualsense_feedback::usb::Usb;
use feedback_core::State::{self, Driving, Idle, Resuming};
use feedback_core::usb::RELEASE;
use feedback_core::{Colour, ControllerFrame, Resistance, Rumble, Trigger};

use crate::recorder::{empty_folder, record, recorder, save};
use crate::usb::{FakeDevice, check_smooth};
use crate::window::headline;
use crate::{play_all, states};

/// Idle and Resuming lasting no longer than this are ignored. They show for a few steps when ACE is
/// first seen or goes live, before the counter has had time to move.
const SETTLING_MS: u128 = 30;

/// How far a change can be from the expected time, which is rounded to 0.1 s.
const TOLERANCE: f64 = 0.1;

fn recording(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../recordings")
        .join(name)
        .with_extension("acetrec");
    assert!(
        path.exists(),
        "the recording {name} is missing: run scripts/fetch-recordings.sh first"
    );
    path
}

/// How long resistance takes to ease in or off.
const EASE: Duration = Duration::from_millis(300);

/// Balanced's resistance, on both triggers.
const FULL: ControllerFrame = ControllerFrame {
    brake_trigger: Trigger::Resistance(Resistance {
        initial: 35,
        at_wall: 75,
        end: 100,
        wall: 85,
    }),
    throttle_trigger: Trigger::Resistance(Resistance {
        initial: 20,
        at_wall: 45,
        end: 60,
        wall: 90,
    }),
    lightbar: Colour {
        red: 0,
        green: 0,
        blue: 0,
    },
    rumble: Rumble { heavy: 0, light: 0 },
};

/// The force of each trigger when it's fully pressed, brake then throttle, in percent. A pulse
/// hides it.
fn full_press_forces(frame: &ControllerFrame) -> [Option<u8>; 2] {
    [frame.brake_trigger, frame.throttle_trigger].map(|trigger| match trigger {
        Trigger::Off => Some(0),
        Trigger::Resistance(resistance) => Some(resistance.end),
        Trigger::Force(_) => None,
    })
}

/// Indexes of the triggers.
const BRAKE: usize = 0;
const THROTTLE: usize = 1;

/// How long an event can be felt for after leaving Driving, with a step to spare: wheel lock on the
/// brake trigger, and TC on the throttle trigger, with its hold.
const RELEASES: [Duration; 2] = [Duration::from_millis(139), Duration::from_millis(164)];

/// Checks that both triggers ease in when the state stops being Idle, are then held through
/// Driving and Resuming, and ease off when it's Idle again, with everything else off. An event can
/// also make either of them pulse, but only while Driving or just after.
fn check_frames(capture: &Capture, states: &[(u128, State)]) {
    let mut states = states.iter().peekable();
    let mut idle = true;
    let mut idle_changed = Duration::ZERO;
    let mut driving = false;
    let mut left_driving = None;
    let mut last = ControllerFrame::default();
    for (at, frame) in &capture.frames {
        if let Some((_, next)) = states.next_if(|(changed, _)| *changed <= at.as_millis()) {
            if idle != (*next == Idle) {
                idle = !idle;
                idle_changed = *at;
            }
            if driving && *next != Driving {
                left_driving = Some(*at);
            }
            driving = *next == Driving;
        }
        let pulsing = [frame.brake_trigger, frame.throttle_trigger]
            .map(|trigger| matches!(trigger, Trigger::Force(_)));
        for (pulsing, release) in pulsing.into_iter().zip(RELEASES) {
            assert!(
                !pulsing || driving || left_driving.is_some_and(|left| *at - left <= release),
                "an event at {at:?}"
            );
        }
        for (before, after) in full_press_forces(&last)
            .into_iter()
            .zip(full_press_forces(frame))
        {
            let (Some(before), Some(after)) = (before, after) else {
                continue;
            };
            let (from, to) = if idle {
                (after, before)
            } else {
                (before, after)
            };
            // Easing takes 1.3% a step for the brake.
            assert!(
                (from..=from + 2).contains(&to),
                "{before} to {after} at {at:?}"
            );
        }
        if *at - idle_changed >= EASE {
            let mut settled = if idle {
                ControllerFrame::default()
            } else {
                FULL
            };
            if pulsing[BRAKE] {
                settled.brake_trigger = frame.brake_trigger;
            }
            if pulsing[THROTTLE] {
                settled.throttle_trigger = frame.throttle_trigger;
            }
            assert_eq!(*frame, settled, "at {at:?}");
        }
        last = *frame;
    }
}

/// Checks that a controller would get a report only when a strength changes or while a trigger pulses, and
/// then a release.
fn check_reports(capture: &Capture) {
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    for (at, frame) in &capture.frames {
        usb.send(*at, *frame).unwrap();
    }
    usb.release().unwrap();

    assert_eq!(device.reports().last(), Some(&RELEASE));
    let mut effects = device.effects();
    effects.pop();
    check_smooth(&effects);
}

/// Plays a recording, and checks what the controller would do, that the telemetry passes every
/// check and that the state changes at the expected times, in seconds.
fn check_timeline(name: &str, expected: &[(f64, State)]) {
    let (changes, capture, ending) = play_all(&recording(name));

    assert_eq!(ending, Ending::Complete);
    for (at, status) in &changes {
        assert_eq!(status.unrecognised, None, "at {at} ms");
        assert_eq!(status.untested_version, None, "at {at} ms");
    }
    let changes = states(&changes);
    check_frames(&capture, &changes);
    check_reports(&capture);

    let end = capture.frames.last().unwrap().0.as_millis();
    let changes: Vec<_> = changes
        .iter()
        .enumerate()
        .filter(|&(index, &(at, state))| {
            let lasted = changes.get(index + 1).map(|(next, _)| next - at);
            state == Driving || lasted.is_none_or(|lasted| lasted > SETTLING_MS)
        })
        .map(|(_, &(at, state))| (at as f64 / 1000.0, state))
        .collect();
    let end = end as f64 / 1000.0;
    let matches = changes.len() == expected.len()
        && changes
            .iter()
            .zip(expected)
            .all(|(&(at, state), &(expected_at, expected_state))| {
                state == expected_state && (at - expected_at.min(end)).abs() <= TOLERANCE
            });
    assert!(
        matches,
        "expected {expected:?}\n but got {changes:?}\n and the recording ends at {end}"
    );
}

/// When the recorder stopped, which closes the pages.
const END: f64 = f64::INFINITY;

macro_rules! timelines {
    ($($test:ident: $name:literal, $expected:expr;)*) => {
        $(
            #[test]
            fn $test() {
                check_timeline($name, &$expected);
            }
        )*
    };
}

const DRIVING_THROUGHOUT: [(f64, State); 2] = [(0.0, Driving), (END, Idle)];

timelines! {
    amg_abs_off: "amg-abs-off-20261214-162127", DRIVING_THROUGHOUT;
    amg_abs_on: "amg-abs-on-20261214-161929", DRIVING_THROUGHOUT;
    amg_collision_heavy: "amg-collision-heavy-20261214-183306", DRIVING_THROUGHOUT;
    amg_collision_no_damage: "amg-collision-no-damage-20261214-183533", DRIVING_THROUGHOUT;
    amg_gears: "amg-gears-20261214-182227", DRIVING_THROUGHOUT;
    amg_idle: "amg-idle-20261214-161113", DRIVING_THROUGHOUT;
    amg_kerbs_left: "amg-kerbs-left-20261214-163807", DRIVING_THROUGHOUT;
    amg_kerbs_no_vibration: "amg-kerbs-no-vibration-20261214-164809", DRIVING_THROUGHOUT;
    amg_kerbs_right: "amg-kerbs-right-20261214-164300", DRIVING_THROUGHOUT;
    amg_lap: "amg-lap-20261214-161346", DRIVING_THROUGHOUT;
    amg_tc_off: "amg-tc-off-20261214-162708", DRIVING_THROUGHOUT;
    amg_tc_on: "amg-tc-on-20261214-162422", DRIVING_THROUGHOUT;
    caterham: "caterham-20261214-193337", DRIVING_THROUGHOUT;
    i30n_aids_off: "i30n-20261214-185843", DRIVING_THROUGHOUT;
    i30n_aids_on: "i30n-20261214-200027", DRIVING_THROUGHOUT;
    junior: "junior-20261214-192239", DRIVING_THROUGHOUT;
    rs3: "rs3-20261214-190948", DRIVING_THROUGHOUT;

    amg_replay: "amg-replay-20261214-184416", [(0.0, Idle)];
    amg_collision_light: "amg-collision-light-20261214-183145", [(0.0, Driving), (63.1, Idle)];
    amg_pause: "amg-pause-20261214-183822", [
        (0.0, Driving),
        (10.9, Idle),
        (22.3, Resuming),
        (24.3, Driving),
        (65.1, Idle),
    ];
    amg_slide: "amg-slide-20261214-180506", [
        (0.0, Driving),
        (164.8, Idle),
        (178.0, Resuming),
        (180.0, Driving),
        (END, Idle),
    ];
    pilot: "pilot-20261214-155421", [
        (0.0, Driving),
        (29.1, Idle),
        (41.9, Resuming),
        (43.9, Driving),
        (115.7, Idle),
        (123.7, Resuming),
        (125.7, Driving),
        (129.8, Idle),
    ];

    // The counter stalls a few times in the first two seconds after a session loads.
    amg_quit: "amg-quit-20261214-184610", [
        (0.0, Idle),
        (53.0, Driving),
        (53.3, Resuming),
        (53.7, Driving),
        (54.3, Resuming),
        (54.4, Driving),
        (98.8, Idle),
    ];
    // ACE hangs at 101.3, with its status still live until its process ends at 115.7.
    amg_kill: "amg-kill-20261214-185002", [
        (0.0, Idle),
        (49.0, Driving),
        (49.4, Resuming),
        (49.8, Driving),
        (50.4, Resuming),
        (50.6, Driving),
        (101.4, Resuming),
        (104.3, Idle),
    ];
}

/// Fields that read 0 until a resume ends, with their offsets in the physics page.
const FADED: [(&str, usize); 3] = [("gear", 16), ("rpms", 20), ("currentMaxRpm", 588)];

/// Checks that gear, rpm and `currentMaxRpm` are back each time a resume turns into Driving.
fn check_resumes(name: &str, expected: usize) {
    let path = recording(name);
    let changes = states(&play_all(&path).0);
    let resumed: Vec<_> = changes
        .windows(3)
        .filter(
            |states| matches!(states, [(paused, Idle), (_, Resuming), (_, Driving)] if *paused > 0),
        )
        .map(|states| Duration::from_millis(states[2].0 as u64))
        .collect();
    assert_eq!(resumed.len(), expected, "{changes:?}");

    let mut records = Recording::open(&path).unwrap();
    let mut next = records.next_record().unwrap();
    let mut physics = Vec::new();
    for at in resumed {
        while let Some(record) = next.take_if(|record| record.at <= at) {
            if let Content::Page(PageKind::Physics, page) = record.content {
                physics = page;
            }
            next = records.next_record().unwrap();
        }
        for (field, offset) in FADED {
            let value = i32::from_le_bytes(physics[offset..offset + 4].try_into().unwrap());
            assert!(
                value > 0,
                "{field} is {value} when Driving starts at {at:?}"
            );
        }
    }
}

#[test]
fn no_resume_is_driving_before_its_values_are_back() {
    check_resumes("amg-pause-20261214-183822", 1);
    check_resumes("amg-slide-20261214-180506", 1);
    check_resumes("pilot-20261214-155421", 2);
}

#[test]
fn a_replay_never_has_any_resistance() {
    let (_, capture, _) = play_all(&recording("amg-replay-20261214-184416"));
    for (at, frame) in &capture.frames {
        assert_eq!(*frame, ControllerFrame::default(), "at {at:?}");
    }
}

#[test]
fn the_window_shows_ready_during_a_pause() {
    let (changes, ..) = play_all(&recording("amg-pause-20261214-183822"));
    // Either side of each change in the recording's timeline.
    for (at, expected) in [
        (100, "Driving"),
        (10_800, "Driving"),
        (11_000, "Ready"),
        (22_200, "Ready"),
        (22_400, "Driving"),
        (65_000, "Driving"),
        (65_200, "Ready"),
    ] {
        let (_, status) = changes.iter().rfind(|(changed, _)| *changed <= at).unwrap();
        assert_eq!(headline(*status), expected, "at {at} ms");
    }
}

/// Records while playing a real recording, and checks that what it saves has the same states as the
/// original at the same moments.
fn check_recording_again(name: &str) {
    let original = recording(name);
    let recorder = recorder(&empty_folder(&format!("again-{name}")));
    record(&original, &recorder);
    let saved = save(&recorder).unwrap();

    let last_change = |path| {
        let (mut recording, mut last) = (Recording::open(path).unwrap(), Duration::ZERO);
        while let Some(record) = recording.next_record().unwrap() {
            if !matches!(record.content, Content::Other) {
                last = record.at;
            }
        }
        last.as_millis()
    };
    let (lasts, original_lasts) = (last_change(&saved), last_change(&original));
    let start = original_lasts - lasts;
    assert!((118_000..=120_000).contains(&lasts), "it lasts {lasts} ms");

    let expected = states(&play_all(&original).0);
    let (changes, _, ending) = play_all(&saved);
    assert_eq!(ending, Ending::Complete);
    let actual = states(&changes);
    let state_at = |changes: &[(u128, State)], at| {
        let (_, state) = changes.iter().rfind(|(changed, _)| *changed <= at).unwrap();
        *state
    };
    // It can't tell that it's Driving until the counter has moved.
    for at in (12..lasts).step_by(4) {
        let state = state_at(&actual, at);
        // The steps of the two fall at different times, so changes can be a step or two apart.
        let nearby = [0, 4, 8, 12, 16].map(|ms| state_at(&expected, start + at + ms - 8));
        assert!(
            nearby.contains(&state),
            "{state:?} at {at} ms, but the original has {nearby:?}"
        );
    }
    assert_eq!(
        actual.last().unwrap().1,
        expected.last().unwrap().1,
        "at the end"
    );
}

#[test]
fn a_drive_recorded_again_has_the_same_states() {
    check_recording_again("amg-slide-20261214-180506");
    check_recording_again("pilot-20261214-155421");
}

/// What a physics page says about the events, with slips as they are in a forward gear.
/// It's worked out here again, so that the core isn't checked against itself.
#[derive(Clone, Copy)]
struct Physics {
    abs: bool,
    tc: bool,
    braking: bool,
    on_throttle: bool,
    /// In m/s.
    speed: f32,
    lowest_slip: f32,
    highest_slip: f32,
}

impl Physics {
    fn read(page: &[u8]) -> Self {
        let float =
            |offset: usize| f32::from_le_bytes(page[offset..offset + 4].try_into().unwrap());
        let reverse = page[16..20] == [0; 4];
        let slips = [640, 644, 648, 652].map(|at| if reverse { -float(at) } else { float(at) });
        Self {
            abs: float(252) > 0.0,
            tc: float(204) > 0.0,
            braking: float(8) > 0.02,
            on_throttle: float(4) > 0.02,
            speed: float(28) / 3.6,
            lowest_slip: slips.into_iter().fold(0.0, f32::min),
            highest_slip: slips.into_iter().fold(0.0, f32::max),
        }
    }
}

/// One step of a drive, with the page that the core was given.
struct Step {
    at: f64,
    physics: Physics,
    brake_pulses: bool,
    throttle_pulses: bool,
}

/// Every step of a recording from when it has a physics page.
fn steps(name: &str) -> Vec<Step> {
    let path = recording(name);
    let (_, capture, _) = play_all(&path);
    let mut records = Recording::open(&path).unwrap();
    let mut next = records.next_record().unwrap();
    let mut physics = None;
    let mut steps = Vec::new();
    for (at, frame) in &capture.frames {
        while let Some(record) = next.take_if(|record| record.at <= *at) {
            if let Content::Page(PageKind::Physics, page) = record.content {
                physics = Some(Physics::read(&page));
            }
            next = records.next_record().unwrap();
        }
        if let Some(physics) = physics {
            steps.push(Step {
                at: at.as_secs_f64(),
                physics,
                brake_pulses: matches!(frame.brake_trigger, Trigger::Force(_)),
                throttle_pulses: matches!(frame.throttle_trigger, Trigger::Force(_)),
            });
        }
    }
    steps
}

/// The step at which each separate pulse starts.
fn starts(steps: &[Step], pulses: impl Fn(&Step) -> bool) -> Vec<&Step> {
    (steps.windows(2))
        .filter(|pair| !pulses(&pair[0]) && pulses(&pair[1]))
        .map(|pair| &pair[1])
        .collect()
}

#[test]
fn abs_is_felt_and_its_fades_join_the_flickers() {
    let abs_on = steps("amg-abs-on-20261214-161929");
    assert!(!starts(&abs_on, |step| step.brake_pulses).is_empty());

    // ACE's `abs` comes on 578 times.
    let rs3 = steps("rs3-20261214-190948");
    let episodes = starts(&rs3, |step| step.brake_pulses).len();
    assert!((110..=130).contains(&episodes), "{episodes}");
}

/// Checks a drive in which ABS never works, so a pulse on the brake trigger is wheel lock.
fn check_wheel_lock(name: &str) {
    let steps = steps(name);
    assert!(steps.iter().all(|step| !step.physics.abs));
    let locked = |step: &&Step| {
        let physics = &step.physics;
        physics.braking && physics.lowest_slip < -0.9 && physics.speed > 20.0 / 3.6
    };
    let (mut locked_steps, mut felt) = (0, 0);
    for step in steps.iter().filter(locked) {
        locked_steps += 1;
        felt += usize::from(step.brake_pulses);
    }
    // At least half a second of it.
    assert!(locked_steps > 125, "{locked_steps}");
    assert_eq!(felt, locked_steps);
    for start in starts(&steps, |step| step.brake_pulses) {
        let Physics {
            braking,
            lowest_slip,
            speed,
            ..
        } = start.physics;
        assert!(
            braking && lowest_slip < -0.3 && speed > 10.0 / 3.6,
            "slip {lowest_slip} at {speed} m/s and {} s",
            start.at
        );
    }
}

#[test]
fn wheel_lock_is_felt_while_a_wheel_is_locked_but_never_starts_below_10_kmh() {
    check_wheel_lock("amg-abs-off-20261214-162127");
    check_wheel_lock("caterham-20261214-193337");
}

#[test]
fn tc_is_felt_without_a_break_while_its_gaps_are_under_100_ms() {
    let steps = steps("amg-tc-on-20261214-162422");
    let mut last_on = None;
    let (mut gaps, mut on) = (0, 0);
    for step in &steps {
        let works = step.physics.tc && step.physics.on_throttle;
        let since = last_on.map(|last| step.at - last);
        if works {
            on += 1;
            gaps += usize::from(since.is_some_and(|since| (0.005..0.1).contains(&since)));
            last_on = Some(step.at);
        }
        // The step that TC comes on at only notices it.
        if since.is_some_and(|since| since < 0.1) {
            assert!(step.throttle_pulses, "at {} s", step.at);
        }
    }
    assert!(on > 250 && gaps > 10, "{on} steps on, {gaps} gaps");
}

/// Whether the wheels really spin, as issue #69 sets it out.
fn wheels_spin(physics: &Physics) -> bool {
    physics.on_throttle && physics.highest_slip > 0.2 && physics.highest_slip * physics.speed >= 1.0
}

#[test]
fn without_tc_only_wheelspin_is_felt() {
    let steps = steps("amg-tc-off-20261214-162708");
    assert!(steps.iter().all(|step| !step.physics.tc));
    for start in starts(&steps, |step| step.throttle_pulses) {
        assert!(wheels_spin(&start.physics), "at {} s", start.at);
    }
}

/// Checks that wheelspin is felt before the car's first launch gets to 0.5 m/s.
fn check_launch(steps: &[Step]) {
    let start = starts(steps, |step| step.throttle_pulses)[0];
    assert!(wheels_spin(&start.physics), "at {} s", start.at);
    let launch = steps.iter().find(|step| step.physics.speed >= 0.5).unwrap();
    assert!(
        start.at < launch.at && launch.throttle_pulses,
        "felt at {} s, but the car is at 0.5 m/s at {} s",
        start.at,
        launch.at
    );
}

/// Checks that the throttle trigger stays quiet for 2 s either side of a launch that has some slip.
fn check_quiet(steps: &[Step], launch: f64, slip: f32) {
    let around: Vec<_> = (steps.iter())
        .filter(|step| (step.at - launch).abs() < 2.0 && step.physics.on_throttle)
        .collect();
    let highest = (around.iter()).fold(0.0, |highest: f32, step| {
        highest.max(step.physics.highest_slip)
    });
    assert!((highest - slip).abs() < 0.01, "slip gets to {highest}");
    for step in around {
        assert!(!step.throttle_pulses, "at {} s", step.at);
    }
}

#[test]
fn wheelspin_is_felt_from_a_standstill() {
    check_launch(&steps("amg-tc-off-20261214-162708"));
    check_launch(&steps("i30n-20261214-185843"));
    check_launch(&steps("rs3-20261214-190948"));
}

#[test]
fn wheelspin_is_felt_in_the_caterhams_first_launch_but_not_its_clean_one() {
    let steps = steps("caterham-20261214-193337");
    check_launch(&steps);
    check_quiet(&steps, 37.2, 0.21);
}

#[test]
fn wheelspin_is_felt_in_the_electric_juniors_first_launch_but_not_its_clean_one() {
    let steps = steps("junior-20261214-192239");
    check_launch(&steps);
    check_quiet(&steps, 105.0, 0.49);
}
