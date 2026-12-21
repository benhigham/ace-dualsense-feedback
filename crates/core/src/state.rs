use std::time::Duration;

use crate::pages::Pages;

/// Whether effects should run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Paused, in a menu or watching a replay, or ACE is closed or hung.
    #[default]
    Idle,
    /// ACE says it's live, but its telemetry isn't fresh: usually because the values are still
    /// fading back in after a pause.
    Resuming,
    /// ACE is live and its telemetry is fresh and plausible.
    Driving,
}

/// How long the counter can stop for before the telemetry no longer counts as fresh.
pub(crate) const FRESH: Duration = Duration::from_millis(100);

/// How long the counter can stop for before ACE counts as hung. A resume takes 2 seconds.
const HUNG: Duration = Duration::from_secs(3);

/// Follows ACE's status and physics counter from step to step, to work out the state.
#[derive(Debug, Default)]
pub(crate) struct StateTracker {
    counter: Option<i32>,
    /// When the counter last moved, or when ACE became live if that was later.
    still_since: Duration,
    live: bool,
    /// Whether the counter has moved since ACE became live. It runs during a pause and then stops
    /// for the 2 seconds of a resume, so a recent move alone doesn't mean the values are back.
    moved_since_live: bool,
}

impl StateTracker {
    /// A physics frame that isn't plausible is skipped, as if the counter hadn't moved.
    pub(crate) fn update(&mut self, now: Duration, pages: &Pages, plausible: bool) -> State {
        let live = pages.live();
        let counter = match plausible {
            true => pages.counter().filter(|_| pages.ace_running),
            false => self.counter,
        };
        let moved = counter != self.counter;
        if moved || (live && !self.live) {
            self.still_since = now;
        }
        self.counter = counter;
        // A move in the same step as the status might have come before it, so it doesn't count.
        self.moved_since_live = live && self.live && (self.moved_since_live || moved);
        self.live = live;

        let still_for = now.saturating_sub(self.still_since);
        if !live || still_for >= HUNG {
            State::Idle
        } else if self.moved_since_live && still_for <= FRESH {
            State::Driving
        } else {
            State::Resuming
        }
    }
}
