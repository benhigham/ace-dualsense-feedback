//! Feeds a recording into the core as if ACE were running.

use std::io::{self, ErrorKind};
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::{Core, Pages, Settings, Status};

use crate::capture::Capture;
use crate::recording::{Content, PageKind, Recording};

/// About how often the controller reports, which sets the pace in live use.
const STEP: Duration = Duration::from_millis(4);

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

/// The latest telemetry in the recording so far.
#[derive(Default)]
struct Latest {
    ace_running: bool,
    physics: Option<Vec<u8>>,
    graphics: Option<Vec<u8>>,
    static_page: Option<Vec<u8>>,
}

impl Latest {
    fn update(&mut self, content: Content) {
        match content {
            Content::Page(kind, data) => *self.page(kind) = Some(data),
            Content::Event(text) => self.event(&text),
        }
    }

    fn event(&mut self, text: &str) {
        match text {
            "game process started or found" => self.ace_running = true,
            "game process exited" => self.ace_running = false,
            r"Local\acevo_pmf_physics closed by recorder" => self.physics = None,
            r"Local\acevo_pmf_graphics closed by recorder" => self.graphics = None,
            r"Local\acevo_pmf_static closed by recorder" => self.static_page = None,
            _ => {}
        }
    }

    fn page(&mut self, kind: PageKind) -> &mut Option<Vec<u8>> {
        match kind {
            PageKind::Physics => &mut self.physics,
            PageKind::Graphics => &mut self.graphics,
            PageKind::Static => &mut self.static_page,
        }
    }

    fn pages(&self) -> Pages<'_> {
        Pages {
            ace_running: self.ace_running,
            physics: self.physics.as_deref(),
            graphics: self.graphics.as_deref(),
            static_page: self.static_page.as_deref(),
        }
    }
}

/// Plays a whole recording into `capture`, calling `on_change` with the first status and then
/// whenever it changes.
pub fn play(
    mut recording: Recording,
    speed: Speed,
    capture: &mut Capture,
    mut on_change: impl FnMut(Duration, Status),
) -> io::Result<Ending> {
    let started = Instant::now();
    let settings = Settings::default();
    let mut core = Core::default();
    let mut latest = Latest::default();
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
            next = read()?;
        }
        if speed == Speed::Real {
            thread::sleep((started + now).saturating_duration_since(Instant::now()));
        }
        let (status, frame) = core.step(now, &latest.pages(), &settings);
        capture.send(now, frame);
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
