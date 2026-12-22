//! Releases the controller if the app ends without doing it, such as when it's killed. A trigger
//! would otherwise stay stiff until the controller is unplugged.
//!
//! It's the same program, started as `--watchdog <pid>`, with a pipe from the app as its
//! input. Windows closes the pipe when the app ends, however that happens. That's what the watchdog
//! waits for, and not the process ID, which another program could have by then. The ID only shows
//! which app a watchdog belongs to.
//!
//! The app doesn't start it directly, because Task Manager can end a program together with
//! everything it started. Instead the app starts a launcher, which starts the watchdog and ends.
//! Nothing then links the watchdog to the app.

use std::env;
use std::ffi::{CString, OsStr};
use std::io::{self, BufRead, Write};
use std::mem;
use std::process::{self, ChildStdin, Command, Stdio};

use crate::controller::{Id, Ports, try_to_release};
use crate::usb::{self, Device};

/// The option that makes the program a watchdog. It isn't for players, and nor is the next one.
pub const OPTION: &str = "--watchdog";

/// The option that makes the program start a watchdog and end.
pub const LAUNCH_OPTION: &str = "--launch-watchdog";

/// The app's end of the pipe. The watchdog ends when this is dropped.
///
/// Each message is the ID of the controller that the app has, or nothing if it has let go, and then
/// a zero. It goes through the pipe because other programs can see the command line, and the ID has
/// a serial number in it.
pub struct Watchdog(ChildStdin);

impl Watchdog {
    /// Waits for the launcher, which only takes a moment.
    pub fn start() -> io::Result<Self> {
        let mut launcher = Command::new(env::current_exe()?)
            .args([LAUNCH_OPTION, &process::id().to_string()])
            .stdin(Stdio::piped())
            // Neither it nor the watchdog has anything to print, or anybody to print it to.
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let pipe = launcher.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        match launcher.wait()? {
            ended if ended.success() => Ok(Self(pipe)),
            ended => Err(io::Error::other(format!("its launcher failed: {ended}"))),
        }
    }

    /// Call this before writing anything to the controller.
    pub(crate) fn has(&mut self, id: &Id) {
        self.say(id.0.to_bytes_with_nul());
    }

    /// Call this once the controller has been released, or has gone.
    pub(crate) fn has_let_go(&mut self) {
        self.say(&[0]);
    }

    /// This only fails if the watchdog has been ended, and the app works the same without it.
    fn say(&mut self, message: &[u8]) {
        let _ = self.0.write_all(message);
    }
}

/// Starts the watchdog for the app with this process ID, and gives it this program's input, which
/// is the pipe. This program has to end straight afterwards. For the tests,
/// `ACE_FEEDBACK_TEST_WATCHDOG` is a program to start instead.
pub fn launch(app: &OsStr) -> io::Result<()> {
    let program = match env::var_os("ACE_FEEDBACK_TEST_WATCHDOG") {
        Some(program) => program.into(),
        None => env::current_exe()?,
    };
    Command::new(program).arg(OPTION).arg(app).spawn()?;
    Ok(())
}

/// Waits for the app to end, and then releases the controller if the app still had it. There's
/// nobody to tell if that fails.
pub fn watch(mut app: impl BufRead, mut ports: impl Ports<Device: Device>) -> io::Result<()> {
    let mut held = None;
    let mut message = Vec::new();
    while app.read_until(0, &mut message)? > 0 {
        // One without a zero was cut off, so the app never got as far as acting on it.
        if let Ok(id) = CString::from_vec_with_nul(mem::take(&mut message)) {
            held = (!id.is_empty()).then_some(Id(id));
        }
    }
    match held {
        Some(id) => try_to_release(|| usb::release(&mut ports.open(&id)?)),
        None => Ok(()),
    }
}
