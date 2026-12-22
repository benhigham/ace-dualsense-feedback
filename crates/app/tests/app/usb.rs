//! Made-up recordings in, the reports that a controller would get out.

use std::array;
use std::collections::{BTreeSet, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::playback::{Speed, play};
use ace_dualsense_feedback::recording::Recording;
use ace_dualsense_feedback::usb::{Device, Usb};
use feedback_core::Trigger;
use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, RELEASE, Report};

use crate::made_up::MadeUp;
use crate::play_all;

/// A controller that remembers the reports it gets.
#[derive(Clone, Default)]
pub struct FakeDevice {
    reports: Arc<Mutex<Vec<Report>>>,
    /// How many reports it takes before it's unplugged.
    unplugged_after: Option<usize>,
    /// Its input reports that haven't been read yet, oldest first.
    input: Arc<Mutex<VecDeque<InputReport>>>,
}

impl FakeDevice {
    pub fn reports(&self) -> Vec<Report> {
        self.reports.lock().unwrap().clone()
    }

    /// What each report has the triggers do.
    pub fn effects(&self) -> Vec<Effects> {
        self.reports().iter().map(effects).collect()
    }

    /// Adds an input report with the triggers pressed this far, out of 255.
    fn press(&self, brake: u8, throttle: u8) {
        let mut report = [0; INPUT_REPORT_SIZE];
        report[0] = 0x01;
        report[5..7].copy_from_slice(&[brake, throttle]);
        self.input.lock().unwrap().push_back(report);
    }
}

/// What the brake trigger does, then the throttle trigger.
pub type Effects = [Effect; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// How hard it pushes back in each tenth of its travel, from 0 to 8.
    Held([u8; 10]),
    /// How hard it pushes back everywhere, out of 255.
    Force(u8),
    /// Its amplitude everywhere, from 1 to 8, and its frequency.
    Vibration(u8, u8),
}

/// Reads the effects back out of a report, which mustn't have any trigger mode other than off,
/// resistance, force and vibration.
fn effects(report: &Report) -> Effects {
    [22, 11].map(|start| {
        let effect = &report[start..start + 11];
        if effect[0] == 0x01 {
            assert_eq!((effect[1], &effect[3..]), (0, &[0; 8][..]), "{report:02X?}");
            return Effect::Force(effect[2]);
        }
        let active = u16::from_le_bytes([effect[1], effect[2]]);
        let packed = u32::from_le_bytes(effect[3..7].try_into().unwrap());
        let zones: [u8; 10] = array::from_fn(|zone| match active >> zone & 1 {
            1 => (packed >> (3 * zone) & 7) as u8 + 1,
            _ => 0,
        });
        if effect[0] == 0x26 {
            assert!(zones[0] > 0 && zones == [zones[0]; 10], "{report:02X?}");
            assert_eq!([effect[7], effect[8], effect[10]], [0; 3], "{report:02X?}");
            return Effect::Vibration(zones[0], effect[9]);
        }
        assert_eq!(effect[7..], [0; 4], "{report:02X?}");
        match effect[0] {
            0x05 => assert_eq!((active, packed), (0, 0), "{report:02X?}"),
            0x21 => assert_ne!(active, 0, "{report:02X?}"),
            _ => panic!("another mode in {report:02X?}"),
        }
        Effect::Held(zones)
    })
}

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

impl Device for FakeDevice {
    fn write(&mut self, report: &Report) -> io::Result<()> {
        let mut reports = self.reports.lock().unwrap();
        if self.unplugged_after == Some(reports.len()) {
            return Err(io::Error::other("unplugged"));
        }
        reports.push(*report);
        Ok(())
    }

    fn read(&mut self) -> io::Result<Option<InputReport>> {
        Ok(self.input.lock().unwrap().pop_front())
    }
}

const OFF: Effects = [Effect::Held([0; 10]); 2];
/// The trigger prototype's zones.
const BALANCED: Effects = [
    Effect::Held([3, 3, 4, 4, 4, 5, 5, 6, 7, 8]),
    Effect::Held([2, 2, 2, 2, 3, 3, 3, 3, 4, 5]),
];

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
    play(recording, Speed::Max, &mut usb, None, |_, _| {}).unwrap();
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
        move || play(recording, Speed::Real, &mut usb, None, |_, _| {}).map(|_| ())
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
    let error = play(recording, Speed::Max, &mut usb, None, |_, _| {}).unwrap_err();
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
    play(recording, Speed::Max, &mut usb, None, |_, _| {}).unwrap();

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
    play(recording, Speed::Max, &mut usb, None, |_, _| {}).unwrap();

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
