//! The app itself, as a player would run it.

use std::env;
use std::fs;
use std::io::Write;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::OnlyCopy;
use ace_dualsense_feedback::levels::{Levels, ResistanceStep};
use ace_dualsense_feedback::presets::BuiltIn;
use feedback_core::Trigger;
use feedback_core::usb::{RELEASE, Report, TriggerEffect};
use windows_sys::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DETACHED_PROCESS, GetProcessTimes, OpenProcess, PROCESS_INFORMATION,
    PROCESS_SYNCHRONIZE, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ENDSESSION_LOGOFF, FindWindowExW, GetWindowThreadProcessId, PBT_APMRESUMEAUTOMATIC,
    PBT_APMSUSPEND, SMTO_NORMAL, SendMessageTimeoutW, WM_ENDSESSION, WM_POWERBROADCAST,
    WM_QUERYENDSESSION,
};

use crate::fake_ace::FakeAce;
use crate::lines::Lines;
use crate::made_up::MadeUp;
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

/// Every report the controller has got.
fn reports(controller: &Path) -> Vec<Report> {
    fs::read(controller).unwrap().as_chunks().0.to_vec()
}

/// Waits until the last report the controller got is like this, and returns all of them.
fn wait_for_last(controller: &Path, what: &str, wanted: impl Fn(&Report) -> bool) -> Vec<Report> {
    wait_for_last_within(Duration::from_secs(5), controller, what, wanted)
}

fn wait_for_last_within(
    time: Duration,
    controller: &Path,
    what: &str,
    wanted: impl Fn(&Report) -> bool,
) -> Vec<Report> {
    let started = Instant::now();
    loop {
        let reports = reports(controller);
        if reports.last().is_some_and(&wanted) {
            return reports;
        }
        assert!(
            started.elapsed() < time,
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
fn drives_with_the_levels_from_last_time() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-settings");
    let controller = connect(&app_data);
    let folder = app_data.join("ACE DualSense Feedback");
    fs::create_dir_all(&folder).unwrap();
    let settings = r#"{ "levels": { "brakeResistance": "Light" } }"#;
    fs::write(folder.join("settings.json"), settings).unwrap();
    let exe = Exe::start(&app_data);
    exe.lines.wait_for("Idle");
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    let feel = BuiltIn::Balanced.preset().at(Levels {
        brake_resistance: ResistanceStep::Light,
        ..Levels::default()
    });
    let [throttle, brake] = [feel.throttle_resistance, feel.brake_resistance]
        .map(|resistance| TriggerEffect::from(Trigger::Resistance(resistance)));
    wait_for_last(&controller, "had a light brake", |report| {
        report[11..22] == *throttle.bytes() && report[22..33] == *brake.bytes()
    });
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
    let watchdog = RunningWatchdog::of(&process);
    writeln!(process.stdin.take().unwrap()).unwrap();
    assert!(wait_for_end(process).status.success());
    assert!(watchdog.ends_within(Duration::from_secs(1)), "still there");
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

/// The app's watchdog. It's the only other program that has the app's name and is still running,
/// because only one of these tests runs at a time.
struct RunningWatchdog(OwnedHandle);

impl RunningWatchdog {
    fn of(app: &Child) -> Self {
        // SAFETY: it takes no pointers.
        let list = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        assert_ne!(list, INVALID_HANDLE_VALUE);
        // SAFETY: the handle was opened just above, and nothing else owns it.
        let list = unsafe { OwnedHandle::from_raw_handle(list) };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: the list is open, and the entry is writable and gives its own size.
        let mut more = unsafe { Process32FirstW(list.as_raw_handle(), &mut entry) };
        while more != 0 {
            let name = String::from_utf16_lossy(&entry.szExeFile);
            if name.starts_with("ace-dualsense-feedback.exe\0") && entry.th32ProcessID != app.id() {
                // SAFETY: it takes no pointers.
                let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, entry.th32ProcessID) };
                // It's null if the last test's watchdog has only just ended.
                if !process.is_null() {
                    // SAFETY: the handle was opened just above, and nothing else owns it.
                    let found = Self(unsafe { OwnedHandle::from_raw_handle(process) });
                    if !found.ends_within(Duration::ZERO) {
                        return found;
                    }
                }
            }
            // SAFETY: as for the first entry.
            more = unsafe { Process32NextW(list.as_raw_handle(), &mut entry) };
        }
        panic!("there's no watchdog");
    }

    fn ends_within(&self, time: Duration) -> bool {
        // SAFETY: the handle is open for as long as `self` is.
        let wait = unsafe { WaitForSingleObject(self.0.as_raw_handle(), time.as_millis() as u32) };
        wait == WAIT_OBJECT_0
    }
}

#[test]
fn killing_the_app_mid_drive_releases_the_controller() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-kill-drive");
    let controller = connect(&app_data);
    let mut exe = Exe::start(&app_data);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    exe.lines.wait_for("Driving");
    wait_for_last(&controller, "resisting", has_resistance);
    // It's written just after it's printed.
    thread::sleep(Duration::from_millis(500));
    let log = read_log(&app_data);
    let watchdog = RunningWatchdog::of(&exe.process);

    exe.process.kill().unwrap();
    let is_release = |report: &Report| *report == RELEASE;
    wait_for_last_within(Duration::from_secs(1), &controller, "released", is_release);
    assert!(watchdog.ends_within(Duration::from_secs(1)), "still there");
    let releases = reports(&controller).into_iter().filter(is_release);
    assert_eq!(releases.count(), 1);
    assert_eq!(read_log(&app_data), log, "the watchdog changed the log");
}

/// As Task Manager does, if the player ends the app there.
#[test]
fn killing_the_app_and_everything_it_started_releases_the_controller() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-kill-tree");
    let controller = connect(&app_data);
    let exe = Exe::start(&app_data);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    let killed = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &exe.process.id().to_string()])
        .output()
        .unwrap();
    assert!(killed.status.success(), "{killed:?}");
    let is_release = |report: &Report| *report == RELEASE;
    wait_for_last_within(Duration::from_secs(1), &controller, "released", is_release);
}

#[test]
fn killing_the_app_after_ace_has_closed_writes_nothing() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-kill-after");
    let controller = connect(&app_data);
    let mut exe = Exe::start(&app_data);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    ace.quit();
    let written = wait_for_last(&controller, "released", |report| *report == RELEASE);
    thread::sleep(Duration::from_millis(500));

    let watchdog = RunningWatchdog::of(&exe.process);
    exe.process.kill().unwrap();
    assert!(watchdog.ends_within(Duration::from_secs(1)), "still there");
    assert_eq!(reports(&controller), written);
}

#[test]
fn runs_and_logs_why_if_the_watchdog_cannot_start() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-no-watchdog");
    let controller = connect(&app_data);
    let mut process = app(&app_data, "none")
        .env("ACE_FEEDBACK_TEST_WATCHDOG", "no-such-program.exe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let lines = Lines::from(process.stdout.take().unwrap());
    let _exe = Exe { process, lines };
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);
    let log = read_log(&app_data);
    assert!(log.contains("\nThe watchdog can't start"), "{log}");
}

/// Sends the app a message as Windows would, and waits for its answer.
fn send_from_windows(app: &Child, message: u32, what: u32, more: isize) -> isize {
    let class: Vec<u16> = "ACE DualSense Feedback power\0".encode_utf16().collect();
    let mut window = ptr::null_mut();
    loop {
        // SAFETY: the class is null-terminated and outlives the call, and the rest can be null.
        window = unsafe { FindWindowExW(ptr::null_mut(), window, class.as_ptr(), ptr::null()) };
        assert!(!window.is_null(), "nothing listens for Windows' messages");
        let mut owner = 0;
        // SAFETY: the owner is writable.
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == app.id() {
            break;
        }
    }
    let mut answer = 0;
    // SAFETY: the answer is writable, and none of the messages here has a pointer in it.
    let answered = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            what as usize,
            more,
            SMTO_NORMAL,
            5000,
            &mut answer,
        )
    };
    assert_ne!(answered, 0, "never answered");
    answer as isize
}

#[test]
fn sleeping_and_signing_out_release_the_controller_until_they_are_over() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-sleep");
    let controller = connect(&app_data);
    let mut exe = Exe::start(&app_data);
    let mut ace = FakeAce::start();
    ace.menu();
    ace.load();
    ace.drive();
    wait_for_last(&controller, "resisting", has_resistance);

    let signing_out = ENDSESSION_LOGOFF as isize;
    let sleep = (WM_POWERBROADCAST, PBT_APMSUSPEND, 0);
    let wake = (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, 0);
    let ask = |why| (WM_QUERYENDSESSION, 0, why);
    let cancel = |why| (WM_ENDSESSION, 0, why);
    // How long it lasts, because the app can be stopped before it has done anything else.
    for (start, end, lasts) in [
        (sleep, wake, 700),
        (sleep, wake, 0),
        (ask(0), cancel(0), 700),
        (ask(signing_out), cancel(signing_out), 700),
    ] {
        let send = |(message, what, more)| send_from_windows(&exe.process, message, what, more);
        assert_eq!(send(start), 1);
        let written = reports(&controller);
        assert_eq!(written.last(), Some(&RELEASE), "answered first: {start:?}");
        thread::sleep(Duration::from_millis(lasts));
        assert_eq!(reports(&controller), written, "written during {start:?}");
        send(end);
        wait_for_last(&controller, "resisting again", has_resistance);
        let again = &reports(&controller)[written.len()..];
        assert!(is_loose(&again[0]), "it should ease in");
    }

    // Windows can end the app at any time after this.
    for why in [0, signing_out] {
        send_from_windows(&exe.process, WM_ENDSESSION, 1, why);
        assert_eq!(reports(&controller).last(), Some(&RELEASE));
    }
    let written = reports(&controller);
    let watchdog = RunningWatchdog::of(&exe.process);
    exe.process.kill().unwrap();
    assert!(watchdog.ends_within(Duration::from_secs(1)), "still there");
    assert_eq!(reports(&controller), written, "written by the watchdog");
    let log = read_log(&app_data);
    assert!(!log.contains("Controller not found"), "{log}");
}

/// Opens the app again, as the player would. It has to end by itself.
fn open_again(app_data: &Path) -> Output {
    let process = app(app_data, "none")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_end(process)
}

#[test]
fn opening_the_app_again_opens_the_first_ones_window_and_leaves_its_log_alone() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-again");
    let mut exe = Exe::start(&app_data);
    exe.lines.wait_for("Controller not found");
    // It's written just after it's printed.
    thread::sleep(Duration::from_millis(500));
    let log = read_log(&app_data);
    for _ in 0..2 {
        let output = open_again(&app_data);
        assert!(output.status.success(), "{output:?}");
        exe.lines.wait_for("Opening the window");
    }
    assert!(exe.process.try_wait().unwrap().is_none(), "it ended");
    assert_eq!(read_log(&app_data), log);
}

#[test]
fn after_a_crash_the_app_opens_again_straight_away() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-again-crash");
    for _ in 0..3 {
        let exe = Exe::start(&app_data);
        exe.lines.wait_for("Idle");
        // Dropping it kills it.
    }
}

#[test]
fn opening_two_copies_at_once_leaves_one_running() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-at-once");
    for _ in 0..5 {
        let mut copies = [(); 2].map(|()| Exe::start(&app_data));
        let started = Instant::now();
        let ended = loop {
            let ended = copies.each_mut().map(|copy| {
                let ended = copy.process.try_wait().unwrap();
                ended.map(|status| status.success())
            });
            if ended != [None, None] {
                break ended;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "both run");
            thread::sleep(Duration::from_millis(5));
        };
        let kept = match ended {
            [Some(true), None] => 1,
            [None, Some(true)] => 0,
            _ => panic!("{ended:?}"),
        };
        copies[kept].lines.wait_for("Idle");
        thread::sleep(Duration::from_millis(300));
        assert!(copies[kept].process.try_wait().unwrap().is_none());
    }
}

#[test]
fn only_playback_that_uses_the_controller_counts_as_another_copy() {
    let _guard = one_at_a_time();
    let app_data = new_folder("exe-again-playback");
    let controller = connect(&app_data);
    let recording = (MadeUp::new().status(1, 2).counter_runs(6, 600)).save("exe-again-playback");
    let play = |to| {
        let process = app(&app_data, "none")
            .arg("--play")
            .arg(&recording)
            .args(["--to", to, "--speed", "max"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let output = wait_for_end(process);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let exe = Exe::start(&app_data);
    exe.lines.wait_for("Idle");

    let printed = play("capture");
    assert!(printed.contains("frames captured"), "{printed}");
    let printed = play("usb");
    assert!(printed.contains("already running"), "{printed}");
    exe.lines.wait_for("Opening the window");
    assert!(reports(&controller).is_empty(), "it used the controller");

    drop(exe);
    let printed = play("usb");
    assert!(printed.contains("Driving"), "{printed}");
}

/// Otherwise, the player would open the app and see nothing.
#[test]
fn a_copy_opened_while_another_is_quitting_runs_once_it_has_let_go() {
    let claim = || OnlyCopy::claim(" in test quitting").unwrap();
    let quitting = claim().unwrap();
    // Its window has closed, so it can't open it.
    quitting.when_opened_again(|| false);
    let (sender, claimed) = mpsc::channel();
    let next = thread::spawn(move || sender.send(claim()).unwrap());
    let waited = claimed.recv_timeout(Duration::from_millis(300));
    assert!(waited.is_err(), "it didn't wait");
    quitting.release();
    let next_copy = claimed.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(next_copy.is_some(), "it ended");
    next.join().unwrap();
}

/// A copy that waited and then took over finds its own request, and answers it with nobody waiting.
#[test]
fn an_answer_that_nobody_waited_for_does_not_end_a_later_copy() {
    let claim = || OnlyCopy::claim(" in test old answer").unwrap();
    let claim_on_a_thread = || {
        let (sender, claimed) = mpsc::channel();
        thread::spawn(move || sender.send(claim()));
        claimed
    };
    // Like playback with `--speed max`, it has no window, so it never takes the request.
    let first = claim().unwrap();
    let second = claim_on_a_thread();
    let waited = second.recv_timeout(Duration::from_millis(300));
    assert!(waited.is_err(), "it didn't wait");
    first.release();
    let second = second.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = second.expect("it ended");

    // Its window can open for that first request, but by the next one it's quitting.
    let (sender, asked) = mpsc::channel();
    let quitting = AtomicBool::new(false);
    second.when_opened_again(move || {
        let _ = sender.send(());
        !quitting.swap(true, Relaxed)
    });
    asked.recv_timeout(Duration::from_secs(5)).unwrap();
    // It answers just after that.
    thread::sleep(Duration::from_millis(100));

    let third = claim_on_a_thread();
    let waited = third.recv_timeout(Duration::from_millis(300));
    assert!(waited.is_err(), "it didn't wait");
    second.release();
    let third = third.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(third.is_some(), "it ended");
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
