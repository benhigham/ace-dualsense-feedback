//! The app itself, as a player would run it.

use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Threading::GetProcessTimes;

use crate::fake_ace::FakeAce;
use crate::one_at_a_time;

struct Exe {
    process: Child,
    lines: Receiver<String>,
}

impl Exe {
    fn start() -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_ace-dualsense-feedback"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in output.lines() {
                if sender.send(line.unwrap()).is_err() {
                    return;
                }
            }
        });
        Self { process, lines }
    }

    /// Waits for a line containing `wanted`, and returns it.
    fn wait_for(&self, wanted: &str) -> String {
        loop {
            let line = (self.lines.recv_timeout(Duration::from_secs(5)))
                .unwrap_or_else(|_| panic!("never printed {wanted:?}"));
            if line.contains(wanted) {
                return line;
            }
        }
    }

    /// The processor time it has used since it started.
    fn processor_time(&self) -> Duration {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: the process handle is open for as long as `self` is, and the times are writable.
        let read = unsafe {
            GetProcessTimes(
                self.process.as_raw_handle(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        assert_ne!(read, 0);
        let units =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        Duration::from_nanos((units(kernel) + units(user)) * 100)
    }
}

impl Drop for Exe {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn prints_each_state_then_the_timing_after_a_drive() {
    let _guard = one_at_a_time();
    let exe = Exe::start();
    exe.wait_for("Idle");

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    exe.wait_for("Driving");
    thread::sleep(Duration::from_secs(1));
    ace.quit();
    exe.wait_for("Idle");
    let timing = exe.wait_for("Drive lasted");
    for part in ["steps", "longest gap", "late", "physics frames"] {
        assert!(timing.contains(part), "{timing}");
    }
}

#[test]
fn waiting_for_pages_uses_little_processor_time() {
    let _guard = one_at_a_time();
    let exe = Exe::start();
    exe.wait_for("Idle");
    let _ace = FakeAce::start();
    // By now it has found ACE, which has no pages yet.
    thread::sleep(Duration::from_secs(1));

    let before = exe.processor_time();
    thread::sleep(Duration::from_secs(3));
    let used = exe.processor_time() - before;
    assert!(used < Duration::from_millis(150), "used {used:?} in 3 s");
}
