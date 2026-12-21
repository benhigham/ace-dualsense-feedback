//! Keeps the last 2 minutes of telemetry while the player has "Record a drive" on, so that they can
//! save it for a bug report.
//!
//! Live telemetry only ever hands over a copy of each page that changed. One thread compresses
//! them, and another writes the file, so neither a busy computer nor a slow disk can hold it up.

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
use memchr::memmem::Finder;

use crate::recording::{Content, PageKind, Record, read_own_record, write_header, write_record};
use crate::telemetry::Latest;

/// How much of the drive is kept, counting back from the last change and not from now. That way, the
/// player can quit ACE and still save the drive much later.
const KEEP: Duration = Duration::from_secs(2 * 60);

/// The drive is compressed in pieces this long, and forgotten one piece at a time.
const CHUNK: Duration = Duration::from_secs(1);

/// The parts of the graphics page that say who's driving: the IDs of the car in view and the
/// player's car, the driver's name and surname, and the ID of every car. They're zeroed before
/// anything is kept.
const PRIVATE: [Range<usize>; 3] = [8..40, 3020..3086, 3940..4900];

/// Where the player's own car ID is in the graphics page, among `PRIVATE`.
const PLAYER_ID: Range<usize> = 24..40;

/// Half of a car ID. Either half could say who the player is, so each is looked for by itself.
type HalfId = [u8; 8];

/// How many changes can wait to be compressed. ACE makes about 450 a second, so this is several
/// seconds' worth, and at most about 25 MB.
const QUEUE: usize = 4096;

/// Why a recording wasn't saved.
#[derive(Debug)]
pub enum NotSaved {
    /// Blanking could have missed a name, because the layout may have moved.
    Unrecognised(Unrecognised),
    /// The same, because the checks haven't had a chance to pass yet.
    Unchecked,
    /// The player's car ID is somewhere that isn't blanked.
    IdLeft,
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
            Self::Unchecked => write!(
                f,
                "Not saved, because the app hasn't checked this version of ACE yet, and couldn't \
                 be sure of leaving out your name. Drive for a few seconds, then try again."
            ),
            Self::IdLeft => write!(
                f,
                "Not saved, because your car's ID was somewhere the app doesn't blank yet. Please \
                 report this, so that it can be fixed."
            ),
            Self::Nothing => write!(
                f,
                "Nothing to save yet. The app only records while \"Record a drive\" is on and \
                 ACE is running."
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
    keeper: SyncSender<Request>,
    saves: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

/// Nothing holds this for longer than it takes to read or change it.
#[derive(Default)]
struct Control {
    on: bool,
    ace_running: bool,
    trust: Trust,
    /// Goes up whenever everything recorded so far has to be forgotten. Records carry it, so that
    /// any still on their way are forgotten too.
    generation: u64,
    /// How many of those were because the telemetry couldn't be trusted.
    distrusted: u64,
}

/// Whether the parts that say who's driving are known to be where the app blanks them.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Trust {
    /// It isn't known yet. What's recorded meanwhile is kept, but not saved.
    #[default]
    Unchecked,
    Checked,
    /// They may not be. This stays after ACE closes, so that the player can still see why.
    Unrecognised(Unrecognised),
}

enum Request {
    Record {
        generation: u64,
        record: Record,
    },
    /// An ID that the recording must not have in it. It's only ever in memory.
    Id {
        generation: u64,
        id: HalfId,
    },
    /// Asks for everything kept so far.
    Save(Sender<Snapshot>),
    /// What's kept may have to be forgotten, which every request checks.
    Check,
}

impl Recorder {
    /// A recorder that's off, and saves to this folder. It creates the folder when it's needed.
    pub fn new(folder: PathBuf) -> Self {
        let control = Arc::new(Mutex::new(Control::default()));
        let (keeper, requests) = mpsc::sync_channel(QUEUE);
        thread::spawn({
            let control = control.clone();
            move || keep(&requests, &control)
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
    /// the core could tell. It's also forgotten if ACE closes before the core could check it.
    pub fn follow(&self, status: &Status) {
        let distrusted = {
            let mut control = self.control.lock().unwrap();
            let was_running = mem::replace(&mut control.ace_running, status.ace_running);
            let trust = match status.unrecognised {
                Some(reason) => Trust::Unrecognised(reason),
                None if !status.ace_running => control.trust,
                None if status.layout_checked => Trust::Checked,
                None => Trust::Unchecked,
            };
            let was = mem::replace(&mut control.trust, trust);
            let distrusted = match trust {
                Trust::Unrecognised(_) => !matches!(was, Trust::Unrecognised(_)),
                Trust::Unchecked => was_running && !status.ace_running,
                Trust::Checked => false,
            };
            control.distrusted += u64::from(distrusted);
            distrusted
        };
        if distrusted {
            self.forget();
        }
    }

    fn forget(&self) {
        self.control.lock().unwrap().generation += 1;
        // If there's no room, the requests already waiting do the same.
        let _ = self.keeper.try_send(Request::Check);
    }

    /// Where a source of telemetry hands over what it reads. Only one is used at a time, and a new
    /// one starts a new recording.
    pub fn tap(&self) -> Tap {
        self.forget();
        Tap {
            recorder: self.clone(),
            generation: 0,
            sent: Latest::default(),
            ids: Vec::new(),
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
        let distrusted = {
            let control = self.control.lock().unwrap();
            if let Trust::Unrecognised(reason) = control.trust {
                return Err(NotSaved::Unrecognised(reason));
            }
            control.distrusted
        };
        let (sender, snapshot) = mpsc::channel();
        // If the other thread has panicked, nothing is kept any more.
        let _ = self.keeper.send(Request::Save(sender));
        let Snapshot { chunks, ids } = snapshot.recv().unwrap_or_default();
        if !chunks.iter().any(|chunk| chunk.has_pages) {
            return Err(NotSaved::Nothing);
        }
        self.check_trusted(distrusted)?;
        let failed = |error| NotSaved::Failed {
            folder: self.folder.to_path_buf(),
            error,
        };
        // Before there's a file, so that an ID never reaches the disk.
        if has_id(&chunks, &ids).map_err(failed)? {
            return Err(NotSaved::IdLeft);
        }
        let (path, file) = new_file(&self.folder).map_err(failed)?;
        write_chunks(file, &chunks)
            .map_err(failed)
            // The core may have found something wrong in the meantime.
            .and_then(|()| self.check_trusted(distrusted))
            .inspect_err(|_| {
                // If this fails too, there's nothing more to do, and the first reason matters more.
                let _ = fs::remove_file(&path);
            })?;
        Ok(path)
    }

    /// Whether everything recorded since `distrusted` was read can be trusted.
    fn check_trusted(&self, distrusted: u64) -> Result<(), NotSaved> {
        let control = self.control.lock().unwrap();
        match control.trust {
            Trust::Unrecognised(reason) => Err(NotSaved::Unrecognised(reason)),
            Trust::Checked if control.distrusted == distrusted => Ok(()),
            Trust::Checked | Trust::Unchecked => Err(NotSaved::Unchecked),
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
    /// Which generation `sent` belongs to.
    generation: u64,
    /// What the recorder has been told so far.
    sent: Latest,
    /// The IDs it has been told to look for.
    ids: Vec<HalfId>,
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
        let generation = {
            let control = self.recorder.control.lock().unwrap();
            if !control.on || matches!(control.trust, Trust::Unrecognised(_)) {
                return;
            }
            control.generation
        };
        if self.generation != generation {
            self.generation = generation;
            self.sent = Latest::default();
            self.ids.clear();
        }

        // Any pages left behind are from the ACE that closed, and nothing has checked them since.
        let closed = Pages::default();
        let pages = if pages.ace_running { pages } else { &closed };
        // The ID goes first, so that no page is ever kept without the ID to look for in it.
        if !self.send_ids(pages, behind) {
            return;
        }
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

    /// Passes on the player's car ID if it's new. Returns false if there was no room for it.
    fn send_ids(&mut self, pages: &Pages, behind: Behind) -> bool {
        let id = pages.graphics.and_then(|page| page.get(PLAYER_ID));
        let (halves, _) = id.unwrap_or_default().as_chunks();
        for &id in halves {
            // It's all zeros without a car.
            if id == HalfId::default() || self.ids.contains(&id) {
                continue;
            }
            let generation = self.generation;
            if !self.request(Request::Id { generation, id }, behind) {
                return false;
            }
            self.ids.push(id);
        }
        true
    }

    /// `sent` only changes if this succeeds, so anything skipped is still a change the next time.
    fn send(&mut self, at: Duration, content: Content, behind: Behind) {
        let request = Request::Record {
            generation: self.generation,
            record: Record {
                at,
                content: content.clone(),
            },
        };
        if self.request(request, behind) {
            self.sent.update(content);
        }
    }

    fn request(&self, request: Request, behind: Behind) -> bool {
        match behind {
            Behind::Wait => self.recorder.keeper.send(request).is_ok(),
            Behind::Skip => self.recorder.keeper.try_send(request).is_ok(),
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

/// What the file says was zeroed, in the same words as the prototype's `scrub.py`.
fn blanked() -> String {
    let ranges = PRIVATE.map(|Range { start, end }| format!("{start} to {}", end - 1));
    format!("graphics bytes {}", ranges.join(", "))
}

/// Compresses the telemetry as it arrives, until every `Recorder` and `Tap` has gone.
fn keep(requests: &Receiver<Request>, control: &Mutex<Control>) {
    let mut kept = Kept::default();
    for request in requests {
        let current = control.lock().unwrap().generation;
        if kept.generation != current {
            kept = Kept {
                generation: current,
                ..Kept::default()
            };
        }
        match request {
            Request::Record { generation, record } if generation == current => kept.add(record),
            Request::Id { generation, id } if generation == current => kept.ids.push(id),
            Request::Record { .. } | Request::Id { .. } | Request::Check => {}
            Request::Save(reply) => {
                // It fails if nobody is waiting for it any more.
                let _ = reply.send(kept.snapshot());
            }
        }
    }
}

#[derive(Default)]
struct Kept {
    generation: u64,
    /// The latest pages.
    now: Latest,
    chunks: VecDeque<Arc<Chunk>>,
    open: Option<OpenChunk>,
    ids: Vec<HalfId>,
}

/// What's needed to save a recording.
#[derive(Default)]
struct Snapshot {
    chunks: Vec<Arc<Chunk>>,
    /// What must not be in them.
    ids: Vec<HalfId>,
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

    fn snapshot(&mut self) -> Snapshot {
        self.close_chunk();
        Snapshot {
            chunks: self.chunks.iter().cloned().collect(),
            ids: self.ids.clone(),
        }
    }
}

/// Whether any of these IDs is in any page that would be saved, as `scrub.py` checks. One could be if
/// ACE has started to write it somewhere new.
fn has_id(chunks: &[Arc<Chunk>], ids: &[HalfId]) -> io::Result<bool> {
    let ids: Vec<_> = ids.iter().map(Finder::new).collect();
    let is_in = |content: &Content| match content {
        Content::Page(_, page) => ids.iter().any(|id| id.find(page).is_some()),
        _ => false,
    };
    if chunks[0].before.contents().any(|content| is_in(&content)) {
        return Ok(true);
    }
    for chunk in chunks {
        let mut records = DeflateDecoder::new(&*chunk.records);
        while let Some(record) = read_own_record(&mut records)? {
            if is_in(&record.content) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Writes a recording that starts with the pages as they were at the first chunk, at time 0.
fn write_chunks(file: File, chunks: &[Arc<Chunk>]) -> io::Result<()> {
    let mut out = GzEncoder::new(BufWriter::new(file), Compression::default());
    write_header(&mut out, &blanked())?;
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
