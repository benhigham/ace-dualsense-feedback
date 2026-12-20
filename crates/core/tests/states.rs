//! Made-up pages in, status and controller frames out.

use std::time::Duration;

use feedback_core::State::{self, Driving, Idle, Resuming};
use feedback_core::{Colour, ControllerFrame, Core, Pages, Rumble, Settings, Trigger};

const OFF: ControllerFrame = ControllerFrame {
    brake_trigger: Trigger::Off,
    throttle_trigger: Trigger::Off,
    lightbar: Colour {
        red: 0,
        green: 0,
        blue: 0,
    },
    rumble: Rumble { heavy: 0, light: 0 },
};

const REPLAY: i32 = 1;
const LIVE: i32 = 2;
const PAUSED: i32 = 3;

/// A graphics page the size ACE publishes, with only the status filled in.
fn graphics(status: i32) -> Vec<u8> {
    let mut page = vec![0; 8192];
    page[4..8].copy_from_slice(&status.to_le_bytes());
    page
}

/// A made-up ACE, watched by the core every 4 ms.
struct Ace {
    core: Core,
    now: Duration,
    running: bool,
    status: i32,
    counter: i32,
}

impl Ace {
    /// ACE as the app finds it, with its counter at some value the app hasn't seen before.
    fn found(status: i32) -> Self {
        Self {
            core: Core::default(),
            now: Duration::ZERO,
            running: true,
            status,
            counter: 1000,
        }
    }

    /// ACE after 400 ms of driving, when the counter has only just moved.
    fn driving() -> Self {
        let mut ace = Self::found(LIVE);
        assert_eq!(ace.run(400), [Resuming, Driving]);
        ace
    }

    /// Steps the core with the pages as they are, then moves the clock on.
    fn step(&mut self) -> State {
        let mut physics = vec![0; 4096];
        physics[..4].copy_from_slice(&self.counter.to_le_bytes());
        self.step_with(Some(&physics), Some(&graphics(self.status)))
    }

    /// Every output should be off whatever happens, so every step checks that too.
    fn step_with(&mut self, physics: Option<&[u8]>, graphics: Option<&[u8]>) -> State {
        let pages = Pages {
            ace_running: self.running,
            physics,
            graphics,
            static_page: None,
        };
        let (status, frame) = self.core.step(self.now, &pages, &Settings::default());
        assert_eq!(frame, OFF, "at {:?}", self.now);
        self.now += Duration::from_millis(4);
        status.state
    }

    /// Steps for `ms` with the counter moving every time. Returns each state it went through.
    fn run(&mut self, ms: u32) -> Vec<State> {
        self.steps(ms, 1)
    }

    /// Steps for `ms` with the counter still. Returns each state it went through.
    fn stall(&mut self, ms: u32) -> Vec<State> {
        self.steps(ms, 0)
    }

    fn steps(&mut self, ms: u32, counter_change: i32) -> Vec<State> {
        let mut states: Vec<_> = (0..ms / 4)
            .map(|_| {
                self.counter += counter_change;
                self.step()
            })
            .collect();
        states.dedup();
        states
    }
}

#[test]
fn driving_once_the_counter_moves_while_ace_is_live() {
    let mut ace = Ace::found(LIVE);
    assert_eq!(ace.step(), Resuming);
    assert_eq!(ace.run(1000), [Driving]);
}

#[test]
fn a_counter_that_stops_for_up_to_100_ms_is_still_driving() {
    let mut ace = Ace::driving();
    assert_eq!(ace.stall(96), [Driving]);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn a_counter_that_stops_for_over_100_ms_is_resuming_until_it_moves() {
    let mut ace = Ace::driving();
    assert_eq!(ace.stall(104), [Driving, Resuming]);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn a_counter_that_stops_for_over_3_s_is_idle_until_it_moves() {
    let mut ace = Ace::driving();
    assert_eq!(ace.stall(2996), [Driving, Resuming]);
    assert_eq!(ace.stall(8), [Idle]);
    assert_eq!(ace.stall(60_000), [Idle]);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn a_resume_is_not_driving_until_the_counter_moves_again() {
    let mut ace = Ace::driving();
    ace.status = PAUSED;
    assert_eq!(ace.run(10_000), [Idle]);
    // The counter runs right up to the resume, so it can move in the same step as the status.
    ace.status = LIVE;
    ace.counter += 1;
    assert_eq!(ace.stall(2000), [Resuming]);
    ace.counter += 668;
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn a_resume_gets_its_full_3_s_though_the_counter_stopped_during_the_pause() {
    let mut ace = Ace::driving();
    ace.status = PAUSED;
    assert_eq!(ace.stall(10_000), [Idle]);
    ace.status = LIVE;
    assert_eq!(ace.stall(3000), [Resuming]);
    assert_eq!(ace.stall(400), [Idle]);
}

#[test]
fn idle_at_once_when_ace_closes_though_its_last_status_was_live() {
    let mut ace = Ace::driving();
    ace.running = false;
    assert_eq!(ace.stall(400), [Idle]);
}

#[test]
fn ace_starting_again_is_not_driving_until_its_counter_moves() {
    let mut ace = Ace::driving();
    ace.running = false;
    ace.stall(400);
    ace.running = true;
    ace.counter = 1;
    assert_eq!(ace.stall(400), [Resuming]);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn idle_whenever_ace_is_not_live_though_the_counter_moves() {
    for status in [0, REPLAY, PAUSED] {
        let mut ace = Ace::found(status);
        assert_eq!(ace.run(400), [Idle], "status {status}");
    }
}

#[test]
fn idle_without_readable_pages() {
    let live = graphics(LIVE);
    let physics = vec![0; 4096];
    for graphics in [None, Some(&[][..]), Some(&live[..6])] {
        let state = Ace::found(LIVE).step_with(Some(&physics), graphics);
        assert_eq!(state, Idle, "graphics {graphics:?}");
    }
    for physics in [None, Some(&[][..]), Some(&physics[..3])] {
        let state = Ace::found(LIVE).step_with(physics, Some(&live));
        assert_eq!(state, Idle, "physics {physics:?}");
    }
}
