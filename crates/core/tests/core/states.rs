//! Driving, Resuming and Idle, from made-up pages.

use feedback_core::State::{Driving, Idle, Resuming};

use crate::ace::{Ace, LIVE, PAUSED, REPLAY};

#[test]
fn driving_once_the_counter_moves_while_ace_is_live() {
    let mut ace = Ace::found(LIVE);
    assert_eq!(ace.step().state, Resuming);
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
fn idle_without_both_pages() {
    let ace = Ace::found(LIVE);
    let (physics, graphics) = (ace.physics.clone(), ace.graphics.clone());
    let status = Ace::found(LIVE).step_with(physics.as_deref(), None);
    assert_eq!(status.state, Idle, "without graphics");
    let status = Ace::found(LIVE).step_with(None, graphics.as_deref());
    assert_eq!(status.state, Idle, "without physics");
}

#[test]
fn the_status_says_whether_ace_is_running() {
    let mut ace = Ace::found(PAUSED);
    let open = ace.step();
    assert_eq!((open.state, open.ace_running), (Idle, true));

    ace.running = false;
    let closed = ace.step();
    assert_eq!((closed.state, closed.ace_running), (Idle, false));
}
