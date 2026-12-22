//! What the window and the tray show.

use feedback_core::Status;

/// The core's status, and what only the app around it knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppStatus {
    pub core: Status,
    /// False only once the app has looked for a controller and there isn't one it can use.
    pub controller_found: bool,
}

impl Default for AppStatus {
    fn default() -> Self {
        Status::default().into()
    }
}

/// The status when there's a controller, or no need for one.
impl From<Status> for AppStatus {
    fn from(core: Status) -> Self {
        Self {
            core,
            controller_found: true,
        }
    }
}
