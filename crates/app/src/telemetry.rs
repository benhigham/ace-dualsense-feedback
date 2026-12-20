//! What live telemetry and playback share.

use std::time::Duration;

use feedback_core::Pages;

/// How often the core is stepped, which is about how often the controller reports.
pub const STEP: Duration = Duration::from_millis(4);

/// The latest pages from a telemetry source. A page is `None` while it isn't open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Latest {
    pub ace_running: bool,
    pub physics: Option<Vec<u8>>,
    pub graphics: Option<Vec<u8>>,
    pub static_page: Option<Vec<u8>>,
}

impl Latest {
    pub fn pages(&self) -> Pages<'_> {
        Pages {
            ace_running: self.ace_running,
            physics: self.physics.as_deref(),
            graphics: self.graphics.as_deref(),
            static_page: self.static_page.as_deref(),
        }
    }
}
