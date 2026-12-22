//! The limiter pulsing the throttle trigger, from made-up pages.

use std::time::Duration;

use feedback_core::State::{Driving, Resuming};

use crate::ace::{Ace, FULL, REDLINE};

/// On the throttle with the throttle trigger 60% pressed, where its resistance is 93 out of 255.
fn on_throttle() -> Ace {
    let mut ace = Ace::driving();
    ace.positions.throttle = 0.6;
    ace.set_throttle(1.0, false);
    ace
}

/// Steps for `ms` with the rpm this far below the redline.
fn run_below(ace: &mut Ace, below: u16, ms: u32) {
    ace.set_rpm(REDLINE - below);
    ace.run(ms);
}

#[test]
fn it_pushes_back_during_each_cut_and_lets_go_between_them() {
    // The i30 N cuts about 16 times a second, and the AMG about 35.
    for between_ms in [48, 16] {
        let mut ace = on_throttle();
        run_below(&mut ace, 0, 40);
        for _ in 0..50 {
            run_below(&mut ace, 35, between_ms - 4);
            for (below, expected) in [(35, 19), (30, 199), (0, 199), (30, 199)] {
                run_below(&mut ace, below, 4);
                assert_eq!(ace.throttle_force(), Some(expected), "{below} below");
            }
        }
    }
}

/// On the limiter for long enough to be felt in full, with the engine cutting at the last step.
fn cutting() -> Ace {
    let mut ace = on_throttle();
    run_below(&mut ace, 0, 40);
    assert_eq!(ace.throttle_force(), Some(199));
    ace
}

/// Whether it's felt while the engine cuts.
fn felt(mut ace: Ace) -> bool {
    run_below(&mut ace, 0, 40);
    ace.throttle_force().is_some()
}

#[test]
fn it_is_not_felt_near_the_redline_without_a_cut() {
    let mut ace = on_throttle();
    for below in [180, 100, 35, 31] {
        run_below(&mut ace, below, 1000);
        assert_eq!(ace.frame, FULL, "{below} below");
    }
}

#[test]
fn it_lasts_for_150_ms_after_a_cut_and_then_fades_out_over_100() {
    let mut ace = cutting();
    for ms in (4..=148).step_by(4) {
        run_below(&mut ace, 35, 4);
        assert_eq!(ace.throttle_force(), Some(19), "after {ms} ms");
    }
    // Halfway from 19 back to 93, after 200 ms.
    ace.run(52);
    assert_eq!(ace.throttle_force(), Some(56));
    ace.run(48);
    assert!(ace.throttle_force().is_some());
    ace.run(4);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn it_fades_in_over_30_ms() {
    let mut ace = on_throttle();
    run_below(&mut ace, 0, 4);
    assert_eq!(ace.frame, FULL);
    // 12 and then 24 of the 30 ms, from 93 towards 199.
    for expected in [136, 178] {
        ace.run(12);
        assert_eq!(ace.throttle_force(), Some(expected));
    }
}

#[test]
fn between_cuts_it_grows_from_180_rpm_below_the_redline_to_35() {
    for (below, expected) in [(35, Some(19)), (71, Some(37)), (107, Some(56)), (180, None)] {
        let mut ace = cutting();
        run_below(&mut ace, below, 120);
        assert_eq!(ace.throttle_force(), expected, "{below} below");
    }
}

#[test]
fn it_keeps_time_when_steps_are_late() {
    // The 150 ms and the fade out both end within a late step.
    for (late_ms, felt) in [(140, true), (200, true), (260, false)] {
        let mut on_time = cutting();
        let mut late = cutting();
        for ace in [&mut on_time, &mut late] {
            run_below(ace, 35, 4);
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
    for (gas, expected) in [(0.02, false), (0.021, true)] {
        let mut ace = on_throttle();
        ace.set_throttle(gas, false);
        assert_eq!(felt(ace), expected, "at {gas}");
    }
}

#[test]
fn after_lifting_off_it_only_lets_go_as_it_fades_out() {
    // The rpm stays past the redline.
    let mut ace = cutting();
    ace.set_throttle(0.0, false);
    for ms in (4..=100).step_by(4) {
        ace.run(4);
        let force = ace.throttle_force().unwrap();
        assert!(force <= 93, "{force} after {ms} ms");
    }
    ace.run(4);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn an_over_rev_off_the_throttle_does_not_start_it_when_the_throttle_returns() {
    let mut ace = on_throttle();
    ace.set_throttle(0.0, false);
    ace.set_rpm(12_000);
    ace.run(400);
    ace.set_throttle(1.0, false);
    for _ in 0..100 {
        run_below(&mut ace, 35, 4);
        assert_eq!(ace.frame, FULL);
    }
    assert!(felt(ace));
}

#[test]
fn over_revving_counts_as_a_cut_only_on_the_throttle() {
    for (gas, expected) in [(0.0, false), (1.0, true)] {
        let mut ace = on_throttle();
        ace.set_throttle(gas, false);
        ace.set_rpm(12_000);
        ace.run(400);
        assert_eq!(ace.throttle_force().is_some(), expected, "at {gas}");
    }
}

#[test]
fn electric_cars_have_no_limiter() {
    for (engine_type, expected) in [(0, true), (1, false), (6, true), (7, true)] {
        let mut ace = on_throttle();
        ace.set_graphics(2416, engine_type);
        assert_eq!(felt(ace), expected, "engine type {engine_type}");
    }
}

#[test]
fn a_redline_of_0_or_less_never_counts_as_a_cut() {
    for redline in [0, -1, i32::MIN] {
        for rpm in [0, 5000] {
            let mut ace = on_throttle();
            ace.set_physics(588, redline);
            ace.set_rpm(rpm);
            ace.run(400);
            assert_eq!(ace.frame, FULL, "{rpm} rpm with a redline of {redline}");
        }
    }
}

#[test]
fn aces_own_limiter_flag_does_nothing() {
    let mut ace = on_throttle();
    ace.set_graphics(42, 0x0101_u16);
    run_below(&mut ace, 300, 400);
    assert_eq!(ace.frame, FULL);
    ace.set_graphics(42, 0_u16);
    assert!(felt(ace));
}

#[test]
fn it_ends_as_usual_while_resuming() {
    let mut ace = cutting();
    assert_eq!(ace.stall(104), [Driving, Resuming]);
    assert!(ace.throttle_force().is_some());
    ace.stall(100);
    assert_eq!(ace.frame, FULL);
}
