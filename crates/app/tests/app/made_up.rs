//! Made-up recordings in the recorder's `ACETREC1` format.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;

const PHYSICS: u8 = 0;
const GRAPHICS: u8 = 1;
const STATIC: u8 = 2;
const EVENT: u8 = 3;

pub struct MadeUp(Vec<u8>);

impl MadeUp {
    /// A recording with ACE already running. Its physics counter is still, so going live only leads
    /// to Driving after `counter_runs`.
    pub fn new() -> Self {
        let header = br#"{"label":"made-up","ticksPerSecond":1000}"#;
        let mut bytes = b"ACETREC1".to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend(header);
        Self(bytes)
            .event(0, "game process started or found")
            .counter(0, 1)
    }

    fn counter(self, ms: i64, counter: i32) -> Self {
        self.record(PHYSICS, ms, (counter, counter), &physics(counter))
    }

    /// Moves the physics counter on every 3 ms, as ACE does while driving.
    pub fn counter_runs(self, from_ms: i64, to_ms: i64) -> Self {
        (from_ms..to_ms)
            .step_by(3)
            .zip(2..)
            .fold(self, |made_up, (ms, counter)| made_up.counter(ms, counter))
    }

    /// As `counter_runs`, with ABS working and ACE's brake at a value.
    pub fn braking_on_abs(self, from_ms: i64, to_ms: i64, brake: f32) -> Self {
        (from_ms..to_ms)
            .step_by(3)
            .zip(from_ms as i32..)
            .fold(self, |made_up, (ms, counter)| {
                let mut page = physics(counter);
                page[8..12].copy_from_slice(&brake.to_le_bytes());
                page[252..256].copy_from_slice(&1_f32.to_le_bytes());
                made_up.record(PHYSICS, ms, (counter, counter), &page)
            })
    }

    pub fn event(self, ms: i64, text: &str) -> Self {
        self.record(EVENT, ms, (0, 0), text.as_bytes())
    }

    pub fn status(self, ms: i64, status: i32) -> Self {
        self.record(GRAPHICS, ms, (7, 7), &graphics(status))
    }

    /// A static page with `sm_version` and `ac_evo_version`.
    pub fn versions(self, ms: i64, format: &str, game: &str) -> Self {
        let mut page = vec![0; 4096];
        page[..format.len()].copy_from_slice(format.as_bytes());
        page[15..15 + game.len()].copy_from_slice(game.as_bytes());
        self.record(STATIC, ms, (0, 0), &page)
    }

    pub fn half_written_status(self, ms: i64, status: i32) -> Self {
        self.record(GRAPHICS, ms, (7, 8), &graphics(status))
    }

    pub fn record(mut self, kind: u8, ms: i64, counters: (i32, i32), data: &[u8]) -> Self {
        self.0.push(kind);
        self.0.extend(ms.to_le_bytes());
        self.0.extend(counters.0.to_le_bytes());
        self.0.extend(counters.1.to_le_bytes());
        self.0.extend((data.len() as u32).to_le_bytes());
        self.0.extend(data);
        self
    }

    pub fn uncompressed(self) -> Vec<u8> {
        self.0
    }

    pub fn save(self, name: &str) -> PathBuf {
        save(name, &gzip(&self.0))
    }
}

/// A physics page for a car standing still.
pub fn physics(counter: i32) -> Vec<u8> {
    let mut page = vec![0; 4096];
    page[..4].copy_from_slice(&counter.to_le_bytes());
    page
}

/// A graphics page with a status, and the car's name so that it passes the checks. Every other
/// value is 0, as for a car standing still in reverse.
pub fn graphics(status: i32) -> Vec<u8> {
    let mut page = vec![0; 8192];
    page[4..8].copy_from_slice(&status.to_le_bytes());
    let name = b"Made-up GT3";
    page[3086..3086 + name.len()].copy_from_slice(name);
    page
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// Saves a file for one test. Each test needs its own name, because tests run at the same time.
pub fn save(name: &str, bytes: &[u8]) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, bytes).unwrap();
    path
}
