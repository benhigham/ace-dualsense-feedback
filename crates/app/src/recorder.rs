//! Keeps the last 2 minutes of telemetry while the player has "Record a drive" on, so that they can
//! save it for a bug report.
//!
//! The telemetry only ever hands over a copy of each page that changed. One thread compresses them,
//! and another writes the file, so neither a busy computer nor a slow disk can hold it up.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind};
use std::mem;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use feedback_core::{Pages, Status, Unrecognised};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::{DeflateEncoder, GzEncoder};

use crate::recording::{Content, PageKind, Record, read_own_record, write_header, write_record};
use crate::telemetry::Latest;

/// How much of the drive is kept.
const KEEP: Duration = Duration::from_secs(2 * 60);

/// The drive is compressed in pieces this long, and forgotten one piece at a time.
const CHUNK: Duration = Duration::from_secs(1);

/// The parts of the graphics page that say who's driving: the IDs of the car in view and the
/// player's car, the driver's name and surname, and the ID of every car. They're zeroed before
/// anything is kept. If you change them, change `BLANKED` too.
const PRIVATE: [Range<usize>; 3] = [8..40, 3020..3086, 3940..4900];

/// What the file says was zeroed, in the same words as the prototype's `scrub.py`.
const BLANKED: &str = "graphics bytes 8 to 39, 3020 to 3085, 3940 to 4899";

/// How many changes can wait to be compressed. ACE makes about 450 a second, so this is several
/// seconds' worth, and at most about 25 MB.
const QUEUE: usize = 4096;

/// Why a recording wasn't saved.
#[derive(Debug)]
pub enum NotSaved {
    /// Blanking could have missed a name, because the layout may have moved.
    Unrecognised(Unrecognised),
    Nothing,
    Failed {
        folder: PathBuf,
        error: io::Error,
    },
}

impl fmt::Display for NotSaved {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Unrecognised(reason) => write!(
                f,
                "Not saved, because {reason}. The app couldn't be sure of leaving out your name."
            ),
            Self::Nothing => write!(
                f,
                "Nothing to save yet. The app only records while \"Record a drive\" is on and ACE is \
                 running."
            ),
            Self::Failed { folder, error } => {
                write!(f, "Couldn't save to {}: {error}", folder.display())
            }
        }
    }
}

/// Every clone of this is the same recorder.
#[derive(Clone)]
pub struct Recorder {
    folder: Arc<Path>,
    control: Arc<Mutex<Control>>,
    keeper: SyncSender<Message>,
    saves: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

/// Nothing holds this for longer than it takes to read or change it.
#[derive(Default)]
struct Control {
    on: bool,
    unrecognised: Option<Unrecognised>,
    /// Goes up whenever everything recorded so far has to be forgotten. Records carry it, so that
    /// any still on their way are forgotten too.
    drive: u64,
}

enum Message {
    Record {
        drive: u64,
        record: Record,
    },
    /// Asks for everything kept so far.
    Save(Sender<Vec<Arc<Chunk>>>),
    /// The drive may have to be forgotten, which every message checks.
    Check,
}

impl Recorder {
    /// A recorder that's off, and saves to this folder. It creates the folder when it's needed.
    pub fn new(folder: PathBuf) -> Self {
        let control = Arc::new(Mutex::new(Control::default()));
        let (keeper, messages) = mpsc::sync_channel(QUEUE);
        thread::spawn({
            let control = control.clone();
            move || keep(&messages, &control)
        });
        Self {
            folder: folder.into(),
            control,
            keeper,
            saves: Arc::default(),
        }
    }

    /// Starts recording, or stops and forgets what was recorded.
    pub fn set_on(&self, on: bool) {
        let was_on = mem::replace(&mut self.control.lock().unwrap().on, on);
        if on != was_on {
            self.forget();
        }
    }

    pub fn is_on(&self) -> bool {
        self.control.lock().unwrap().on
    }

    /// Tells the recorder what the core made of the telemetry. While it's unrecognised, nothing is
    /// recorded. What came before is forgotten, because it may have been wrong for a while before
    /// the core could tell.
    pub fn follow(&self, status: &Status) {
        let unrecognised = status.unrecognised;
        let was = mem::replace(&mut self.control.lock().unwrap().unrecognised, unrecognised);
        if unrecognised.is_some() && was.is_none() {
            self.forget();
        }
    }

    fn forget(&self) {
        self.control.lock().unwrap().drive += 1;
        // If there's no room, the messages already waiting do the same.
        let _ = self.keeper.try_send(Message::Check);
    }

    /// Where a source of telemetry hands over what it reads. Only one is used at a time, and a new
    /// one starts a new drive.
    pub fn tap(&self) -> Tap {
        self.forget();
        Tap {
            recorder: self.clone(),
            drive: 0,
            sent: Latest::default(),
            blanked: Vec::new(),
        }
    }

    /// Saves what's kept to a new file, then calls `done` from another thread. It never waits.
    pub fn save(&self, done: impl FnOnce(Result<PathBuf, NotSaved>) + Send + 'static) {
        let recorder = self.clone();
        let save = thread::spawn(move || done(recorder.save_now()));
        self.saves.lock().unwrap().push(save);
    }

    /// Waits for any saves that haven't finished, so that quitting doesn't cut a file short.
    pub fn finish_saving(&self) {
        let saves = mem::take(&mut *self.saves.lock().unwrap());
        for save in saves {
            // A panic has already been printed.
            let _ = save.join();
        }
    }

    fn save_now(&self) -> Result<PathBuf, NotSaved> {
        self.check_recognised()?;
        let (sender, chunks) = mpsc::channel();
        // If the other thread has panicked, nothing is kept any more.
        let _ = self.keeper.send(Message::Save(sender));
        let chunks = chunks.recv().unwrap_or_default();
        if !chunks.iter().any(|chunk| chunk.has_pages) {
            return Err(NotSaved::Nothing);
        }
        let failed = |error| NotSaved::Failed {
            folder: self.folder.to_path_buf(),
            error,
        };
        let (path, file) = new_file(&self.folder).map_err(failed)?;
        write_chunks(file, &chunks)
            .map_err(failed)
            // The core may only have been able to tell by now.
            .and_then(|()| self.check_recognised())
            .inspect_err(|_| {
                // There's nothing more to do if this fails too, and `error` already says why.
                let _ = fs::remove_file(&path);
            })?;
        Ok(path)
    }

    fn check_recognised(&self) -> Result<(), NotSaved> {
        match self.control.lock().unwrap().unrecognised {
            Some(reason) => Err(NotSaved::Unrecognised(reason)),
            None => Ok(()),
        }
    }
}

/// Creates the first of `drive-1.acetrec`, `drive-2.acetrec` and so on that isn't there yet.
fn new_file(folder: &Path) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(folder)?;
    let mut number = 1;
    loop {
        let path = folder.join(format!("drive-{number}.acetrec"));
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// Takes telemetry from one source, and passes on what has changed.
pub struct Tap {
    recorder: Recorder,
    /// Which drive `sent` belongs to.
    drive: u64,
    /// What the recorder has been told so far.
    sent: Latest,
    /// Kept only so that its memory is reused.
    blanked: Vec<u8>,
}

/// What to do when the changes come faster than they can be compressed.
#[derive(Clone, Copy)]
enum Behind {
    Wait,
    Skip,
}

impl Tap {
    /// Records the pages as they are at `at`, if the recorder is on. If it can't keep up, this
    /// waits, so it's only for playback.
    pub fn record(&mut self, at: Duration, pages: &Pages) {
        self.pass_on(at, pages, Behind::Wait);
    }

    /// The same, but it never waits, so it's safe for live telemetry. If the recorder is several
    /// seconds behind, changes are skipped, and the first one after that catches up.
    pub fn offer(&mut self, at: Duration, pages: &Pages) {
        self.pass_on(at, pages, Behind::Skip);
    }

    fn pass_on(&mut self, at: Duration, pages: &Pages, behind: Behind) {
        let drive = {
            let control = self.recorder.control.lock().unwrap();
            if !control.on || control.unrecognised.is_some() {
                return;
            }
            control.drive
        };
        if self.drive != drive {
            self.drive = drive;
            self.sent = Latest::default();
        }

        // Any pages left behind are from the ACE that closed, and nothing has checked them since.
        let closed = Pages::default();
        let pages = if pages.ace_running { pages } else { &closed };
        if pages.ace_running != self.sent.ace_running {
            let content = match pages.ace_running {
                true => Content::AceStarted,
                false => Content::AceExited,
            };
            self.send(at, content, behind);
        }
        for (kind, page) in [
            (PageKind::Graphics, pages.graphics),
            (PageKind::Physics, pages.physics),
            (PageKind::Static, pages.static_page),
        ] {
            let Some(page) = page else {
                if self.sent.page(kind).is_some() {
                    self.send(at, Content::PageClosed(kind), behind);
                }
                continue;
            };
            self.blanked.clear();
            self.blanked.extend(page);
            if kind == PageKind::Graphics {
                blank(&mut self.blanked);
            }
            if self.sent.page(kind).as_ref() != Some(&self.blanked) {
                let page = self.blanked.clone();
                self.send(at, Content::Page(kind, page), behind);
            }
        }
    }

    /// `sent` only changes if this succeeds, so anything skipped is still a change the next time.
    fn send(&mut self, at: Duration, content: Content, behind: Behind) {
        let message = Message::Record {
            drive: self.drive,
            record: Record {
                at,
                content: content.clone(),
            },
        };
        let sent = match behind {
            Behind::Wait => self.recorder.keeper.send(message).is_ok(),
            Behind::Skip => self.recorder.keeper.try_send(message).is_ok(),
        };
        if sent {
            self.sent.update(content);
        }
    }
}

fn blank(graphics: &mut [u8]) {
    for Range { start, end } in PRIVATE {
        // A page that's too small is unrecognised, but the core may not have seen it yet.
        let end = end.min(graphics.len());
        if let Some(private) = graphics.get_mut(start..end) {
            private.fill(0);
        }
    }
}

/// Compresses the telemetry as it arrives, until every `Recorder` and `Tap` has gone.
fn keep(messages: &Receiver<Message>, control: &Mutex<Control>) {
    let mut kept = Kept::default();
    for message in messages {
        let current = control.lock().unwrap().drive;
        if kept.drive != current {
            kept = Kept {
                drive: current,
                ..Kept::default()
            };
        }
        match message {
            Message::Record { drive, record } if drive == current => kept.add(record),
            Message::Record { .. } | Message::Check => {}
            Message::Save(reply) => {
                // It fails if nobody is waiting for it any more.
                let _ = reply.send(kept.chunks());
            }
        }
    }
}

#[derive(Default)]
struct Kept {
    drive: u64,
    /// The latest pages.
    now: Latest,
    chunks: VecDeque<Arc<Chunk>>,
    open: Option<OpenChunk>,
}

/// A second or so of the drive.
struct Chunk {
    /// When its first record came.
    start: Duration,
    /// The pages just before that, so that a recording can start here.
    before: Latest,
    /// Its records, compressed.
    records: Vec<u8>,
    /// Whether there's a page in it, from before or among its records.
    has_pages: bool,
}

struct OpenChunk {
    start: Duration,
    before: Latest,
    records: DeflateEncoder<Vec<u8>>,
    has_pages: bool,
}

const MEMORY: &str = "writing to memory can't fail";

impl Kept {
    fn add(&mut self, record: Record) {
        let age = |start| record.at.saturating_sub(start);
        if (self.open.as_ref()).is_some_and(|open| age(open.start) >= CHUNK) {
            self.close_chunk();
        }
        while (self.chunks.front()).is_some_and(|chunk| age(chunk.start) > KEEP) {
            self.chunks.pop_front();
        }
        let open = self.open.get_or_insert_with(|| OpenChunk {
            start: record.at,
            before: self.now.clone(),
            records: DeflateEncoder::new(Vec::new(), Compression::fast()),
            has_pages: self.now.pages().any_open(),
        });
        open.has_pages |= matches!(record.content, Content::Page(..));
        write_record(&mut open.records, &record).expect(MEMORY);
        self.now.update(record.content);
    }

    fn close_chunk(&mut self) {
        if let Some(open) = self.open.take() {
            let mut records = open.records.finish().expect(MEMORY);
            records.shrink_to_fit();
            self.chunks.push_back(Arc::new(Chunk {
                start: open.start,
                before: open.before,
                records,
                has_pages: open.has_pages,
            }));
        }
    }

    fn chunks(&mut self) -> Vec<Arc<Chunk>> {
        self.close_chunk();
        self.chunks.iter().cloned().collect()
    }
}

/// Writes a recording that starts with the pages as they were at the first chunk, at time 0.
fn write_chunks(file: File, chunks: &[Arc<Chunk>]) -> io::Result<()> {
    let mut out = GzEncoder::new(BufWriter::new(file), Compression::default());
    write_header(&mut out, BLANKED)?;
    let first = &chunks[0];
    for content in first.before.contents() {
        let at = Duration::ZERO;
        write_record(&mut out, &Record { at, content })?;
    }
    for chunk in chunks {
        let mut records = DeflateDecoder::new(&*chunk.records);
        while let Some(mut record) = read_own_record(&mut records)? {
            record.at = record.at.saturating_sub(first.start);
            write_record(&mut out, &record)?;
        }
    }
    let file = out.finish()?.into_inner()?;
    // Some disks only say that they're full now.
    file.sync_all()
}
