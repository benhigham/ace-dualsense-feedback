/// ACE's graphics status while the player is in the car and not paused.
pub(crate) const LIVE: i32 = 2;

/// ACE's shared-memory pages as they are now, exactly as ACE wrote them.
///
/// A page is `None` while it isn't open. The physics and graphics pages each start with their
/// packet counter. The source must check that it didn't change during the copy, and never pass on a
/// half-written page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pages<'a> {
    pub ace_running: bool,
    pub physics: Option<&'a [u8]>,
    pub graphics: Option<&'a [u8]>,
    pub static_page: Option<&'a [u8]>,
}

impl Pages<'_> {
    /// ACE's own status, from the graphics page: 0 off, 1 replay, 2 live, 3 paused.
    pub(crate) fn status(&self) -> Option<i32> {
        int(self.graphics?, 4)
    }

    /// The physics page's packet counter, which ACE moves on with every physics frame.
    pub(crate) fn counter(&self) -> Option<i32> {
        int(self.physics?, 0)
    }
}

fn int(page: &[u8], offset: usize) -> Option<i32> {
    let bytes = page.get(offset..)?.first_chunk()?;
    Some(i32::from_le_bytes(*bytes))
}
