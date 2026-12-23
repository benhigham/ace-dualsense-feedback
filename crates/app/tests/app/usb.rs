//! Made-up recordings in, the reports that a controller would get out.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::sync::atomic::Ordering::Relaxed;
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::app_settings::LatestSettings;
use ace_dualsense_feedback::connection::Connection;
use ace_dualsense_feedback::controller::{CloseOnDrop, Controller};
use ace_dualsense_feedback::log::Log;
use ace_dualsense_feedback::playback::{Speed, play};
use ace_dualsense_feedback::recording::Recording;
use ace_dualsense_feedback::usb::Usb;
use feedback_core::usb::RELEASE;
use feedback_core::{ControllerFrame, Resistance, Trigger};

use crate::fake_controller::{BALANCED, Effect, Effects, FakeDevice, FakePorts, OFF};
use crate::made_up::MadeUp;
use crate::play_all;

/// Checks that every report changes something or has a force, which is always written again, and
/// that no held strength changes by more than one, so nothing snaps. Leave out the release, which
/// does.
pub fn check_smooth(reports: &[Effects]) {
    for pair in reports.windows(2) {
        let has_force = (pair[1].iter()).any(|effect| matches!(effect, Effect::Force(_)));
        assert!(
            has_force || pair[0] != pair[1],
            "a report that changes nothing"
        );
        for effects in pair[0].iter().zip(&pair[1]) {
            if let (Effect::Held(before), Effect::Held(after)) = effects {
                let mut strengths = before.iter().zip(after);
                assert!(strengths.all(|(a, b)| a.abs_diff(*b) <= 1), "{pair:?}");
            }
        }
    }
}

/// A pause between two drives, each of them Resuming and then Driving.
fn two_drives() -> MadeUp {
    MadeUp::new()
        .status(1, 2)
        .counter_runs(6, 400)
        .status(400, 3)
        .status(800, 2)
        .counter_runs(900, 1200)
}

#[test]
fn a_recording_writes_both_resistances_only_when_a_strength_changes() {
    let recording = Recording::open(&two_drives().save("usb-drives")).unwrap();
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    play(
        recording,
        Speed::Max,
        &mut usb,
        &LatestSettings::default(),
        None,
        |_, _| {},
    )
    .unwrap();
    usb.release().unwrap();

    let mut effects = device.effects();
    assert_eq!(effects.pop(), Some(OFF), "the release");
    check_smooth(&effects);
    let settled: Vec<_> = effects
        .into_iter()
        .filter(|effects| [OFF, BALANCED].contains(effects))
        .collect();
    assert_eq!(settled, [OFF, BALANCED, OFF, BALANCED]);

    let reports = device.reports();
    let (last, others) = reports.split_last().unwrap();
    assert_eq!(*last, RELEASE);
    for report in others {
        // Which triggers it changes is checked with ABS.
        assert_eq!(
            (report[0], report[1] & !0x0C, report[2]),
            (0x02, 0x02, 0x40)
        );
        assert_eq!((report[37], report[39]), (0x00, 0x04));
    }
}

#[test]
fn nothing_is_written_after_a_release_partway_through() {
    let recording = Recording::open(&two_drives().save("usb-closed")).unwrap();
    let device = FakeDevice::default();
    let usb = Usb::new(device.clone());
    let playing = thread::spawn({
        let mut usb = usb.clone();
        move || {
            play(
                recording,
                Speed::Real,
                &mut usb,
                &LatestSettings::default(),
                None,
                |_, _| {},
            )
            .map(|_| ())
        }
    });
    let started = Instant::now();
    while device.reports().len() < 2 {
        assert!(started.elapsed() < Duration::from_secs(5), "never driving");
        thread::sleep(Duration::from_millis(1));
    }
    usb.release().unwrap();
    usb.release().unwrap();
    playing.join().unwrap().unwrap();

    let reports = device.reports();
    assert_eq!(reports.last(), Some(&RELEASE));
    let releases = reports.iter().filter(|report| **report == RELEASE);
    assert_eq!(releases.count(), 1);
}

#[test]
fn unplugging_the_controller_ends_the_playback() {
    let recording = Recording::open(&two_drives().save("usb-unplugged")).unwrap();
    let mut usb = Usb::new(FakeDevice {
        unplugged_after: Some(1),
        ..FakeDevice::default()
    });
    let error = play(
        recording,
        Speed::Max,
        &mut usb,
        &LatestSettings::default(),
        None,
        |_, _| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("unplugged"), "{error}");
    assert!(usb.release().is_err());
    assert!(usb.release().is_err(), "it should try again");
}

/// Drives for long enough to have full resistance, brakes on ABS for 0.4 s and drives on.
fn braking_on_abs(ace_brake: f32) -> MadeUp {
    MadeUp::new()
        .status(1, 2)
        .counter_runs(6, 600)
        .braking_on_abs(600, 1000, ace_brake)
        .counter_runs(1000, 1400)
}

/// The forces that the brake trigger was given, one for each report that had one.
fn brake_forces(effects: &[Effects]) -> Vec<u8> {
    (effects.iter())
        .filter_map(|[brake, _]| match brake {
            Effect::Force(force) => Some(*force),
            Effect::Held(_) | Effect::Vibration(..) => None,
        })
        .collect()
}

#[test]
fn abs_follows_the_controllers_own_trigger_and_not_aces_brake() {
    let recording = Recording::open(&braking_on_abs(0.3).save("usb-abs-position")).unwrap();
    let device = FakeDevice::default();
    // Only the latest report counts, and it still does when there isn't a new one.
    device.press(0, 0);
    device.press(255, 0);
    let mut usb = Usb::new(device.clone());
    play(
        recording,
        Speed::Max,
        &mut usb,
        &LatestSettings::default(),
        None,
        |_, _| {},
    )
    .unwrap();

    let forces = brake_forces(&device.effects());
    // Balanced's forces when it's fully pressed.
    assert_eq!(forces.iter().min(), Some(&51));
    assert_eq!(forces.iter().max(), Some(&255));
}

#[test]
fn abs_follows_the_recordings_brake_when_there_is_no_controller() {
    let (_, capture, _) = play_all(&braking_on_abs(0.3).save("abs-no-controller"));
    let forces = capture
        .frames
        .iter()
        // Once it has faded in, and before the recording lets go of the brake.
        .filter(|(at, _)| (650..1000).contains(&at.as_millis()))
        .map(|(at, frame)| match frame.brake_trigger {
            Trigger::Force(force) => force,
            other => panic!("{other:?} at {at:?}"),
        });
    // Balanced's forces when it's 30% pressed.
    assert_eq!(forces.collect::<BTreeSet<_>>(), BTreeSet::from([25, 204]));
}

#[test]
fn abs_is_written_at_every_step_and_leaves_held_resistance_alone() {
    let recording = Recording::open(&braking_on_abs(0.3).save("usb-abs-writes")).unwrap();
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    play(
        recording,
        Speed::Max,
        &mut usb,
        &LatestSettings::default(),
        None,
        |_, _| {},
    )
    .unwrap();

    let effects = device.effects();
    check_smooth(&effects);
    let forces = brake_forces(&effects);
    // 0.4 s of ABS and a 0.1 s release, with a step every 4 ms.
    assert!((123..=127).contains(&forces.len()), "{}", forces.len());
    assert_eq!(effects.last(), Some(&BALANCED));
    assert!(matches!(effects[effects.len() - 2][0], Effect::Force(_)));

    for (pair, report) in effects.windows(2).zip(&device.reports()[1..]) {
        let [brake, throttle] = [0, 1].map(|trigger| {
            pair[0][trigger] != pair[1][trigger] || matches!(pair[1][trigger], Effect::Force(_))
        });
        let expected = (u8::from(brake) * 0x08) | (u8::from(throttle) * 0x04);
        assert_eq!(report[1] & 0x0C, expected, "{pair:?}");
    }
}

/// Steps the connection with this frame as each input report comes.
fn hold(device: &FakeDevice, usb: &mut Usb<FakeDevice>, frame: ControllerFrame, steps: u32) {
    for _ in 0..steps {
        device.press(0, 0);
        usb.trigger_positions().unwrap();
        usb.send(Duration::ZERO, frame).unwrap();
    }
}

fn resisting() -> ControllerFrame {
    let resistance = Trigger::Resistance(Resistance {
        initial: 35,
        at_wall: 75,
        end: 100,
        wall: 85,
    });
    ControllerFrame {
        brake_trigger: resistance,
        throttle_trigger: resistance,
        ..ControllerFrame::default()
    }
}

#[test]
fn the_triggers_are_taken_back_each_time_another_program_writes() {
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    // Another program had it first.
    device.written_by_another([1, 2, 3, 4]);
    hold(&device, &mut usb, resisting(), 200);
    assert_eq!(device.reports().len(), 1, "its own write set it off");

    // The last one has the app's own prefix from the prototypes, but it's still another program.
    for (tag, written) in [([0; 4], 2), ([0; 4], 3), ([0, 0, 0xE0, 0xAC], 4)] {
        device.written_by_another(tag);
        hold(&device, &mut usb, resisting(), 6);
        assert_eq!(device.reports().len(), written, "not taken back at once");
        hold(&device, &mut usb, resisting(), 200);
        let reports = device.reports();
        assert_eq!(reports.len(), written, "taken back more than once");
        assert_eq!(reports[written - 1], reports[0], "it should be in full");
    }
}

#[test]
fn a_write_that_hides_the_apps_own_is_noticed_too() {
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    hold(&device, &mut usb, resisting(), 20);
    device.written_by_another([0; 4]);
    hold(&device, &mut usb, resisting(), 5);
    assert_eq!(device.reports().len(), 2);
    // The controller never says that it got the second report, because this comes just after.
    device.written_by_another([0; 4]);
    hold(&device, &mut usb, resisting(), 20);
    assert_eq!(device.reports().len(), 3);
}

#[test]
fn a_pulse_never_looks_like_another_program() {
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    let pulsing = ControllerFrame {
        brake_trigger: Trigger::Force(200),
        ..resisting()
    };
    hold(&device, &mut usb, pulsing, 200);
    let reports = device.reports();
    assert_eq!(reports.len(), 200);
    // The throttle trigger's resistance would be written again if it did.
    assert!(reports[1..].iter().all(|report| report[1] & 0x0C == 0x08));

    device.written_by_another([0; 4]);
    hold(&device, &mut usb, pulsing, 200);
    let reports = device.reports();
    let in_full = reports[200..]
        .iter()
        .filter(|report| **report == reports[0]);
    assert_eq!(in_full.count(), 1);
}

#[test]
fn closing_tries_again_if_the_release_fails() {
    let device = FakeDevice::default();
    let controller = FakePorts::with(&device).controller();
    controller.take().unwrap();
    device.refusing.store(true, Relaxed);
    let accepting = thread::spawn({
        let device = device.clone();
        move || {
            thread::sleep(Duration::from_millis(50));
            device.refusing.store(false, Relaxed);
        }
    });
    drop(CloseOnDrop::new(&controller, &Log::default()));
    accepting.join().unwrap();
    assert_eq!(device.reports(), [RELEASE]);
}

#[test]
fn taking_another_controller_releases_the_last_one_if_it_can() {
    for unplugged in [false, true] {
        let [first, second] = [(); 2].map(|()| FakeDevice::default());
        let ports = FakePorts::with(&first);
        let controller = ports.controller();
        controller.take().unwrap();
        first.refusing.store(true, Relaxed);
        assert!(controller.let_go().is_err());
        first.refusing.store(unplugged, Relaxed);
        *ports.0.lock().unwrap() = vec![(c"another", second.clone())];

        controller.take().unwrap();
        assert_eq!(first.reports().len(), usize::from(!unplugged));
        assert_eq!(second.reports().len(), 0);
        controller.let_go().unwrap();
        assert_eq!(second.reports(), [RELEASE]);
    }
}

#[test]
fn the_first_controller_found_is_kept_for_as_long_as_its_connected() {
    let [first, second] = [(); 2].map(|()| FakeDevice::default());
    let ports = FakePorts::with(&first);
    let controller = ports.controller();
    assert!(controller.is_connected().unwrap());
    // Windows lists the new one first.
    *ports.0.lock().unwrap() = vec![(c"second", second.clone()), (c"only", first.clone())];
    let release = |controller: &Controller<FakeDevice>| {
        controller.take().unwrap();
        controller.let_go().unwrap();
        [&first, &second].map(|device| device.reports().len())
    };
    assert_eq!(release(&controller), [1, 0]);
    first.unplug();
    assert_eq!(release(&controller), [1, 1]);
    first.plug_in();
    ports.0.lock().unwrap().reverse();
    assert_eq!(release(&controller), [1, 2], "the second is the one in use");
}

#[test]
fn an_unplugged_controller_does_not_need_releasing() {
    let device = FakeDevice::default();
    let controller = FakePorts::with(&device).controller();
    controller.take().unwrap();
    device.unplug();
    assert!(controller.let_go().is_err());
    assert!(!controller.is_connected().unwrap());
    controller.let_go().unwrap();
    let error = controller.take().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(
        error
            .to_string()
            .contains("Connect your DualSense via USB.")
    );
}
