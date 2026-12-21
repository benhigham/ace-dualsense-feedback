//! Feeds a recording into the core as if ACE were running.

use std::io::{self, ErrorKind};
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::{Core, Settings, Status};

use crate::capture::Capture;
use crate::recorder::Recorder;
use crate::recording::Recording;
use crate::telemetry::{Latest, STEP};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// As fast as it was driven.
    Real,
    /// As fast as the computer can go.
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Complete,
    /// The end of the file is missing, so the drive went on for longer.
    CutOff,
}

/// Plays a whole recording into `capture`, calling `on_change` with the first status and then
/// whenever it changes. A `recorder` records it as if ACE were running.
pub fn play(
    mut recording: Recording,
    speed: Speed,
    capture: &mut Capture,
    recorder: Option<&Recorder>,
    mut on_change: impl FnMut(Duration, Status),
) -> io::Result<Ending> {
    let started = Instant::now();
    let settings = Settings::default();
    let mut core = Core::default();
    let mut latest = Latest::default();
    let mut tap = recorder.map(Recorder::tap);
    let mut shown = None;
    let mut now = Duration::ZERO;
    let mut ending = Ending::Complete;
    let mut read = || match recording.next_record() {
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => {
            ending = Ending::CutOff;
            Ok(None)
        }
        record => record,
    };
    let mut next = read()?;
    loop {
        while let Some(record) = next.take_if(|record| record.at <= now) {
            latest.update(record.content);
            if let Some(tap) = &mut tap {
                tap.record(record.at, &latest.pages());
            }
            next = read()?;
        }
        if speed == Speed::Real {
            thread::sleep((started + now).saturating_duration_since(Instant::now()));
        }
        let (status, frame) = core.step(now, &latest.pages(), &settings);
        capture.send(now, frame);
        if let Some(recorder) = recorder {
            recorder.follow(&status);
        }
        if shown != Some(status) {
            shown = Some(status);
            on_change(now, status);
        }
        if next.is_none() {
            return Ok(ending);
        }
        now += STEP;
    }
}
