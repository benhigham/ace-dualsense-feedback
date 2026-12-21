//! How much memory recording takes. It counts every allocation, so nothing else can run in here.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc;
use std::time::Duration;

use ace_dualsense_feedback::recorder::{Recorder, Tap};
use feedback_core::{Pages, Status};

struct Counting;

static IN_USE: AtomicUsize = AtomicUsize::new(0);

// SAFETY: it passes every call on to the system's allocator unchanged, and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        IN_USE.fetch_add(layout.size(), Relaxed);
        // SAFETY: the caller keeps to the same rules.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, memory: *mut u8, layout: Layout) {
        IN_USE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: the memory came from `alloc`, with this layout.
        unsafe { System.dealloc(memory, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MB: usize = 1_000_000;

/// Drives from one minute to another, with pages as big as ACE's, as often as ACE writes them.
/// Returns the most memory in use at any time.
fn drive(tap: &mut Tap, minutes: std::ops::Range<u64>) -> usize {
    let (mut physics, mut graphics) = (vec![0; 4096], vec![0; 8192]);
    let mut noise = 1_u32;
    let mut most = 0;
    for ms in (minutes.start * 60_000..minutes.end * 60_000).step_by(3) {
        // About as much changes in each frame as in a real one.
        for value in physics[..320].iter_mut().step_by(4) {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *value = (noise >> 24) as u8;
        }
        if ms % 9 == 0 {
            graphics[40..48].copy_from_slice(&ms.to_le_bytes());
        }
        let pages = Pages {
            ace_running: true,
            physics: Some(&physics),
            graphics: Some(&graphics),
            static_page: None,
        };
        tap.record(Duration::from_millis(ms), &pages);
        most = most.max(IN_USE.load(Relaxed));
    }
    most
}

#[test]
fn a_long_drive_takes_no_more_memory_than_a_short_one() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("memory");
    let _ = std::fs::remove_dir_all(&folder);
    let recorder = Recorder::new(folder);
    recorder.set_on(true);
    recorder.follow(&Status {
        ace_running: true,
        layout_checked: true,
        ..Status::default()
    });
    let before = IN_USE.load(Relaxed);
    // Saving waits until everything has been compressed, so the queue isn't counted.
    let kept = || {
        let (sender, saved) = mpsc::channel();
        recorder.save(move |result| sender.send(result.unwrap()).unwrap());
        let file = saved.recv().unwrap();
        recorder.finish_saving();
        let size = std::fs::metadata(file).unwrap().len();
        (IN_USE.load(Relaxed) - before, size)
    };

    let mut tap = recorder.tap();
    let most_early = drive(&mut tap, 0..3);
    let (early, size) = kept();
    let most_late = drive(&mut tap, 3..8);
    let (late, _) = kept();

    // 2 minutes of these pages, uncompressed.
    let raw = 2 * 60 * (333 * 4096 + 111 * 8192);
    println!(
        "{} MB raw, {} MB saved, {} then {} MB kept, {} then {} MB at most",
        raw / MB,
        size as usize / MB,
        early / MB,
        late / MB,
        most_early / MB,
        most_late / MB
    );
    assert!(late < early + early / 10, "{early} grew to {late}");
    assert!(late < raw / 5, "{late} of {raw}");
    assert!(most_early.max(most_late) < raw / 3, "{most_late} of {raw}");

    recorder.set_on(false);
    // This one finds nothing, but it waits until the drive has been forgotten.
    let (sender, saved) = mpsc::channel();
    recorder.save(move |result| sender.send(result.is_err()).unwrap());
    assert!(saved.recv().unwrap());
    recorder.finish_saving();
    let off = IN_USE.load(Relaxed).saturating_sub(before);
    assert!(off < early / 10, "{off} still in use once it's off");
}
