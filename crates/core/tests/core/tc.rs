//! TC pulsing the throttle trigger, from made-up pages.

use std::collections::BTreeSet;
use std::time::Duration;

use feedback_core::State::{Driving, Resuming};

use crate::ace::{Ace, FULL, TC_RELEASE};

/// On the throttle with TC working and the throttle trigger 60% pressed, where its resistance is 93
/// out of 255.
fn tc() -> Ace {
    let mut ace = Ace::driving();
    ace.positions.throttle = 0.6;
    ace.set_throttle(0.8, true);
    ace
}

/// Balanced's forces there: letting go, then pushing back.
const FORCES: [u8; 2] = [37, 140];

#[test]
fn it_beats_25_times_a_second_and_pushes_back_for_half_of_each() {
    let mut ace = tc();
    ace.run(100);
    let forces: Vec<_> = (0..2500)
        .map(|_| {
            ace.run(4);
            ace.throttle_force().unwrap()
        })
        .collect();
    let every_force: BTreeSet<_> = forces.iter().copied().collect();
    assert_eq!(every_force, BTreeSet::from(FORCES));
    let beats = forces.windows(2).filter(|pair| pair[0] < pair[1]);
    assert_eq!(beats.count(), 250);
    let pushing_back = forces.iter().filter(|&&force| force == FORCES[1]).count();
    assert!(
        (1230..=1270).contains(&pushing_back),
        "{pushing_back} of 2500"
    );
}

#[test]
fn it_fades_in_over_10_ms() {
    let mut ace = tc();
    ace.run(4);
    // 40% and 80% of the way from 93 to 140, and then all of it.
    for expected in [112, 131, 140] {
        ace.run(4);
        assert_eq!(ace.throttle_force(), Some(expected));
    }
}

#[test]
fn it_holds_for_100_ms_and_then_fades_out_over_60() {
    let mut ace = tc();
    ace.run(100);
    ace.set_throttle(0.8, false);
    // The first of these steps is the one that notices.
    for _ in 0..26 {
        ace.run(4);
        let force = ace.throttle_force().unwrap();
        assert!(FORCES.contains(&force), "{force} at {:?}", ace.now);
    }
    ace.run(56);
    let force = ace.throttle_force().unwrap();
    assert!((85..=100).contains(&force), "{force}");
    ace.run(8);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn gaps_under_100_ms_do_not_interrupt_it() {
    let mut steady = tc();
    let mut gappy = tc();
    for step in 0..500 {
        // On for 8 ms, then off for 96.
        gappy.set_throttle(0.8, step % 26 < 2);
        steady.run(4);
        gappy.run(4);
        assert_eq!(gappy.frame, steady.frame, "at {:?}", steady.now);
    }
}

#[test]
fn it_keeps_time_when_steps_are_late() {
    // The hold and the fade out both end within a late step.
    for (late_ms, felt) in [(120, true), (156, true), (168, false)] {
        let mut on_time = tc();
        let mut late = tc();
        for ace in [&mut on_time, &mut late] {
            ace.run(100);
            ace.set_throttle(0.8, false);
            ace.run(4);
        }
        on_time.run(late_ms);
        late.now += Duration::from_millis(u64::from(late_ms) - 4);
        late.run(4);
        let forces = [&on_time, &late].map(|ace| ace.throttle_force());
        assert_eq!(forces[0].is_some(), felt, "after {late_ms} ms");
        match forces {
            [Some(on_time), Some(late)] => assert!(on_time.abs_diff(late) <= 1, "{forces:?}"),
            _ => assert_eq!(forces[0], forces[1]),
        }
    }
}

#[test]
fn it_needs_the_throttle_past_2_percent() {
    for (gas, felt) in [(0.02, false), (0.021, true)] {
        let mut ace = tc();
        ace.set_throttle(gas, true);
        ace.run(8);
        assert_eq!(ace.throttle_force().is_some(), felt, "at {gas}");
    }
}

#[test]
fn it_only_changes_the_throttle_trigger() {
    let mut ace = tc();
    ace.positions.brake = 1.0;
    ace.set_braking(1.0, false);
    for _ in 0..50 {
        ace.run(4);
        assert_eq!(ace.frame.brake_trigger, FULL.brake_trigger);
    }
}

#[test]
fn it_ends_as_usual_while_resuming() {
    let mut ace = tc();
    ace.run(100);
    assert_eq!(ace.stall(104), [Driving, Resuming]);
    assert!(ace.throttle_force().is_some());
    ace.stall(TC_RELEASE.as_millis() as u32);
    assert_eq!(ace.frame, FULL);
}
