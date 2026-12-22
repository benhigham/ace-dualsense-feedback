//! The log file of live runs, which players can attach to a problem report.
//!
//! A thread of its own writes it, so a slow disk never holds up the telemetry.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::message::TITLE;

const FILE: &str = "log.txt";

/// Where players can find the log, without their username.
pub const SHOWN_PATH: &str = r"%AppData%\ACE DualSense Feedback\log.txt";

/// The one older file, which the log becomes when it's full.
const OLDER_FILE: &str = "log-old.txt";

/// The most that either file can hold, in bytes.
const LIMIT: u64 = 1_000_000;

/// The most that one line can hold, in bytes. Panics can say a lot.
const LINE_LIMIT: usize = 10_000;

/// How many lines can wait to be written. There are only a few in a drive, so it only fills up if
/// the disk hangs, and then any more are lost.
const QUEUE: usize = 1000;

/// How long to wait for a disk that hangs, when the app is about to end.
const FINISH_WITHIN: Duration = Duration::from_secs(2);

/// Every clone of this is the same log. The default one goes nowhere.
#[derive(Clone, Default)]
pub struct Log {
    writer: Option<SyncSender<Request>>,
}

enum Request {
    Line(String),
    /// Asks for a reply once everything before it has been written.
    Finish(Sender<()>),
}

impl Log {
    /// Starts logging a run to this folder, which is created if it isn't there. If the log can't be
    /// written, nothing else is affected.
    pub fn start(folder: &Path, now: SystemTime) -> Self {
        let file = LogFile {
            path: folder.join(FILE),
            older: folder.join(OLDER_FILE),
            header: format!(
                "{TITLE} {}, started {}",
                env!("CARGO_PKG_VERSION"),
                utc(now)
            ),
        };
        let (writer, requests) = mpsc::sync_channel(QUEUE);
        thread::spawn(move || file.write_all(&requests));
        Self {
            writer: Some(writer),
        }
    }

    /// Adds a line, without any paths in it. It never waits.
    pub fn write(&self, line: &str) {
        self.write_as_it_is(without_paths(line));
    }

    /// Adds a line and prints it as an error. Unlike `eprintln!`, this doesn't panic if nothing can
    /// be printed.
    pub fn write_and_print(&self, line: &str) {
        self.write(line);
        let _ = writeln!(io::stderr(), "{line}");
    }

    fn write_as_it_is(&self, mut line: String) {
        line.truncate(line.floor_char_boundary(LINE_LIMIT));
        if let Some(writer) = &self.writer {
            let _ = writer.try_send(Request::Line(line));
        }
    }

    /// Logs every panic from now on, whichever thread it's on, as well as printing it. Some panics
    /// make Rust end the app there and then, and `before_abort` is called just before that.
    pub fn log_panics(&self, before_abort: impl Fn() + Send + Sync + 'static) {
        let log = self.clone();
        let print = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            log.write_as_it_is(describe(info));
            // Before printing, which can fail too.
            log.finish();
            print(info);
            if info.payload_as_str().is_some_and(is_abort) {
                before_abort();
            }
        }));
    }

    /// Waits until everything so far has been written, unless that takes too long.
    pub fn finish(&self) {
        if let Some(writer) = &self.writer {
            let (sender, done) = mpsc::channel();
            if writer.try_send(Request::Finish(sender)).is_ok() {
                let _ = done.recv_timeout(FINISH_WITHIN);
            }
        }
    }
}

struct LogFile {
    path: PathBuf,
    older: PathBuf,
    /// Says which run the lines after it belong to.
    header: String,
}

impl LogFile {
    fn write_all(&self, requests: &Receiver<Request>) {
        // There's nowhere to report it if any of these fail. The next line tries again.
        let _ = self.write(&self.header);
        for request in requests {
            match request {
                Request::Line(line) => {
                    let _ = self.write(&line);
                }
                Request::Finish(done) => {
                    let _ = done.send(());
                }
            }
        }
    }

    /// Opens the file for each line, because there are so few, and so that it doesn't matter what
    /// else has happened to it since the last one.
    fn write(&self, line: &str) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut text = format!("{line}\n");
        let mut size = match fs::metadata(&self.path) {
            Ok(file) => file.len(),
            Err(error) if error.kind() == ErrorKind::NotFound => 0,
            Err(error) => return Err(error),
        };
        if size + text.len() as u64 > LIMIT {
            if fs::rename(&self.path, &self.older).is_err() {
                // The limit matters more than the older lines.
                File::create(&self.path)?;
            }
            size = 0;
        }
        if size == 0 && line != self.header {
            text = format!("{}\n{text}", self.header);
        }
        let mut file = File::options().append(true).create(true).open(&self.path)?;
        file.write_all(text.as_bytes())
    }
}

/// Whether this is the panic that Rust ends with when it can't unwind the one before.
fn is_abort(message: &str) -> bool {
    message == "panic in a function that cannot unwind"
        || message == "panic in a destructor during cleanup"
}

fn describe(info: &PanicHookInfo) -> String {
    let message = info.payload_as_str().unwrap_or("no message");
    let thread = thread::current();
    let place = (info.location()).map_or_else(String::new, |at| {
        format!(" at {}:{}", short_source(at.file()), at.line())
    });
    format!(
        "Panic in thread {}{place}: {}",
        thread.name().unwrap_or("without a name"),
        without_paths(message)
    )
}

/// A source file's path from its crate's folder on. The rest is where the app was built, which
/// could be the player's own PC.
fn short_source(path: &str) -> String {
    let parts: Vec<_> = path.split(['/', '\\']).collect();
    let start = match parts.iter().rposition(|&part| part == "src") {
        Some(src) => src.saturating_sub(1),
        None => parts.len() - 1,
    };
    parts[start..].join("/")
}

/// Replaces anything that could be a Windows path, because it could have the player's username in
/// it. Names can have spaces, so a path goes on until something that can't be in one. That can take
/// other words with it, but never leaves part of a path behind.
fn without_paths(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = path_start(rest) {
        kept += &rest[..start];
        kept += "<path>";
        let path = &rest[start..];
        // The colon after the drive doesn't end it.
        let drive = if path.starts_with('\\') { 0 } else { 2 };
        let end = path[drive..].find(|c: char| r#"":*?<>|"#.contains(c) || c.is_control());
        rest = end.map_or("", |end| &path[drive + end..]);
    }
    kept + rest
}

/// Where the first path starts: at a drive like `C:\` or `C:/`, or at any other backslash.
fn path_start(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    (0..bytes.len()).find(|&i| {
        let is_drive = bytes[i].is_ascii_alphabetic()
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && matches!(bytes[i + 1..], [b':', b'\\' | b'/', ..]);
        is_drive || bytes[i] == b'\\'
    })
}

/// A date and time like `2026-12-22 09:30:00 UTC`.
fn utc(time: SystemTime) -> String {
    let since_1970 = time.duration_since(SystemTime::UNIX_EPOCH);
    let seconds = since_1970.unwrap_or_default().as_secs();
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let is_leap =
        |year: u64| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let mut day = seconds / (24 * 3600);
    let mut year = 1970;
    while day >= 365 + u64::from(is_leap(year)) {
        day -= 365 + u64::from(is_leap(year));
        year += 1;
    }
    let february = 28 + u64::from(is_leap(year));
    let mut month = 1;
    for days in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if day < days {
            break;
        }
        day -= days;
        month += 1;
    }
    let day = day + 1;
    format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}
