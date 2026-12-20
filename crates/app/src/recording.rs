//! Reads recordings in the recorder's `ACETREC1` format.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read};
use std::path::Path;
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::Deserialize;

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

pub enum Content {
    /// A whole page.
    Page(PageKind, Vec<u8>),
    AceStarted,
    AceExited,
    PageClosed(PageKind),
    /// A note from the recorder that playback doesn't need.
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

impl Recording {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut stream = GzDecoder::new(BufReader::new(File::open(path)?));
        match read_array(&mut stream) {
            Ok(magic) if &magic == b"ACETREC1" => {}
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
        loop {
            let mut kind = [0];
            if self.stream.read(&mut kind)? == 0 {
                return Ok(None);
            }
            let ticks = i64::from_le_bytes(read_array(&mut self.stream)?);
            let counter_before: [u8; 4] = read_array(&mut self.stream)?;
            let counter_after: [u8; 4] = read_array(&mut self.stream)?;
            let data = read_block(&mut self.stream)?;
            if counter_before != counter_after {
                continue;
            }

            let at = Duration::try_from_secs_f64(ticks as f64 / self.ticks_per_second)
                .map_err(|_| invalid("it's damaged: a record has an impossible time"))?;
            let content = match kind[0] {
                0 => Content::Page(PageKind::Physics, data),
                1 => Content::Page(PageKind::Graphics, data),
                2 => Content::Page(PageKind::Static, data),
                3 => note(&data),
                _ => return Err(invalid("it's damaged: a record is of an unknown kind")),
            };
            return Ok(Some(Record { at, content }));
        }
    }
}

/// Works out what one of the recorder's text notes says.
fn note(text: &[u8]) -> Content {
    match text {
        b"game process started or found" => Content::AceStarted,
        b"game process exited" => Content::AceExited,
        br"Local\acevo_pmf_physics closed by recorder" => Content::PageClosed(PageKind::Physics),
        br"Local\acevo_pmf_graphics closed by recorder" => Content::PageClosed(PageKind::Graphics),
        br"Local\acevo_pmf_static closed by recorder" => Content::PageClosed(PageKind::Static),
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
