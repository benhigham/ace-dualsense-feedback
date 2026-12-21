//! Recording while something plays, then playing what was saved.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use ace_dualsense_feedback::capture::Capture;
use ace_dualsense_feedback::playback::{Ending, Speed, play};
use ace_dualsense_feedback::recorder::{NotSaved, Recorder, Tap};
use ace_dualsense_feedback::recording::{Content, PageKind, Recording};
use feedback_core::Pages;
use feedback_core::State::{Driving, Idle, Resuming};
use flate2::read::GzDecoder;

use crate::made_up::{self, MadeUp};
use crate::{play_all, states};

/// An empty folder for one test. Each test needs its own name.
pub fn empty_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).unwrap();
    folder
}

pub fn recorder(folder: &Path) -> Recorder {
    let recorder = Recorder::new(folder.to_owned());
    recorder.set_on(true);
    recorder
}

pub fn record(path: &Path, recorder: &Recorder) {
    let recording = Recording::open(path).unwrap();
    let mut capture = Capture::default();
    play(
        recording,
        Speed::Max,
        &mut capture,
        Some(recorder),
        |_, _| {},
    )
    .unwrap();
}

pub fn save(recorder: &Recorder) -> Result<PathBuf, NotSaved> {
    let (sender, result) = mpsc::channel();
    recorder.save(move |saved| sender.send(saved).unwrap());
    result.recv_timeout(Duration::from_secs(60)).unwrap()
}

#[test]
fn a_saved_recording_plays_back_like_the_original() {
    let original = MadeUp::new()
        .versions(0, "1.0", "0.10.1")
        .status(1, 2)
        .counter_runs(6, 1500)
        .status(1500, 3)
        .event(1800, r"Local\acevo_pmf_physics closed by recorder")
        .event(1900, "game process exited")
        .event(2000, "recorder stopped")
        .save("recorder-original");
    let recorder = recorder(&empty_folder("recorder-plays-back"));
    record(&original, &recorder);
    let saved = save(&recorder).unwrap();

    let (changes, _, ending) = play_all(&saved);
    assert_eq!(ending, Ending::Complete);
    assert_eq!(changes, play_all(&original).0);
    assert_eq!(
        states(&changes),
        [(0, Idle), (4, Resuming), (8, Driving), (1500, Idle)]
    );
}

/// Hands over a drive with a physics frame every 10 ms, between these times.
fn drive(tap: &mut Tap, from_ms: u64, to_ms: u64) {
    let graphics = made_up::graphics(2);
    for ms in (from_ms..to_ms).step_by(10) {
        let physics = made_up::physics(ms as i32 + 1);
        let pages = Pages {
            ace_running: true,
            physics: Some(&physics),
            graphics: Some(&graphics),
            static_page: None,
        };
        tap.record(Duration::from_millis(ms), &pages);
    }
}

fn uncompressed(path: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut file = GzDecoder::new(File::open(path).unwrap());
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

/// The time of each physics frame in a saved recording, and its counter.
pub fn frames(path: &Path) -> Vec<(Duration, i32)> {
    let mut recording = Recording::open(path).unwrap();
    let mut frames = Vec::new();
    while let Some(record) = recording.next_record().unwrap() {
        if let Content::Page(PageKind::Physics, page) = record.content {
            let counter = i32::from_le_bytes(page[..4].try_into().unwrap());
            frames.push((record.at, counter));
        }
    }
    frames
}

#[test]
fn only_the_last_2_minutes_are_kept() {
    let recorder = recorder(&empty_folder("recorder-2-minutes"));
    drive(&mut recorder.tap(), 0, 300_000);
    let saved = save(&recorder).unwrap();

    let mut frames = frames(&saved);
    // The first is the page as it already was, so that playback starts with it.
    let (at, counter) = frames.remove(0);
    assert_eq!((at, counter + 10), (Duration::ZERO, frames[0].1));
    let (last, counter) = *frames.last().unwrap();
    assert_eq!(counter, 299_991);
    assert!(
        (118.0..=120.0).contains(&last.as_secs_f64()),
        "it lasts {last:?}"
    );
    assert!(
        frames.is_sorted_by(|a, b| b.1 - a.1 == 10),
        "frames missing"
    );
}

#[test]
fn a_recording_that_starts_mid_drive_is_driving_from_the_start() {
    let recorder = recorder(&empty_folder("recorder-mid-drive"));
    drive(&mut recorder.tap(), 0, 130_000);
    let (changes, ..) = play_all(&save(&recorder).unwrap());
    assert_eq!(states(&changes), [(0, Resuming), (12, Driving)]);

    recorder.set_on(false);
    let mut tap = recorder.tap();
    drive(&mut tap, 0, 5_000);
    recorder.set_on(true);
    drive(&mut tap, 5_000, 10_000);
    let (changes, ..) = play_all(&save(&recorder).unwrap());
    assert_eq!(states(&changes), [(0, Resuming), (12, Driving)]);
}

#[test]
fn names_and_ids_are_never_saved() {
    // The parts of the graphics page that say who's driving, from the ticket.
    let private = [8..40, 3020..3086, 3940..4900];
    let is_private = |at: &usize| private.iter().any(|range| range.contains(at));
    let mut graphics = made_up::graphics(2);
    let (names, ids) = ([&b"Ada-Maria"[..], b"Lovelace"], [b"ID-FOCUS", b"ID-MINE1"]);
    for range in private.clone() {
        graphics[range].fill(b'?');
    }
    graphics[3020..3029].copy_from_slice(names[0]);
    graphics[3053..3061].copy_from_slice(names[1]);
    graphics[8..16].copy_from_slice(ids[0]);
    graphics[32..40].copy_from_slice(ids[1]);
    for (id, bytes) in graphics[3940..4900].chunks_mut(16).enumerate() {
        bytes.copy_from_slice(format!("ID-OF-CAR-{id:06}").as_bytes());
    }
    // Everything else has to survive, right up to the edges.
    for at in [7, 40, 3019, 3939, 4900, 8191] {
        graphics[at] = 99;
    }

    let recorder = recorder(&empty_folder("recorder-private"));
    let mut tap = recorder.tap();
    let mut record = |ms, graphics: &[u8]| {
        let physics = made_up::physics(ms as i32);
        let pages = Pages {
            ace_running: true,
            physics: Some(&physics),
            graphics: Some(graphics),
            static_page: None,
        };
        tap.record(Duration::from_millis(ms), &pages);
    };
    // Once as the pages that a recording starts with, once as a change.
    record(0, &graphics);
    graphics[4000] = b'!';
    graphics[5000] = 1;
    record(2_000, &graphics);
    let saved = save(&recorder).unwrap();

    let bytes = uncompressed(&saved);
    let contains = |wanted: &[u8]| bytes.windows(wanted.len()).any(|bytes| bytes == wanted);
    assert!(contains(b"Made-up GT3"), "the car's name is fine");
    for secret in [&b"Ada"[..], b"Lovelace", b"ID-"] {
        assert!(!contains(secret), "{}", String::from_utf8_lossy(secret));
    }
    let mut recording = Recording::open(&saved).unwrap();
    let mut last = None;
    while let Some(record) = recording.next_record().unwrap() {
        if let Content::Page(PageKind::Graphics, page) = record.content {
            last = Some(page);
        }
    }
    let expected: Vec<_> = (graphics.iter().enumerate())
        .map(|(at, &byte)| if is_private(&at) { 0 } else { byte })
        .collect();
    assert!(last.unwrap() == expected);
}

#[test]
fn the_header_says_nothing_about_the_player_or_their_pc() {
    let folder = empty_folder("recorder-header");
    let recorder = recorder(&folder);
    drive(&mut recorder.tap(), 0, 1_000);
    let bytes = uncompressed(&save(&recorder).unwrap());
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let header: serde_json::Value = serde_json::from_slice(&bytes[12..12 + length]).unwrap();
    let expected = serde_json::json!({
        "label": "drive",
        "appVersion": env!("CARGO_PKG_VERSION"),
        "ticksPerSecond": 1_000_000_000,
        "blanked": "graphics bytes 8 to 39, 3020 to 3085, 3940 to 4899",
    });
    assert_eq!(header, expected);
}

#[test]
fn nothing_is_saved_unless_something_was_recorded() {
    let folder = empty_folder("recorder-nothing");
    let recorder = Recorder::new(folder.clone());
    let assert_nothing = |when| {
        let result = save(&recorder);
        assert!(
            matches!(result, Err(NotSaved::Nothing)),
            "{when}: {result:?}"
        );
    };
    drive(&mut recorder.tap(), 0, 1_000);
    assert_nothing("it's off to begin with");

    recorder.set_on(true);
    assert_nothing("ACE hasn't been read yet");
    let no_pages = Pages {
        ace_running: true,
        ..Pages::default()
    };
    recorder.tap().record(Duration::ZERO, &no_pages);
    assert_nothing("ACE has no pages yet");

    drive(&mut recorder.tap(), 0, 1_000);
    recorder.set_on(false);
    assert_nothing("turning it off forgets the drive");
    recorder.set_on(true);
    assert_nothing("turning it back on doesn't bring it back");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
}

#[test]
fn unrecognised_telemetry_is_never_saved_even_after_ace_closes() {
    let folder = empty_folder("recorder-unrecognised");
    let recorder = recorder(&folder);
    let drive = || {
        MadeUp::new()
            .versions(0, "1.0", "0.12")
            .status(1, 2)
            .counter_runs(6, 500)
            .versions(500, "2.0", "0.12")
            .counter_runs(503, 1000)
    };
    record(&drive().save("recorder-unrecognised-open"), &recorder);
    let result = save(&recorder);
    assert!(
        matches!(result, Err(NotSaved::Unrecognised(_))),
        "{result:?}"
    );
    let reason = result.unwrap_err().to_string();
    assert!(
        reason.contains("ACE's telemetry format is 2.0, not 1.0"),
        "{reason}"
    );

    // Its pages can stay open for a while after it closes.
    let closed = drive()
        .event(1000, "game process exited")
        .event(1100, "recorder stopped");
    record(&closed.save("recorder-unrecognised-closed"), &recorder);
    let result = save(&recorder);
    assert!(matches!(result, Err(NotSaved::Nothing)), "{result:?}");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);

    let restarted = drive()
        .event(1000, "game process exited")
        .event(1000, r"Local\acevo_pmf_static closed by recorder")
        .event(1100, "game process started or found")
        .versions(1100, "1.0", "0.10.1")
        .counter_runs(1106, 1500);
    record(
        &restarted.save("recorder-unrecognised-restarted"),
        &recorder,
    );
    let saved = save(&recorder).unwrap();
    assert!(
        !uncompressed(&saved)
            .windows(4)
            .any(|bytes| bytes == b"0.12")
    );
}

#[test]
fn saving_again_never_replaces_a_file() {
    let folder = empty_folder("recorder-twice");
    let recorder = recorder(&folder);
    let mut tap = recorder.tap();
    drive(&mut tap, 0, 1_000);
    let first = save(&recorder).unwrap();
    let before = fs::read(&first).unwrap();
    drive(&mut tap, 1_000, 2_000);
    let second = save(&recorder).unwrap();
    assert_ne!(first, second);
    assert!(fs::read(&first).unwrap() == before);
    assert_eq!(frames(&second).len(), 200, "it has the whole drive");
}

#[test]
fn says_so_when_the_folder_cannot_be_written_to_and_keeps_recording() {
    let folder = empty_folder("recorder-no-folder").join("in the way");
    fs::write(&folder, "a file where the folder should be").unwrap();
    let recorder = recorder(&folder);
    let mut tap = recorder.tap();
    drive(&mut tap, 0, 1_000);
    let result = save(&recorder);
    assert!(matches!(result, Err(NotSaved::Failed { .. })), "{result:?}");
    let reason = result.unwrap_err().to_string();
    assert!(reason.contains(folder.to_str().unwrap()), "{reason}");

    fs::remove_file(&folder).unwrap();
    drive(&mut tap, 1_000, 2_000);
    assert_eq!(frames(&save(&recorder).unwrap()).len(), 200);
}

#[test]
fn a_recorder_that_falls_behind_catches_up_with_the_latest_pages() {
    let recorder = recorder(&empty_folder("recorder-behind"));
    let mut tap = recorder.tap();
    // Hard to compress, and ready in advance, so that they come much faster than they can be kept.
    let mut noise = 1_u32;
    let mut noisy_pages = vec![made_up::physics(0); 16];
    for byte in noisy_pages.iter_mut().flat_map(|page| &mut page[4..]) {
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (noise >> 24) as u8;
    }
    let mut graphics = made_up::graphics(2);
    let mut offer = |counter: i32, graphics: &[u8]| {
        let physics = &mut noisy_pages[counter as usize % 16];
        physics[..4].copy_from_slice(&counter.to_le_bytes());
        let pages = Pages {
            ace_running: true,
            physics: Some(physics),
            graphics: Some(graphics),
            static_page: None,
        };
        tap.offer(Duration::from_micros(counter as u64), &pages);
    };
    for counter in 0..50_000_i32 {
        graphics[100..104].copy_from_slice(&counter.to_le_bytes());
        offer(counter, &graphics);
    }
    // By the time this returns, it has caught up.
    let behind = frames(&save(&recorder).unwrap());
    assert!(behind.len() < 50_000, "it kept up");

    // The graphics page is the same as last time, but the recorder had no room for it then.
    offer(50_000, &graphics);
    let mut recording = Recording::open(&save(&recorder).unwrap()).unwrap();
    let mut last = (Vec::new(), Vec::new());
    while let Some(record) = recording.next_record().unwrap() {
        match record.content {
            Content::Page(PageKind::Physics, page) => last.0 = page[..4].to_vec(),
            Content::Page(PageKind::Graphics, page) => last.1 = page[100..104].to_vec(),
            _ => {}
        }
    }
    let expected = [50_000_i32, 49_999].map(|counter| counter.to_le_bytes().to_vec());
    assert_eq!([last.0, last.1], expected);
}
