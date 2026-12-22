//! Made-up recordings in, the reports that a controller would get out.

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

    fn brake_effects(&self) -> Vec<String> {
        let hex = |bytes: &[u8]| {
            let bytes: Vec<_> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
            bytes.join(" ")
        };
        let reports = self.reports();
        reports.iter().map(|report| hex(&report[22..33])).collect()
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

const OFF: &str = "05 00 00 00 00 00 00 00 00 00 00";
const BALANCED: &str = "21 FF 03 D2 36 B2 3E 00 00 00 00";

/// A pause between two drives, each of them Resuming and then Driving.
fn two_drives() -> MadeUp {
    MadeUp::new()
        .status(1, 2)
        .counter_runs(6, 400)
        .status(400, 3)
        .status(600, 2)
        .counter_runs(700, 1000)
}

#[test]
fn a_recording_writes_the_brake_resistance_only_when_it_changes() {
    let recording = Recording::open(&two_drives().save("usb-drives")).unwrap();
    let device = FakeDevice::default();
    let mut usb = Usb::new(device.clone());
    play(recording, Speed::Max, &mut usb, None, |_, _| {}).unwrap();
    usb.release().unwrap();

    assert_eq!(
        device.brake_effects(),
        [OFF, BALANCED, OFF, BALANCED, OFF],
        "the last one is the release"
    );
    let reports = device.reports();
    let (last, others) = reports.split_last().unwrap();
    assert_eq!(*last, RELEASE);
    for report in others {
        assert_eq!(report[..3], [0x02, 0x0E, 0x40]);
        assert_eq!(report[11..22], report_off());
        assert_eq!((report[37], report[39]), (0x00, 0x04));
    }
}

fn report_off() -> [u8; 11] {
    let mut off = [0; 11];
    off[0] = 0x05;
    off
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

    assert_eq!(device.brake_effects(), [OFF, BALANCED, OFF]);
    assert_eq!(device.reports().last(), Some(&RELEASE));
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
