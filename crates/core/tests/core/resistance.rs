//! The resistance of both triggers, from made-up pages.

use std::time::Duration;

use feedback_core::State::{Driving, Idle, Resuming};
use feedback_core::{ControllerFrame, Resistance, Trigger};

use crate::ace::{Ace, FULL, LIVE, PAUSED};

/// The force of each trigger when it's fully pressed, brake then throttle, in percent.
fn full_press_forces(ace: &Ace) -> [u8; 2] {
    [ace.frame.brake_trigger, ace.frame.throttle_trigger].map(|trigger| match trigger {
        Trigger::Off => 0,
        Trigger::Resistance(resistance) => resistance.end,
        Trigger::Force(_) | Trigger::Vibration { .. } => panic!("an effect without an event"),
    })
}

/// Steps for `ms`, checking that neither trigger's force ever moves by more than 2% in a step.
/// Easing in or off over 0.3 s takes at least 1.3% a step for the brake.
fn run_smoothly(ace: &mut Ace, ms: u32) {
    for _ in 0..ms / 4 {
        let before = full_press_forces(ace);
        ace.run(4);
        let after = full_press_forces(ace);
        for (before, after) in before.into_iter().zip(after) {
            assert!(before.abs_diff(after) <= 2, "{before} to {after}");
        }
    }
}

#[test]
fn both_triggers_have_balanced_resistance_while_driving() {
    let ace = Ace::driving();
    assert_eq!(ace.frame, FULL);
}

#[test]
fn resistance_eases_in_over_300_ms() {
    let mut ace = Ace::found(LIVE);
    ace.step();
    assert_eq!(ace.frame, ControllerFrame::default());
    run_smoothly(&mut ace, 152);
    let [brake, throttle] = full_press_forces(&ace);
    assert!((48..=53).contains(&brake), "{brake}");
    assert!((28..=32).contains(&throttle), "{throttle}");
    run_smoothly(&mut ace, 152);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn only_the_forces_ease_and_the_wall_stays_where_it_is() {
    let mut ace = Ace::found(LIVE);
    ace.step();
    ace.run(60);
    let expected = Resistance {
        initial: 7,
        at_wall: 15,
        end: 20,
        wall: 85,
    };
    assert_eq!(ace.frame.brake_trigger, Trigger::Resistance(expected));
}

#[test]
fn resistance_eases_off_over_300_ms_in_a_pause() {
    let mut ace = Ace::driving();
    ace.status = PAUSED;
    run_smoothly(&mut ace, 152);
    let [brake, throttle] = full_press_forces(&ace);
    assert!((48..=53).contains(&brake), "{brake}");
    assert!((28..=32).contains(&throttle), "{throttle}");
    run_smoothly(&mut ace, 152);
    assert_eq!(ace.frame, ControllerFrame::default());
}

#[test]
fn easing_turns_round_from_wherever_it_has_got_to() {
    let mut ace = Ace::driving();
    ace.status = PAUSED;
    run_smoothly(&mut ace, 100);
    let eased_off = full_press_forces(&ace);
    ace.status = LIVE;
    run_smoothly(&mut ace, 40);
    assert!(full_press_forces(&ace)[0] > eased_off[0]);
    ace.status = PAUSED;
    run_smoothly(&mut ace, 400);
    assert_eq!(ace.frame, ControllerFrame::default());
}

#[test]
fn resistance_is_held_while_resuming_until_ace_counts_as_hung() {
    let mut ace = Ace::driving();
    for _ in 0..2996 / 4 {
        ace.stall(4);
        assert_eq!(ace.frame, FULL, "at {:?}", ace.now);
    }
    assert_eq!(ace.stall(400), [Idle]);
    assert_eq!(ace.frame, ControllerFrame::default());
}

#[test]
fn resistance_eases_in_again_for_a_controller_connected_mid_drive() {
    let mut ace = Ace::driving();
    ace.now += Duration::from_millis(200);
    ace.connect_controller();
    ace.step();
    assert_eq!(ace.frame, ControllerFrame::default());
    run_smoothly(&mut ace, 152);
    let [brake, _] = full_press_forces(&ace);
    assert!((48..=53).contains(&brake), "{brake}");
    run_smoothly(&mut ace, 152);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn resistance_does_not_snap_on_after_a_long_gap_between_steps() {
    let mut ace = Ace::found(PAUSED);
    ace.run(400);
    ace.now += Duration::from_secs(10);
    ace.status = LIVE;
    run_smoothly(&mut ace, 400);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn unrecognised_telemetry_eases_the_triggers_off_until_ace_restarts() {
    let mut ace = Ace::driving();
    ace.set_versions(b"2.0", b"0.10.1");
    run_smoothly(&mut ace, 400);
    assert_eq!(ace.frame, ControllerFrame::default());

    ace.set_versions(b"1.0", b"0.10.1");
    assert_eq!(ace.run(1000), [Idle]);
    assert_eq!(ace.frame, ControllerFrame::default());

    ace.running = false;
    ace.run(400);
    ace.running = true;
    assert_eq!(ace.run(400), [Resuming, Driving]);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn a_changed_curve_is_in_the_next_frame() {
    let mut ace = Ace::driving();
    let brake = Resistance {
        initial: 30,
        at_wall: 60,
        end: 80,
        wall: 70,
    };
    let throttle = Resistance {
        initial: 10,
        at_wall: 30,
        end: 40,
        wall: 80,
    };
    ace.settings.preset.brake_resistance = brake;
    ace.run(4);
    assert_eq!(ace.frame.brake_trigger, Trigger::Resistance(brake));
    assert_eq!(ace.frame.throttle_trigger, FULL.throttle_trigger);
    ace.settings.preset.throttle_resistance = throttle;
    ace.run(4);
    assert_eq!(ace.frame.throttle_trigger, Trigger::Resistance(throttle));
}
