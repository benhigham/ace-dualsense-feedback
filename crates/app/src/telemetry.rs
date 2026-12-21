//! What live telemetry and playback share.

use std::time::Duration;

use feedback_core::Pages;

use crate::recording::{Content, PageKind};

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

    pub fn update(&mut self, content: Content) {
        match content {
            Content::Page(kind, data) => *self.page(kind) = Some(data),
            Content::PageClosed(kind) => *self.page(kind) = None,
            Content::AceStarted => self.ace_running = true,
            Content::AceExited => self.ace_running = false,
            Content::Other => {}
        }
    }

    pub fn page(&mut self, kind: PageKind) -> &mut Option<Vec<u8>> {
        match kind {
            PageKind::Physics => &mut self.physics,
            PageKind::Graphics => &mut self.graphics,
            PageKind::Static => &mut self.static_page,
        }
    }

    /// What a recording has to say at its start for playback to end up with these pages.
    pub fn contents(&self) -> impl Iterator<Item = Content> {
        let page = |kind, page: &Option<Vec<u8>>| Some(Content::Page(kind, page.clone()?));
        [
            self.ace_running.then_some(Content::AceStarted),
            page(PageKind::Graphics, &self.graphics),
            page(PageKind::Physics, &self.physics),
            page(PageKind::Static, &self.static_page),
        ]
        .into_iter()
        .flatten()
    }
}
