//! The app itself, as a player would run it.

use std::env;
use std::fs;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use feedback_core::usb::{RELEASE, Report};
use windows_sys::Win32::Foundation::{FILETIME, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DETACHED_PROCESS, GetProcessTimes, PROCESS_INFORMATION, STARTUPINFOW,
    TerminateProcess, WaitForSingleObject,
};

use crate::fake_ace::FakeAce;
use crate::lines::Lines;
use crate::one_at_a_time;

struct Exe {
    process: Child,
    lines: Lines,
}

/// The app, with this folder in place of the player's `%AppData%`. The window is `none` or
/// `broken`, so that the tests go the same way on every computer. Neither shows any message boxes.
fn app(app_data: &Path, window: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ace-dualsense-feedback"));
    command
        .env("APPDATA", app_data)
        .env("ACE_FEEDBACK_TEST_CONTROLLER", controller(app_data))
        .env("ACE_FEEDBACK_TEST_WINDOW", window);
    command
}

/// The file that stands in for the controller. It isn't connected until the file exists.
fn controller(app_data: &Path) -> PathBuf {
    app_data.with_extension("controller")
}

/// Connects a controller that hasn't been written to.
fn connect(app_data: &Path) -> PathBuf {
    let file = controller(app_data);
    fs::write(&file, []).unwrap();
    file
}

/// Waits until the last report the controller got is like this, and returns all of them.
fn wait_for_last(controller: &Path, what: &str, wanted: impl Fn(&Report) -> bool) -> Vec<Report> {
    let started = Instant::now();
    loop {
        let bytes = fs::read(controller).unwrap();
        let reports = bytes.as_chunks().0;
        if reports.last().is_some_and(&wanted) {
            return reports.to_vec();
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "never {what}, only {:02X?}",
            reports.last()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether both triggers have resistance.
fn has_resistance(report: &Report) -> bool {
    (report[11], report[22]) == (0x21, 0x21)
}

/// Whether both triggers are off, but the app still has the controller.
fn is_loose(report: &Report) -> bool {
    (report[11], report[22]) == (0x05, 0x05) && *report != RELEASE
}

/// A folder that doesn't exist yet.
fn new_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    let _ = fs::remove_file(controller(&folder));
    folder
}

fn read_log(app_data: &Path) -> String {
    fs::read_to_string(app_data.join("ACE DualSense Feedback").join("log.txt")).unwrap()
}

impl Exe {
    fn start(app_data: &Path) -> Self {
        let mut process = app(app_data, "none")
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

/// Waits for the app to end by itself, but never forever.
fn wait_for_end(mut process: Child) -> Output {
    let started = Instant::now();
    while process.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(10) {
            process.kill().unwrap();
            panic!("it never ended");
        }
        thread::sleep(Duration::from_millis(50));
    }
    process.wait_with_output().unwrap()
}

#[test]
fn prints_and_logs_each_state_then_the_timing_after_a_drive() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-drive");
    let exe = Exe::start(&app_data);
    let mut printed = vec![exe.lines.wait_for("Idle")];

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    printed.push(exe.lines.wait_for("Driving"));
    thread::sleep(Duration::from_secs(1));
    ace.quit();
    printed.push(exe.lines.wait_for("Idle"));
    let timing = exe.lines.wait_for("Drive lasted");
    for part in ["steps", "longest gap", "late", "physics frames"] {
        assert!(timing.contains(part), "{timing}");
    }
    printed.push(timing);

    // It's written just after it's printed.
    thread::sleep(Duration::from_millis(500));
    let log = read_log(&app_data);
    let mut lines = log.lines();
    let start = lines.next().unwrap();
    assert!(
        start.starts_with("ACE DualSense Feedback 0.1.0, started 20") && start.ends_with(" UTC"),
        "{log}"
    );
    for wanted in &printed {
        assert!(lines.any(|line| line == wanted), "no {wanted:?} in {log}");
    }
}

#[test]
fn runs_and_prints_even_if_the_log_cannot_be_written() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-no-log");
    fs::write(&app_data, "a file where the folder should be").unwrap();
    let exe = Exe::start(&app_data);
    exe.lines.wait_for("Idle");
    let _ace = FakeAce::start();
    thread::sleep(Duration::from_secs(1));
    let mut exe = exe;
    assert!(exe.process.try_wait().unwrap().is_none(), "it ended");
    fs::remove_file(app_data).unwrap();
}

#[test]
fn ends_and_says_why_if_the_window_cannot_open() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-no-window");
    let process = app(&app_data, "broken")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = wait_for_end(process);
    assert_eq!(output.status.code(), Some(1));
    let printed = String::from_utf8(output.stderr).unwrap();
    for text in [&printed, &read_log(&app_data)] {
        assert!(text.contains("can't open its window"), "{text}");
        assert!(text.contains("broken for a test"), "{text}");
    }
}

/// Explorer has no terminal, and gives the programs it opens nowhere to print.
#[test]
fn runs_and_logs_when_opened_with_nowhere_to_print() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-opened");
    // The app looks for its parent's terminal, so its parent can't be this process.
    let opener = Command::new(env::current_exe().unwrap())
        .args(["--exact", "exe::opens_the_app_like_explorer", "--ignored"])
        .env("APPDATA", &app_data)
        .env("ACE_FEEDBACK_TEST_CONTROLLER", controller(&app_data))
        .env("ACE_FEEDBACK_TEST_WINDOW", "none")
        .creation_flags(DETACHED_PROCESS)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(wait_for_end(opener).status.success(), "the app ended");
    let log = read_log(&app_data);
    assert!(log.contains("  Idle\n"), "{log}");
    assert!(log.ends_with("  Controller not found\n"), "{log}");
}

/// Succeeds if the app is still running after 2 seconds, and then ends it.
#[test]
#[ignore = "another test runs it, without a terminal"]
fn opens_the_app_like_explorer() {
    let exe = env!("CARGO_BIN_EXE_ace-dualsense-feedback");
    let exe: Vec<u16> = exe.encode_utf16().chain([0]).collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut app = PROCESS_INFORMATION::default();
    // SAFETY: the name is null-terminated, everything outlives the calls, and the other pointers
    // are allowed to be null. The app's handle stays open until this process ends.
    let wait = unsafe {
        for output in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            SetStdHandle(output, ptr::null_mut());
        }
        let started = CreateProcessW(
            exe.as_ptr(),
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            0,
            0,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut app,
        );
        assert_ne!(started, 0);
        let wait = WaitForSingleObject(app.hProcess, 2000);
        TerminateProcess(app.hProcess, 0);
        wait
    };
    assert_eq!(wait, WAIT_TIMEOUT);
}

/// The app panics if a program it prints to has gone, which is on the telemetry's thread by then.
#[test]
fn ends_and_logs_why_if_the_telemetry_panics() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-panic");
    let mut process = app(&app_data, "none")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Nothing can read what it prints from here on.
    drop(process.stdout.take());
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    let output = wait_for_end(process);
    assert_eq!(output.status.code(), Some(1));
    let printed = String::from_utf8(output.stderr).unwrap();
    assert!(printed.contains("Something went wrong"), "{printed}");
    let log = read_log(&app_data);
    assert!(log.contains("\nPanic in thread "), "{log}");
}

#[test]
fn drives_the_controller_only_while_ace_runs() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-controller");
    let controller = connect(&app_data);
    let exe = Exe::start(&app_data);
    exe.lines.wait_for("Idle");
    thread::sleep(Duration::from_millis(700));
    let written = fs::read(&controller).unwrap();
    assert!(written.is_empty(), "written before ACE started");

    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    wait_for_last(&controller, "loose", is_loose);
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    ace.pause();
    wait_for_last(&controller, "loose when paused", is_loose);
    ace.resume();
    wait_for_last(&controller, "resisting again", has_resistance);
    ace.quit();
    let written = wait_for_last(&controller, "released", |report| *report == RELEASE).len();

    // Only looking for ACE is left to do.
    thread::sleep(Duration::from_millis(500));
    let used = used_in_2_s(&exe);
    assert!(used < Duration::from_millis(100), "used {used:?}");
    let after = fs::read(&controller).unwrap().len() / size_of::<Report>();
    assert_eq!(after, written, "written after letting go");
}

#[test]
fn logs_when_the_controller_is_lost_and_found_but_not_which_one_it_is() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-replug");
    let controller = connect(&app_data);
    let unplugged = app_data.with_extension("unplugged");
    let exe = Exe::start(&app_data);
    exe.lines.wait_for("Controller found");
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);

    fs::rename(&controller, &unplugged).unwrap();
    exe.lines.wait_for("Controller lost");
    let used = used_in_2_s(&exe);
    assert!(
        used < Duration::from_millis(800),
        "used {used:?} without a controller mid-drive"
    );
    let written = fs::read(&unplugged).unwrap().len();
    fs::rename(&unplugged, &controller).unwrap();
    exe.lines.wait_for("Controller found");
    let started = Instant::now();
    while fs::read(&controller).unwrap().len() < written + 5 * size_of::<Report>() {
        assert!(started.elapsed() < Duration::from_secs(5), "never eased in");
        thread::sleep(Duration::from_millis(5));
    }
    wait_for_last(&controller, "resisting again", has_resistance);

    thread::sleep(Duration::from_millis(500));
    let log = read_log(&app_data);
    let about: Vec<_> = (log.lines())
        .filter_map(|line| line.split_once("  Controller ").map(|(_, what)| what))
        .collect();
    assert_eq!(about, ["found", "lost: unplugged", "found"], "{log}");
}

/// What happens after the tray's Quit, or closing the window while there's no tray icon. The
/// window's own tests cover both of those.
#[test]
fn quitting_mid_drive_releases_the_controller() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-quit");
    let controller = connect(&app_data);
    let mut process = app(&app_data, "quits")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    writeln!(process.stdin.take().unwrap()).unwrap();
    assert!(wait_for_end(process).status.success());
    wait_for_last(&controller, "released", |report| *report == RELEASE);
}

#[test]
fn a_panic_mid_drive_releases_the_controller() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-panic-drive");
    let controller = connect(&app_data);
    let mut process = app(&app_data, "none")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    // It panics when it next prints, which is when the drive ends.
    drop(process.stdout.take());
    ace.pause();
    assert_eq!(wait_for_end(process).status.code(), Some(1));
    let reports = wait_for_last(&controller, "released", |report| *report == RELEASE);
    assert!(
        has_resistance(&reports[reports.len() - 2]),
        "it was already loose"
    );
}

/// Windows opens a terminal for any program that isn't.
#[test]
fn is_a_windowed_program() {
    let exe = fs::read(env!("CARGO_BIN_EXE_ace-dualsense-feedback")).unwrap();
    let header = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&exe[header..header + 4], b"PE\0\0");
    // It comes after the signature, the 20-byte file header, and 68 bytes of the optional header.
    let subsystem = &exe[header + 4 + 20 + 68..][..2];
    assert_eq!(subsystem, [2, 0], "3 would be a command-line program");
}

#[test]
fn waiting_for_pages_uses_little_processor_time() {
    let _guard = one_at_a_time();
    let exe = Exe::start(&new_folder("exe-waiting"));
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
