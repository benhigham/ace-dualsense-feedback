//! A stand-in for the controller, for the tests that run the app's code themselves.

use std::array;
use std::collections::VecDeque;
use std::ffi::CStr;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use ace_dualsense_feedback::controller::{Controller, Id, Ports};
use ace_dualsense_feedback::usb::Device;
use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, Report};

pub const OFF: Effects = [Effect::Held([0; 10]); 2];
/// The trigger prototype's zones.
pub const BALANCED: Effects = [
    Effect::Held([3, 3, 4, 4, 4, 5, 5, 6, 7, 8]),
    Effect::Held([2, 2, 2, 2, 3, 3, 3, 3, 4, 5]),
];

/// A controller that remembers the reports it gets.
#[derive(Clone, Default)]
pub struct FakeDevice {
    pub reports: Arc<Mutex<Vec<Report>>>,
    /// How many reports it takes before it's unplugged.
    pub unplugged_after: Option<usize>,
    /// Whether its cable is out.
    pub unplugged: Arc<AtomicBool>,
    /// Whether it refuses every report for now.
    pub refusing: Arc<AtomicBool>,
    /// How long each report takes to write.
    pub write_takes: Duration,
    /// Its input reports that haven't been read yet, oldest first, and what says that there are
    /// more.
    pub input: Arc<(Mutex<VecDeque<InputReport>>, Condvar)>,
    pub tags: Arc<Mutex<Tags>>,
}

/// The computer's USB ports, with a controller at the end of each cable. Windows can list them in
/// any order.
#[derive(Clone, Default)]
pub struct FakePorts(pub Arc<Mutex<Vec<(&'static CStr, FakeDevice)>>>);

impl FakePorts {
    pub fn with(device: &FakeDevice) -> Self {
        Self(Arc::new(Mutex::new(vec![(c"only", device.clone())])))
    }

    pub fn controller(&self) -> Controller<FakeDevice> {
        Controller::new(self.clone())
    }
}

impl Ports for FakePorts {
    type Device = FakeDevice;

    fn connected(&mut self) -> io::Result<Vec<Id>> {
        let ports = self.0.lock().unwrap();
        let connected = (ports.iter()).filter(|(_, device)| !device.unplugged.load(Relaxed));
        Ok(connected.map(|(id, _)| Id((*id).to_owned())).collect())
    }

    fn open(&mut self, id: &Id) -> io::Result<FakeDevice> {
        let ports = self.0.lock().unwrap();
        let found = ports.iter().find(|(port, _)| *port == id.0.as_c_str());
        Ok(found.unwrap().1.clone())
    }
}

/// Bytes 33 to 36 of the reports it gets, which its input reports have in bytes 44 to 47.
#[derive(Default)]
pub struct Tags {
    /// From the last report, whichever program wrote it.
    latest: [u8; 4],
    /// The ones it had at the last few input reports, oldest first.
    earlier: VecDeque<[u8; 4]>,
}

/// How many input reports it takes for a tag to come back. They're 4 ms apart, so this is 16 ms.
const ECHO_LAG: usize = 4;

impl FakeDevice {
    pub fn reports(&self) -> Vec<Report> {
        self.reports.lock().unwrap().clone()
    }

    /// What each report has the triggers do.
    pub fn effects(&self) -> Vec<Effects> {
        self.reports().iter().map(effects).collect()
    }

    /// Adds an input report with the triggers pressed this far, out of 255.
    pub fn press(&self, brake: u8, throttle: u8) {
        let mut report = [0; INPUT_REPORT_SIZE];
        report[0] = 0x01;
        report[5..7].copy_from_slice(&[brake, throttle]);
        report[44..48].copy_from_slice(&self.tags.lock().unwrap().echo());
        let (input, more) = &*self.input;
        input.lock().unwrap().push_back(report);
        more.notify_all();
    }

    pub fn unplug(&self) {
        self.unplugged.store(true, Relaxed);
    }

    /// Puts its cable back in. Its triggers are loose, and it has forgotten what it was told.
    pub fn plug_in(&self) {
        self.input.0.lock().unwrap().clear();
        *self.tags.lock().unwrap() = Tags::default();
        self.unplugged.store(false, Relaxed);
    }

    /// Has another program write a report with this tag, which most leave at 0.
    pub fn written_by_another(&self, tag: [u8; 4]) {
        self.tags.lock().unwrap().latest = tag;
    }
}

impl Tags {
    fn echo(&mut self) -> [u8; 4] {
        self.earlier.push_back(self.latest);
        match self.earlier.len() > ECHO_LAG {
            true => self.earlier.pop_front().unwrap(),
            false => [0; 4],
        }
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

impl Device for FakeDevice {
    fn write(&mut self, report: &Report) -> io::Result<()> {
        thread::sleep(self.write_takes);
        if self.refusing.load(Relaxed) {
            return Err(io::Error::other("refused"));
        }
        let mut reports = self.reports.lock().unwrap();
        if self.unplugged_after == Some(reports.len()) {
            self.unplug();
        }
        if self.unplugged.load(Relaxed) {
            return Err(io::Error::other("unplugged"));
        }
        reports.push(*report);
        self.tags
            .lock()
            .unwrap()
            .latest
            .copy_from_slice(&report[33..37]);
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>> {
        let (input, more) = &*self.input;
        let input = input.lock().unwrap();
        let (mut input, _) =
            (more.wait_timeout_while(input, wait, |input| input.is_empty())).unwrap();
        if self.unplugged.load(Relaxed) {
            return Err(io::Error::other("unplugged"));
        }
        Ok(input.pop_front())
    }
}
