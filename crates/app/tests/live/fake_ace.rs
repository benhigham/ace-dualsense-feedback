//! A stand-in for ACE: another process with ACE's name, which publishes the same three pages.
//!
//! It's this test program, copied to ACE's file name and told to run only the `fake_ace` test. The
//! other tests tell it what to do through its standard input.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW,
    PAGE_READWRITE,
};

use crate::lines::Lines;

const PHYSICS: &str = r"Local\acevo_pmf_physics";
const GRAPHICS: &str = r"Local\acevo_pmf_graphics";
const STATIC: &str = r"Local\acevo_pmf_static";

pub const OFF: i32 = 0;
pub const LIVE: i32 = 2;
pub const PAUSED: i32 = 3;

/// The fake ACE, as the other tests see it. It's killed if a test fails.
pub struct FakeAce {
    process: Child,
    commands: ChildStdin,
    replies: Lines,
}

impl FakeAce {
    /// Starts it with no pages yet, as when ACE is loading.
    pub fn start() -> Self {
        let mut process = Command::new(program())
            .args(["--exact", "fake_ace::fake_ace", "--ignored", "--nocapture"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            commands: process.stdin.take().unwrap(),
            replies: Lines::from(process.stdout.take().unwrap()),
            process,
        }
    }

    /// Reaches the main menu, which opens every page but physics.
    pub fn menu(&mut self) {
        self.tell("menu");
    }

    /// Loads a session, which opens the physics page while the status is still off.
    pub fn load(&mut self) {
        self.tell("load");
    }

    /// Drives. Returns the counter just before its first move.
    pub fn drive(&mut self) -> i32 {
        self.tell("drive")
    }

    /// Drives with a frame every 37 µs, so that many of the app's copies are interrupted.
    pub fn rush(&mut self) {
        self.tell("rush");
    }

    /// Pauses. Returns the counter after its last move of the drive.
    pub fn pause(&mut self) -> i32 {
        self.tell("pause")
    }

    /// Resumes. Returns the counter, which stays there until the values are back.
    pub fn resume(&mut self) -> i32 {
        self.tell("resume")
    }

    pub fn quit(mut self) {
        self.tell("quit");
        assert!(self.process.wait().unwrap().success());
    }

    pub fn kill(self) {
        drop(self);
    }

    /// Waits until it has been done. Returns the physics counter.
    fn tell(&mut self, command: &str) -> i32 {
        writeln!(self.commands, "{command}").unwrap();
        let reply = self.replies.wait_for("done ");
        let (_, counter) = reply.split_once("done ").unwrap();
        counter.trim().parse().unwrap()
    }
}

impl Drop for FakeAce {
    fn drop(&mut self) {
        // It may have already quit.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// This test program under ACE's name, which is how the app finds it.
fn program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("AssettoCorsaEVO.exe");
        fs::copy(env::current_exe().unwrap(), &path).unwrap();
        path
    })
}

/// How many of ACE's pages exist, whoever is holding them open.
pub fn pages_that_exist() -> usize {
    [PHYSICS, GRAPHICS, STATIC]
        .iter()
        .filter(|name| {
            // SAFETY: the name is null-terminated and outlives the call.
            let page = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr()) };
            if !page.is_null() {
                // SAFETY: the handle was opened just above, and nothing else uses it.
                unsafe { CloseHandle(page) };
            }
            !page.is_null()
        })
        .count()
}

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain([0]).collect()
}

/// Creates a page that lasts until this process ends.
fn create_page(name: &str, size: u32) -> &'static [AtomicI32] {
    // SAFETY: the name is null-terminated and outlives the call, and null security is allowed.
    let page = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            ptr::null(),
            PAGE_READWRITE,
            0,
            size,
            wide(name).as_ptr(),
        )
    };
    // SAFETY: it only reads this thread's last error.
    let error = unsafe { GetLastError() };
    assert!(!page.is_null(), "can't create {name}: error {error}");
    assert_ne!(error, ERROR_ALREADY_EXISTS, "{name} was still there");
    // SAFETY: the handle was created just above.
    let view = unsafe { MapViewOfFile(page, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, 0) }.Value;
    assert!(!view.is_null(), "can't map {name}");
    // SAFETY: the view is at least `size` bytes, starts on a memory page, and is never unmapped.
    // Other processes only read it.
    unsafe { std::slice::from_raw_parts(view.cast(), size as usize / 4) }
}

/// Writes zero-terminated text into a page that's only written a whole word at a time.
fn write_text(page: &[AtomicI32], offset: usize, text: &[u8]) {
    for (at, &byte) in (offset..).zip(text.iter().chain(&[0])) {
        let word = &page[at / 4];
        let mut bytes = word.load(SeqCst).to_le_bytes();
        bytes[at % 4] = byte;
        word.store(i32::from_le_bytes(bytes), SeqCst);
    }
}

#[derive(Clone, Copy)]
enum Doing {
    /// The counter is still.
    Nothing,
    Driving,
    Rushing,
    /// The counter is still at first, then runs on until the resume.
    Paused(Instant),
    /// The status is live, but the counter is still until the values are back.
    Resuming(Instant),
}

#[test]
#[ignore = "it's the fake ACE, which the other tests start"]
fn fake_ace() {
    let (sender, commands) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lines() {
            sender.send(line.unwrap()).unwrap();
        }
    });

    let mut physics = None;
    let mut graphics = None;
    let mut counter = 0;
    let mut doing = Doing::Nothing;
    let mut next = Instant::now();
    let write_frame = |physics: Option<&[AtomicI32]>, graphics: Option<&[AtomicI32]>, counter| {
        // Physics goes first, so its counter is never behind the graphics page's. Within it the
        // counter goes first, so that a whole page never ends with a later one.
        let physics = physics.unwrap();
        physics.first().unwrap().store(counter, SeqCst);
        physics.last().unwrap().store(counter, SeqCst);
        graphics.unwrap()[0].store(counter, SeqCst);
    };
    let set_status = |graphics: Option<&[AtomicI32]>, status| {
        graphics.unwrap()[1].store(status, SeqCst);
    };
    loop {
        let command = match commands.try_recv() {
            Ok(command) => command,
            Err(TryRecvError::Empty) => String::new(),
            // The tests have ended.
            Err(TryRecvError::Disconnected) => return,
        };
        let before = counter;
        match &*command {
            "menu" => {
                let page = create_page(GRAPHICS, 4900);
                write_text(page, 3086, b"Fake GT3");
                graphics = Some(page);
                let static_page = create_page(STATIC, 208);
                write_text(static_page, 0, b"1.0");
                write_text(static_page, 15, b"0.10.1");
            }
            "load" => physics = Some(create_page(PHYSICS, 4096)),
            "drive" | "rush" => {
                set_status(graphics, LIVE);
                doing = match &*command {
                    "drive" => Doing::Driving,
                    _ => Doing::Rushing,
                };
            }
            "pause" => {
                set_status(graphics, PAUSED);
                doing = Doing::Paused(Instant::now() + Duration::from_millis(300));
            }
            "resume" => {
                counter += 1;
                write_frame(physics, graphics, counter);
                // In the recordings, the last move comes 1 to 3 ms before the status changes.
                thread::sleep(Duration::from_millis(1));
                set_status(graphics, LIVE);
                doing = Doing::Resuming(Instant::now() + Duration::from_millis(600));
            }
            "quit" => {
                set_status(graphics, OFF);
                doing = Doing::Nothing;
            }
            _ => {}
        }
        if !command.is_empty() {
            let reply = if command == "resume" { counter } else { before };
            println!("done {reply}");
        }
        if command == "quit" {
            thread::sleep(Duration::from_millis(200));
            return;
        }

        let every = match doing {
            Doing::Driving => Duration::from_millis(3),
            // The app reads every 1 ms. This doesn't divide into that, so over time its reads land
            // at every point of a frame.
            Doing::Rushing => Duration::from_micros(37),
            Doing::Paused(still_until) if Instant::now() >= still_until => {
                Duration::from_micros(1250)
            }
            Doing::Resuming(until) if Instant::now() >= until => {
                // The counter makes up for the frames it didn't count.
                counter += 667;
                doing = Doing::Driving;
                Duration::from_millis(3)
            }
            _ => {
                thread::sleep(Duration::from_millis(1));
                next = Instant::now();
                continue;
            }
        };
        counter += 1;
        write_frame(physics, graphics, counter);
        // After a stall it carries on from there, because real physics frames never bunch up.
        next = (next + every).max(Instant::now());
        match doing {
            Doing::Rushing => while Instant::now() < next {},
            _ => thread::sleep(next.saturating_duration_since(Instant::now())),
        }
    }
}
