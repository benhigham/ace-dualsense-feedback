//! Made-up recordings in, the reports that a controller would get out.

use std::array;
use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::playback::{Speed, play};
use ace_dualsense_feedback::recording::Recording;
use ace_dualsense_feedback::usb::{Device, Usb};
use feedback_core::usb::{RELEASE, Report};

use crate::made_up::MadeUp;

/// A controller that remembers the reports it gets.
#[derive(Clone, Default)]
pub struct FakeDevice {
    reports: Arc<Mutex<Vec<Report>>>,
    /// How many reports it takes before it's unplugged.
    unplugged_after: Option<usize>,
}

impl FakeDevice {
    pub fn reports(&self) -> Vec<Report> {
        self.reports.lock().unwrap().clone()
    }

    /// The strengths in each report.
    pub fn strengths(&self) -> Vec<Strengths> {
        self.reports().iter().map(strengths).collect()
    }
}

/// How hard each trigger pushes back in each tenth of its travel, from 0 to 8: brake, then
/// throttle.
pub type Strengths = [[u8; 10]; 2];

/// Reads the strengths back out of a report, which mustn't have any trigger mode other than off and
/// resistance.
fn strengths(report: &Report) -> Strengths {
    [22, 11].map(|start| {
        let effect = &report[start..start + 11];
        let active = u16::from_le_bytes([effect[1], effect[2]]);
        let packed = u32::from_le_bytes(effect[3..7].try_into().unwrap());
        assert_eq!(effect[7..], [0; 4], "{report:02X?}");
        match effect[0] {
            0x05 => assert_eq!((active, packed), (0, 0), "{report:02X?}"),
            0x21 => assert_ne!(active, 0, "{report:02X?}"),
            _ => panic!("another mode in {report:02X?}"),
        }
        array::from_fn(|zone| match active >> zone & 1 {
            1 => (packed >> (3 * zone) & 7) as u8 + 1,
            _ => 0,
        })
    })
}

/// Checks that every report changes a strength, and none by more than one, so nothing snaps.
/// Leave out the release, which does.
pub fn check_smooth(reports: &[Strengths]) {
    for pair in reports.windows(2) {
        assert_ne!(pair[0], pair[1], "a report that changes nothing");
        for (before, after) in pair[0].iter().flatten().zip(pair[1].iter().flatten()) {
            assert!(before.abs_diff(*after) <= 1, "{pair:?}");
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
}

const OFF: Strengths = [[0; 10]; 2];
/// The trigger prototype's zones.
const BALANCED: Strengths = [
    [3, 3, 4, 4, 4, 5, 5, 6, 7, 8],
    [2, 2, 2, 2, 3, 3, 3, 3, 4, 5],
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

    let mut strengths = device.strengths();
    assert_eq!(strengths.pop(), Some(OFF), "the release");
    check_smooth(&strengths);
    let settled: Vec<_> = strengths
        .into_iter()
        .filter(|strengths| [OFF, BALANCED].contains(strengths))
        .collect();
    assert_eq!(settled, [OFF, BALANCED, OFF, BALANCED]);

    let reports = device.reports();
    let (last, others) = reports.split_last().unwrap();
    assert_eq!(*last, RELEASE);
    for report in others {
        assert_eq!(report[..3], [0x02, 0x0E, 0x40]);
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
