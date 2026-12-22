//! The calls to Windows that the app needs, wrapped so that they're safe to use.

use std::cell::{OnceCell, RefCell};
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::ops::ControlFlow;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::ptr;
use std::slice;
use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicU64,
    Ordering::{Acquire, Relaxed},
    fence,
};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WAIT_TIMEOUT, WPARAM,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    SetConsoleCtrlHandler, SetStdHandle,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    OpenFileMappingW, UnmapViewOfFile, VirtualQuery,
};
use windows_sys::Win32::System::Power::RegisterSuspendResumeNotification;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_SYNCHRONIZE, ProcessPowerThrottling,
    SetProcessInformation, SetThreadPriority, THREAD_PRIORITY_HIGHEST, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, EndMenu,
    GetMessageW, KillTimer, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MSG, MessageBoxW,
    PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PostQuitMessage, RegisterClassW, SetTimer,
    TranslateMessage, WM_CLOSE, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION, WNDCLASSW,
};
use windows_sys::core::BOOL;

use crate::message::TITLE;

mod only_copy;
pub use only_copy::OnlyCopy;

/// Prints in the terminal that the app was started from, if there is one. Windows only sets that up
/// by itself for command-line programs. Output that's sent to a file or another program stays
/// there. Call this before printing anything.
pub fn print_in_terminal() {
    let outputs = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|output| {
        // SAFETY: neither takes any pointers, and a handle that isn't valid has an unknown type.
        // They're asked before attaching, which can replace the handles.
        unsafe {
            let handle = GetStdHandle(output);
            (output, handle, GetFileType(handle))
        }
    });
    // SAFETY: it takes no pointers. It fails if the app wasn't started from a terminal.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }
    for (output, handle, kind) in outputs {
        let handle = if kind != FILE_TYPE_UNKNOWN {
            handle
        } else if let Ok(terminal) = File::options().read(true).write(true).open("CONOUT$") {
            // Left open for as long as the app runs.
            terminal.into_raw_handle()
        } else {
            continue;
        };
        // SAFETY: the handle is open, and nothing closes it.
        unsafe { SetStdHandle(output, handle) };
    }
}

/// What `terminal_ends_app` calls, because Windows can't carry it.
static BEFORE_END: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Calls `act` on another thread before Ctrl+C or closing the terminal ends the app. It has to be
/// quick, because Windows only waits about 5 seconds. Only the first call of this has any effect.
pub fn before_terminal_ends_app(act: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    if BEFORE_END.set(Box::new(act)).is_err() {
        return Ok(());
    }
    // SAFETY: the function matches what Windows calls, and lasts as long as the app.
    match unsafe { SetConsoleCtrlHandler(Some(terminal_ends_app), 1) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

unsafe extern "system" fn terminal_ends_app(_: u32) -> BOOL {
    if let Some(act) = BEFORE_END.get() {
        act();
    }
    // Not handled, so Windows goes on to end the app.
    0
}

/// Shows an error in a message box, and waits until the player closes it.
pub fn show_message(text: &str) {
    let [text, title] = [text, TITLE].map(to_wide);
    let style = MB_OK | MB_ICONERROR | MB_SETFOREGROUND;
    // SAFETY: both are null-terminated and outlive the call, and it doesn't need a window.
    unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), style) };
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Asks Windows not to slow this program down while it's behind a full-screen game. The app still
/// works if Windows refuses, only less steadily.
pub fn stay_at_full_speed() {
    let ask = |what| {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: what,
            StateMask: 0,
        };
        // SAFETY: the handle always means this process, and the state outlives the call, which is
        // given its size.
        let accepted = unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of_val(&state) as u32,
            )
        };
        accepted != 0
    };
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    // Windows 10 doesn't know about the timer, and refuses the whole request.
    let _ = ask(speed | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION) || ask(speed);
}

/// Lets this thread run ahead of the game's. Only for a thread that sleeps most of the time.
pub fn raise_thread_priority() {
    // SAFETY: the handle always means this thread. If it fails, the priority stays as it was.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}

type OnTick = Box<dyn FnMut() -> ControlFlow<()>>;

thread_local! {
    /// What `handle_messages` calls on this thread, because a timer can't carry it.
    static ON_TICK: RefCell<Option<OnTick>> = const { RefCell::new(None) };
}

/// Handles the messages for this thread's windows until `on_tick` says to stop. It's called about
/// this often, even while a menu is open, which has a message loop of its own.
pub fn handle_messages(
    every: Duration,
    on_tick: impl FnMut() -> ControlFlow<()> + 'static,
) -> io::Result<()> {
    ON_TICK.set(Some(Box::new(on_tick)));
    // SAFETY: with no window, the timer belongs to this thread, and `tick` matches what it calls.
    let timer = unsafe { SetTimer(ptr::null_mut(), 0, every.as_millis() as u32, Some(tick)) };
    if timer == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut message = MSG::default();
    let result = loop {
        // SAFETY: the message is writable.
        match unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } {
            0 => break Ok(()),
            -1 => break Err(io::Error::last_os_error()),
            _ => {}
        }
        // SAFETY: the message was filled in just above.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    };
    // SAFETY: the timer was started on this thread, and only stops here.
    unsafe { KillTimer(ptr::null_mut(), timer) };
    ON_TICK.set(None);
    result
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    let stop = ON_TICK.with_borrow_mut(|on_tick| on_tick.as_mut().is_some_and(|f| f().is_break()));
    if stop {
        // SAFETY: neither takes any pointers. A menu that's open would keep its own loop going.
        unsafe {
            EndMenu();
            PostQuitMessage(0);
        }
    }
}

/// Whether Windows is about to stop the app from running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcChange {
    /// It's about to sleep, shut down or sign the player out.
    Stopping,
    /// It has woken, or it isn't shutting down after all.
    CarryingOn,
}

thread_local! {
    /// What `pc_message` calls on this thread, because Windows can't carry it.
    static ON_PC_CHANGE: OnceCell<Box<dyn Fn(PcChange)>> = const { OnceCell::new() };
}

/// Calls `act` on another thread before Windows stops the app, and after it carries on. Windows
/// waits for it, but only about 2 seconds before sleep and 5 before shutting down. It can be called
/// several times for the same thing. Only the first call of this in the app works.
///
/// It makes a hidden window for this, because the app's own can be missing, and Windows only sends
/// these messages to real windows.
pub fn on_pc_change(act: impl Fn(PcChange) + Send + 'static) -> io::Result<()> {
    let (sender, started) = mpsc::channel();
    thread::spawn(move || {
        ON_PC_CHANGE.with(|on_change| {
            let _ = on_change.set(Box::new(act));
        });
        let window = open_hidden_window();
        let opened = window.is_ok();
        let _ = sender.send(window);
        if opened {
            handle_all_messages();
        }
    });
    started.recv().map_err(io::Error::other)?
}

/// Opens it on this thread, which has to handle its messages from then on.
fn open_hidden_window() -> io::Result<()> {
    let class_name = to_wide("ACE DualSense Feedback power");
    // SAFETY: a null name means this program, and nothing else is passed.
    let program = unsafe { GetModuleHandleW(ptr::null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(pc_message),
        hInstance: program,
        lpszClassName: class_name.as_ptr(),
        ..Default::default()
    };
    // SAFETY: the class name is null-terminated and outlives both calls, `pc_message` matches what
    // Windows calls and lasts as long as the app, and the other pointers are allowed to be null.
    let window = unsafe {
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            program,
            ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    // PCs with Modern Standby only tell windows that ask. If it fails, the others still do.
    // SAFETY: the window was opened just above, and is never closed.
    unsafe { RegisterSuspendResumeNotification(window, DEVICE_NOTIFY_WINDOW_HANDLE) };
    Ok(())
}

/// Handles messages for as long as the app runs.
fn handle_all_messages() {
    let mut message = MSG::default();
    // SAFETY: the message is writable, and it's only handled once it has been filled in.
    unsafe {
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn pc_message(
    window: HWND,
    message: u32,
    what: WPARAM,
    more: LPARAM,
) -> LRESULT {
    let tell = |pc| {
        ON_PC_CHANGE.with(|on_change| {
            if let Some(act) = on_change.get() {
                act(pc);
            }
        });
    };
    match (message, what as u32) {
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => tell(PcChange::Stopping),
        // Windows always sends this one when it wakes, whatever woke it.
        (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC) => tell(PcChange::CarryingOn),
        // It asks first, and then says whether it's really going to.
        (WM_QUERYENDSESSION, _) => tell(PcChange::Stopping),
        (WM_ENDSESSION, really) => {
            tell(match really {
                0 => PcChange::CarryingOn,
                _ => PcChange::Stopping,
            });
            return 0;
        }
        // Something that closes every window mustn't stop the app from getting these.
        (WM_CLOSE, _) => return 0,
        // SAFETY: these are exactly what Windows sent.
        _ => return unsafe { DefWindowProcW(window, message, what, more) },
    }
    // Yes, go ahead.
    1
}

/// Another program that was running when it was found.
pub struct Process(OwnedHandle);

impl Process {
    /// Finds a running program by its file name. This takes a few milliseconds, because it lists
    /// every process.
    pub fn find(file_name: &str) -> Option<Self> {
        // SAFETY: it takes no pointers.
        let list = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if list == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: the handle was opened just above, and nothing else owns it.
        let list = unsafe { OwnedHandle::from_raw_handle(list) };

        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: the list is open, and the entry is writable and gives its own size.
        let mut more = unsafe { Process32FirstW(list.as_raw_handle(), &mut entry) };
        while more != 0 {
            if has_name(&entry, file_name)
                && let Some(process) = Self::open(entry.th32ProcessID)
                && process.is_running()
            {
                return Some(process);
            }
            // SAFETY: as for the first entry.
            more = unsafe { Process32NextW(list.as_raw_handle(), &mut entry) };
        }
        None
    }

    fn open(id: u32) -> Option<Self> {
        // SAFETY: it takes no pointers.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
        // SAFETY: the handle isn't null, was opened just above, and nothing else owns it.
        (!handle.is_null()).then(|| Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    pub fn is_running(&self) -> bool {
        // SAFETY: the handle is open for as long as `self` is. A wait of 0 ms only looks.
        let wait = unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) };
        wait == WAIT_TIMEOUT
    }
}

fn has_name(entry: &PROCESSENTRY32W, file_name: &str) -> bool {
    let name = entry.szExeFile.split(|&unit| unit == 0).next();
    OsString::from_wide(name.unwrap_or_default()).eq_ignore_ascii_case(file_name)
}

/// ACE writes every 3 ms and a copy takes microseconds, so the second try nearly always works.
const COPY_TRIES: u32 = 10;

/// One of ACE's shared-memory pages, open for reading only.
///
/// Windows keeps a page for as long as any program has it open, so drop this when ACE ends.
pub struct SharedPage {
    /// Kept open so that this stays the same page as ACE's, even if ACE closes it and opens it
    /// again.
    _page: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    size: usize,
}

impl SharedPage {
    /// Opens a page if it exists, and never creates it.
    pub fn open(name: &str) -> Option<Self> {
        let name = to_wide(name);
        // SAFETY: the name is null-terminated and outlives the call.
        let page = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
        if page.is_null() {
            return None;
        }
        // SAFETY: the handle was opened just above, and nothing else owns it.
        let page = unsafe { OwnedHandle::from_raw_handle(page) };
        // SAFETY: the handle is open, and 0 bytes asks for the whole page.
        let view = unsafe { MapViewOfFile(page.as_raw_handle(), FILE_MAP_READ, 0, 0, 0) };
        if view.Value.is_null() {
            return None;
        }
        // From here on, dropping it unmaps the view.
        let mut page = Self {
            _page: page,
            view,
            size: 0,
        };
        let mut region = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: the view is mapped, and the region is writable and as big as it says.
        let written = unsafe { VirtualQuery(view.Value, &mut region, size_of_val(&region)) };
        page.size = region.RegionSize;
        (written != 0).then_some(page)
    }

    /// Replaces `bytes` with the page as it is now. Returns false if ACE changed it during every
    /// try, which leaves `bytes` half-written.
    pub fn copy_to(&self, bytes: &mut Vec<u8>) -> bool {
        let words = self.words();
        bytes.resize(size_of_val(words), 0);
        (0..COPY_TRIES).any(|_| {
            let before = self.counter();
            fence(Acquire);
            for (bytes, word) in bytes.as_chunks_mut().0.iter_mut().zip(words) {
                *bytes = word.load(Relaxed).to_ne_bytes();
            }
            fence(Acquire);
            self.counter() == before
        })
    }

    /// The packet counter in the page's first 4 bytes. The static page has text there instead,
    /// which doesn't change once it's written.
    fn counter(&self) -> u32 {
        self.words()[0].load(Relaxed) as u32
    }

    /// The page in pieces that can be read while ACE is writing to it.
    fn words(&self) -> &[AtomicU64] {
        // SAFETY: the view is mapped and readable for `size` bytes for as long as `self` is, and
        // starts on a memory page, so it's aligned. Any bytes make a valid `AtomicU64`.
        //
        // The memory is read-only here. Relaxed loads of 8 bytes are allowed on that on x86-64,
        // the only Windows ACE runs on, and nothing else is done with these.
        //
        // ACE's writes are in another process, so Rust's rules can't cover them. Atomics stop the
        // compiler from assuming that the bytes hold still, and the processor makes each load
        // whole. `copy_to` checks for a mix of old and new loads.
        unsafe { slice::from_raw_parts(self.view.Value.cast(), self.size / 8) }
    }
}

impl Drop for SharedPage {
    fn drop(&mut self) {
        // SAFETY: the view was mapped in `open`, and nothing can use it after this.
        unsafe { UnmapViewOfFile(self.view) };
    }
}
