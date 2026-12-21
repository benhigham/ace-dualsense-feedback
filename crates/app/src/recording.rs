//! Reads and writes recordings in the prototype recorder's `ACETREC1` format.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"ACETREC1";

/// The kinds of record.
const PHYSICS: u8 = 0;
const GRAPHICS: u8 = 1;
const STATIC: u8 = 2;
const NOTE: u8 = 3;

/// The prototype recorder's notes that playback relies on.
const ACE_STARTED: &[u8] = b"game process started or found";
const ACE_EXITED: &[u8] = b"game process exited";
const PHYSICS_CLOSED: &[u8] = br"Local\acevo_pmf_physics closed by recorder";
const GRAPHICS_CLOSED: &[u8] = br"Local\acevo_pmf_graphics closed by recorder";
const STATIC_CLOSED: &[u8] = br"Local\acevo_pmf_static closed by recorder";

/// An open recording, read one record at a time.
pub struct Recording {
    stream: GzDecoder<BufReader<File>>,
    ticks_per_second: f64,
}

/// Something that changed during the drive.
pub struct Record {
    /// The time since the recorder started.
    pub at: Duration,
    pub content: Content,
}

#[derive(Clone)]
pub enum Content {
    /// A whole page.
    Page(PageKind, Vec<u8>),
    AceStarted,
    AceExited,
    PageClosed(PageKind),
    /// A note from the prototype recorder that playback doesn't need.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Physics,
    Graphics,
    Static,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    ticks_per_second: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NewHeader<'a> {
    label: &'static str,
    app_version: &'static str,
    ticks_per_second: u64,
    /// Which bytes were zeroed to leave out who was driving.
    blanked: &'a str,
}

impl Recording {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut stream = GzDecoder::new(BufReader::new(File::open(path)?));
        match read_array(&mut stream) {
            Ok(magic) if &magic == MAGIC => {}
            Err(error) if !has_wrong_content(&error) => return Err(error),
            _ => return Err(invalid("it isn't an ACE recording")),
        }
        let header = read_block(&mut stream).map_err(|error| match error.kind() {
            ErrorKind::UnexpectedEof => invalid("it's cut off before the drive starts"),
            _ => error,
        })?;
        let Header { ticks_per_second } = serde_json::from_slice(&header)
            .map_err(|_| invalid("it's damaged: its header can't be read"))?;
        Ok(Self {
            stream,
            ticks_per_second,
        })
    }

    /// Returns `None` at the end. Skips half-written pages, which ACE changed during the copy.
    pub fn next_record(&mut self) -> io::Result<Option<Record>> {
        read_record(&mut self.stream, self.ticks_per_second)
    }
}

/// As for `Recording::next_record`, from a stream that's already uncompressed.
fn read_record(stream: &mut impl Read, ticks_per_second: f64) -> io::Result<Option<Record>> {
    loop {
        let mut kind = [0];
        if stream.read(&mut kind)? == 0 {
            return Ok(None);
        }
        let ticks = i64::from_le_bytes(read_array(stream)?);
        let counter_before: [u8; 4] = read_array(stream)?;
        let counter_after: [u8; 4] = read_array(stream)?;
        let data = read_block(stream)?;
        if counter_before != counter_after {
            continue;
        }

        let at = Duration::try_from_secs_f64(ticks as f64 / ticks_per_second)
            .map_err(|_| invalid("it's damaged: a record has an impossible time"))?;
        let content = match kind[0] {
            PHYSICS => Content::Page(PageKind::Physics, data),
            GRAPHICS => Content::Page(PageKind::Graphics, data),
            STATIC => Content::Page(PageKind::Static, data),
            NOTE => note(&data),
            _ => return Err(invalid("it's damaged: a record is of an unknown kind")),
        };
        return Ok(Some(Record { at, content }));
    }
}

/// How the app writes times: in nanoseconds, so that they're exact.
const TICKS_PER_SECOND: f64 = 1e9;

/// Reads a record that `write_record` wrote.
pub(crate) fn read_own_record(stream: &mut impl Read) -> io::Result<Option<Record>> {
    read_record(stream, TICKS_PER_SECOND)
}

/// Starts a recording. Its records go straight after, and the whole file is compressed with gzip.
///
/// People share these files, so the header must never say anything about the player or their PC.
pub(crate) fn write_header(out: &mut impl Write, blanked: &str) -> io::Result<()> {
    let header = serde_json::to_vec(&NewHeader {
        label: "drive",
        app_version: env!("CARGO_PKG_VERSION"),
        ticks_per_second: TICKS_PER_SECOND as u64,
        blanked,
    })?;
    out.write_all(MAGIC)?;
    out.write_all(&(header.len() as u32).to_le_bytes())?;
    out.write_all(&header)
}

pub(crate) fn write_record(out: &mut impl Write, record: &Record) -> io::Result<()> {
    let (kind, data): (u8, &[u8]) = match &record.content {
        Content::Page(PageKind::Physics, page) => (PHYSICS, page),
        Content::Page(PageKind::Graphics, page) => (GRAPHICS, page),
        Content::Page(PageKind::Static, page) => (STATIC, page),
        Content::AceStarted => (NOTE, ACE_STARTED),
        Content::AceExited => (NOTE, ACE_EXITED),
        Content::PageClosed(PageKind::Physics) => (NOTE, PHYSICS_CLOSED),
        Content::PageClosed(PageKind::Graphics) => (NOTE, GRAPHICS_CLOSED),
        Content::PageClosed(PageKind::Static) => (NOTE, STATIC_CLOSED),
        Content::Other => return Ok(()),
    };
    // The prototype counts the static page's first bytes as a counter too.
    let counter = match kind {
        NOTE => [0; 4],
        _ => data.first_chunk().copied().unwrap_or_default(),
    };
    out.write_all(&[kind])?;
    out.write_all(&(record.at.as_nanos() as i64).to_le_bytes())?;
    out.write_all(&counter)?;
    out.write_all(&counter)?;
    out.write_all(&(data.len() as u32).to_le_bytes())?;
    out.write_all(data)
}

/// Works out what one of the prototype recorder's text notes says.
fn note(text: &[u8]) -> Content {
    match text {
        ACE_STARTED => Content::AceStarted,
        ACE_EXITED => Content::AceExited,
        PHYSICS_CLOSED => Content::PageClosed(PageKind::Physics),
        GRAPHICS_CLOSED => Content::PageClosed(PageKind::Graphics),
        STATIC_CLOSED => Content::PageClosed(PageKind::Static),
        _ => Content::Other,
    }
}

/// Whether reading failed because of what's in the file, and not because of the disk.
fn has_wrong_content(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::InvalidInput | ErrorKind::InvalidData | ErrorKind::UnexpectedEof
    )
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

fn read_array<const N: usize>(stream: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Reads a 4-byte length, then that many bytes.
fn read_block(stream: &mut impl Read) -> io::Result<Vec<u8>> {
    let length = u32::from_le_bytes(read_array(stream)?);
    let mut bytes = Vec::new();
    // Not allocated up front, because a damaged file can ask for 4 GB.
    stream.take(length.into()).read_to_end(&mut bytes)?;
    if bytes.len() < length as usize {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok(bytes)
}
