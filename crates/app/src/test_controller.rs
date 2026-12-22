//! A stand-in for the DualSense, so that tests can run the whole app.

use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, Report};

use crate::controller::{Id, Ports};
use crate::telemetry::STEP;
use crate::usb::Device;

/// A file that gets every report the controller would. Neither trigger is ever pressed.
pub struct TestController {
    path: PathBuf,
    written: File,
    next_input: Instant,
}

impl TestController {
    fn check_connected(&self) -> io::Result<()> {
        match self.path.exists() {
            true => Ok(()),
            false => Err(io::Error::other("unplugged")),
        }
    }
}

/// Where to look for it. It's connected while its file is there.
pub struct TestPort(pub PathBuf);

impl Ports for TestPort {
    type Device = TestController;

    fn connected(&mut self) -> io::Result<Vec<Id>> {
        Ok(match self.0.exists() {
            true => vec![Id(c"test".to_owned())],
            false => vec![],
        })
    }

    fn open(&mut self, _: &Id) -> io::Result<TestController> {
        Ok(TestController {
            path: self.0.clone(),
            written: File::options().append(true).open(&self.0)?,
            next_input: Instant::now(),
        })
    }
}

impl Device for TestController {
    fn write(&mut self, report: &Report) -> io::Result<()> {
        self.check_connected()?;
        self.written.write_all(report)
    }

    /// There's an input report as often as from the real one.
    fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>> {
        self.check_connected()?;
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
