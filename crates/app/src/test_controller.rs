//! A stand-in for the DualSense, so that tests can run the whole app.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, Report};

use crate::telemetry::STEP;
use crate::usb::Device;

/// A file that gets every report the controller would. Neither trigger is ever pressed.
pub struct TestController {
    written: File,
    next_input: Instant,
}

impl TestController {
    /// It's connected if the file exists.
    pub fn find(path: &Path) -> io::Result<Self> {
        Ok(Self {
            written: File::options().append(true).open(path)?,
            next_input: Instant::now(),
        })
    }
}

impl Device for TestController {
    fn write(&mut self, report: &Report) -> io::Result<()> {
        self.written.write_all(report)
    }

    /// There's an input report as often as from the real one.
    fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>> {
        let until_next = self.next_input.saturating_duration_since(Instant::now());
        thread::sleep(until_next.min(wait));
        if until_next > wait {
            return Ok(None);
        }
        self.next_input = Instant::now() + STEP;
        let mut report = [0; INPUT_REPORT_SIZE];
        report[0] = 0x01;
        Ok(Some(report))
    }
}
