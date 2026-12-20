//! The app itself, as a player would run it.

use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Threading::GetProcessTimes;

use crate::fake_ace::FakeAce;
use crate::lines::Lines;
use crate::one_at_a_time;

struct Exe {
    process: Child,
    lines: Lines,
}

impl Exe {
    fn start() -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_ace-dualsense-feedback"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = Lines::from(process.stdout.take().unwrap());
        Self { process, lines }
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
    exe.lines.wait_for("Idle");

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    exe.lines.wait_for("Driving");
    thread::sleep(Duration::from_secs(1));
    ace.quit();
    exe.lines.wait_for("Idle");
    let timing = exe.lines.wait_for("Drive lasted");
    for part in ["steps", "longest gap", "late", "physics frames"] {
        assert!(timing.contains(part), "{timing}");
    }
}

#[test]
fn waiting_for_pages_uses_little_processor_time() {
    let _guard = one_at_a_time();
    let exe = Exe::start();
    exe.lines.wait_for("Idle");
    let mut ace = FakeAce::start();
    // By now it has found ACE, which has no pages yet.
    thread::sleep(Duration::from_secs(1));
    let used = used_in_2_s(&exe);
    assert!(
        used < Duration::from_millis(100),
        "used {used:?} with no pages"
    );

    // Real ACE takes over 30 s from here to open the physics page. Meanwhile the app reads the
    // other two at full speed, in a test build that isn't optimised.
    ace.menu();
    thread::sleep(Duration::from_millis(200));
    let used = used_in_2_s(&exe);
    assert!(
        used < Duration::from_millis(400),
        "used {used:?} with no physics page"
    );
}

fn used_in_2_s(exe: &Exe) -> Duration {
    let before = exe.processor_time();
    thread::sleep(Duration::from_secs(2));
    exe.processor_time() - before
}
