//! Makes sure that only one copy of the app uses the controller. Opening it again shows the window
//! of the copy that's already running.
//!
//! The running copy holds a mutex, which Windows frees however the copy ends. A second copy asks it
//! to open its window through one Windows event, and it answers through another if it can. A copy
//! that's still starting or already quitting doesn't answer, so the second one keeps asking, and
//! takes over if the first ends.
//!
//! The names are only shared within a Windows session, and each signed-in user has their own.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_ABANDONED_0, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, ReleaseMutex, ResetEvent, SetEvent,
    WaitForMultipleObjects,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::to_wide;
use crate::message::TITLE;

/// How often a copy that's waiting asks for the window, in milliseconds.
const ASK_EVERY_MS: u32 = 100;

/// Until this is released, no other copy of the app can use the controller.
pub struct OnlyCopy(Arc<Shared>);

struct Shared {
    /// Held by the running copy.
    running: OwnedHandle,
    /// Asks the running copy to open its window.
    open: OwnedHandle,
    /// Says that the running copy is opening its window.
    answered: OwnedHandle,
    /// Tells this copy's own threads to stop. Other copies don't share it.
    released: OwnedHandle,
}

impl OnlyCopy {
    /// Returns nothing if another copy is running and has been asked to open its window. Only
    /// copies with the same scope count. Players' is empty.
    ///
    /// This waits while another copy is running but has no window to open.
    pub fn claim(scope: &str) -> io::Result<Option<Self>> {
        let name = |what| to_wide(&format!(r"Local\{TITLE} {what}{scope}"));
        let shared = Arc::new(Shared {
            running: mutex(&name("running"))?,
            open: event(Some(&name("open")), Reset::ByWaiting)?,
            answered: event(Some(&name("answered")), Reset::ByWaiting)?,
            released: event(None, Reset::ByHand)?,
        });
        let (sender, claimed) = mpsc::channel();
        // Only the thread that has a mutex can let go of it, so it gets a thread of its own.
        thread::spawn({
            let shared = shared.clone();
            move || {
                let claimed = shared.claim();
                let is_ours = matches!(claimed, Ok(true));
                let _ = sender.send(claimed);
                if is_ours {
                    let _ = wait_for_any(&[&shared.released], INFINITE);
                    // SAFETY: the handle is open, and this thread has the mutex.
                    unsafe { ReleaseMutex(shared.running.as_raw_handle()) };
                }
            }
        });
        let is_ours = claimed.recv().map_err(io::Error::other)??;
        Ok(is_ours.then_some(Self(shared)))
    }

    /// Calls `open` on another thread when the player opens the app again. It returns whether the
    /// window is opening. If not, the other copy waits for this one to end.
    pub fn when_opened_again(&self, open: impl Fn() -> bool + Send + 'static) {
        let shared = self.0.clone();
        thread::spawn(move || {
            while let Ok(Some(1)) = wait_for_any(&[&shared.released, &shared.open], INFINITE) {
                if open() {
                    set(&shared.answered);
                }
            }
        });
    }

    /// Lets another copy run from now on. Call this once this one has let go of the controller, if
    /// it could take a while to end.
    pub fn release(&self) {
        set(&self.0.released);
    }
}

impl Drop for OnlyCopy {
    fn drop(&mut self) {
        self.release();
    }
}

impl Shared {
    /// Whether this copy is now the only one. If not, the other one is opening its window.
    fn claim(&self) -> io::Result<bool> {
        if wait_for_any(&[&self.running], 0)?.is_some() {
            return Ok(true);
        }
        // The player has just started this copy, so Windows lets it bring a window to the front.
        // This passes that on. If it fails, the window may only flash.
        // SAFETY: it takes no pointers.
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        loop {
            // An answer from before this request may be from a copy that's quitting by now. If it
            // was for another copy that's waiting, that one asks again.
            reset(&self.answered);
            // Asked again each time, because one answer is only enough for one copy, and several
            // can be waiting.
            set(&self.open);
            // The mutex comes first, because it counts if the other copy ended after answering.
            if let Some(ready) = wait_for_any(&[&self.running, &self.answered], ASK_EVERY_MS)? {
                return Ok(ready == 0);
            }
        }
    }
}

fn mutex(name: &[u16]) -> io::Result<OwnedHandle> {
    // SAFETY: the name is null-terminated and outlives the call, and the other pointer can be null.
    owned(unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) })
}

/// What makes an event stop being set.
enum Reset {
    /// Ending one wait.
    ByWaiting,
    ByHand,
}

fn event(name: Option<&[u16]>, reset: Reset) -> io::Result<OwnedHandle> {
    let name = name.map_or(ptr::null(), <[u16]>::as_ptr);
    let by_hand = matches!(reset, Reset::ByHand).into();
    // SAFETY: the name is null-terminated and outlives the call, or null for none, and the other
    // pointer can be null.
    owned(unsafe { CreateEventW(ptr::null(), by_hand, 0, name) })
}

/// Takes a handle that Windows has just made, or its reason for not making one.
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    match handle.is_null() {
        true => Err(io::Error::last_os_error()),
        // SAFETY: the handle is open, and nothing else owns it.
        false => Ok(unsafe { OwnedHandle::from_raw_handle(handle) }),
    }
}

fn set(event: &OwnedHandle) {
    // SAFETY: the handle is open.
    unsafe { SetEvent(event.as_raw_handle()) };
}

fn reset(event: &OwnedHandle) {
    // SAFETY: the handle is open.
    unsafe { ResetEvent(event.as_raw_handle()) };
}

/// Waits for this many milliseconds, and returns the first of these that's ready, if any. A mutex
/// then belongs to this thread, including one whose program ended without letting go of it.
fn wait_for_any(any: &[&OwnedHandle], time: u32) -> io::Result<Option<usize>> {
    let handles: Vec<_> = any.iter().map(|handle| handle.as_raw_handle()).collect();
    let count = handles.len() as u32;
    // SAFETY: the handles are open, and there are as many as it says.
    let ended = unsafe { WaitForMultipleObjects(count, handles.as_ptr(), 0, time) };
    for first in [WAIT_OBJECT_0, WAIT_ABANDONED_0] {
        if (first..first + count).contains(&ended) {
            return Ok(Some((ended - first) as usize));
        }
    }
    match ended {
        WAIT_TIMEOUT => Ok(None),
        _ => Err(io::Error::last_os_error()),
    }
}
