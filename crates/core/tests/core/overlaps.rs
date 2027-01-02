//! Two events at once, from made-up pages.
//!
//! How far a trigger lets go says which event has it. ABS and wheel lock let go equally far at full
//! press, so the brake is only pressed to the wall.

use feedback_core::{Trigger, TriggerPositions};

use crate::ace::{Ace, FULL, REDLINE};

fn pressed() -> Ace {
    let mut ace = Ace::driving();
    ace.positions = TriggerPositions {
        brake: 0.85,
        throttle: 1.0,
    };
    ace
}

/// The lowest force of each trigger over the next 0.2 s, which is at least one beat of any event.
fn letting_go(ace: &mut Ace) -> [Option<u8>; 2] {
    ace.run(200);
    let forces: Vec<_> = (0..50)
        .map(|_| {
            ace.run(4);
            [ace.brake_force(), ace.throttle_force()]
        })
        .collect();
    [0, 1].map(|trigger| forces.iter().map(|forces| forces[trigger]).min().unwrap())
}

#[test]
fn the_stronger_of_abs_and_wheel_lock_has_the_brake_trigger() {
    const ABS: u8 = 38;
    const WHEEL_LOCK: u8 = 29;
    for (abs, slip, expected) in [
        (true, 0.0, ABS),
        (false, -0.8, WHEEL_LOCK),
        (true, -0.7, ABS),
        // A tie.
        (true, -0.8, WHEEL_LOCK),
    ] {
        let mut ace = pressed();
        ace.set_braking(1.0, abs);
        ace.set_slips([slip, 0.0, 0.0, 0.0]);
        let expected = [Some(expected), None];
        assert_eq!(letting_go(&mut ace), expected, "ABS {abs}, slip {slip}");
    }
}

#[test]
fn the_stronger_of_tc_and_wheelspin_has_the_throttle_trigger() {
    const TC: u8 = 61;
    const WHEELSPIN: u8 = 46;
    for (tc, slip, expected) in [
        (true, 0.0, TC),
        (false, 0.6, WHEELSPIN),
        (true, 0.5, TC),
        // A tie.
        (true, 0.6, WHEELSPIN),
    ] {
        let mut ace = pressed();
        ace.set_throttle(1.0, tc);
        ace.set_slips([0.0, 0.0, slip, 0.0]);
        let expected = [None, Some(expected)];
        assert_eq!(letting_go(&mut ace), expected, "TC {tc}, slip {slip}");
    }
}

#[test]
fn the_stronger_of_the_limiter_and_the_others_has_the_throttle_trigger() {
    const TC: u8 = 61;
    const WHEELSPIN: u8 = 46;
    const LIMITER: u8 = 31;
    // The engine cuts for 8 ms in every 40, and is this far below the redline in between.
    for (between, tc, slip, expected) in [
        (35, false, 0.0, LIMITER),
        (35, false, 0.5, LIMITER),
        // Ties.
        (35, true, 0.0, LIMITER),
        (35, false, 0.6, LIMITER),
        // This far below, the limiter fades between cuts and never gets to full strength.
        (175, true, 0.0, TC),
        (175, false, 0.6, WHEELSPIN),
    ] {
        let mut ace = pressed();
        ace.set_throttle(1.0, tc);
        ace.set_slips([0.0, 0.0, slip, 0.0]);
        let lowest = (0..100)
            .filter_map(|step| {
                let below = if step % 10 < 2 { 0 } else { between };
                ace.set_rpm(REDLINE - below);
                ace.run(4);
                // By then, every event has faded in.
                (step >= 50).then(|| ace.throttle_force().unwrap())
            })
            .min();
        assert_eq!(
            lowest,
            Some(expected),
            "{between} below between cuts, TC {tc}, slip {slip}"
        );
    }
}

#[test]
fn the_weaker_event_takes_over_as_the_stronger_one_fades() {
    let mut ace = pressed();
    ace.set_braking(1.0, true);
    // Half of wheel lock, so it lets go by half of 85%.
    ace.set_slips([-0.55, 0.0, 0.0, 0.0]);
    assert_eq!(letting_go(&mut ace)[0], Some(38));
    ace.set_braking(1.0, false);
    assert_eq!(letting_go(&mut ace)[0], Some(110));
}

/// The frames of 2 s with an event on each trigger or on just one.
fn triggers(brake: bool, throttle: bool) -> Vec<[Trigger; 2]> {
    let mut ace = pressed();
    (0..500)
        .map(|step| {
            // Each of them comes and goes in its own time.
            let braking = brake && step % 150 < 70;
            let on_throttle = throttle && step % 110 < 50;
            ace.set_braking(if brake { 1.0 } else { 0.0 }, braking && step % 4 == 0);
            ace.set_throttle(
                if throttle { 1.0 } else { 0.0 },
                on_throttle && step % 4 == 0,
            );
            let mut slips = [0.0; 4];
            slips[0] = if braking { -0.7 } else { 0.0 };
            slips[2] = if on_throttle { 0.5 } else { 0.0 };
            ace.set_slips(slips);
            ace.run(4);
            [ace.frame.brake_trigger, ace.frame.throttle_trigger]
        })
        .collect()
}

#[test]
fn the_two_triggers_never_affect_each_other() {
    let (both, brake, throttle) = (
        triggers(true, true),
        triggers(true, false),
        triggers(false, true),
    );
    for (step, both) in both.iter().enumerate() {
        assert_eq!(both[0], brake[step][0], "brake at step {step}");
        assert_eq!(both[1], throttle[step][1], "throttle at step {step}");
        assert_eq!(brake[step][1], FULL.throttle_trigger, "step {step}");
        assert_eq!(throttle[step][0], FULL.brake_trigger, "step {step}");
    }
}

#[test]
fn a_wheel_whose_slip_is_not_a_number_is_ignored() {
    for (bad, real, gear) in [
        (f32::INFINITY, 0.6, 5),
        (f32::NEG_INFINITY, -0.8, 5),
        (f32::NAN, 0.6, 5),
        (f32::NAN, -0.8, 5),
        (f32::INFINITY, 0.8, 0),
        (f32::NEG_INFINITY, -0.6, 0),
    ] {
        // Pressing both pedals lets either event play.
        let mut ace = pressed();
        ace.set_physics(16, gear);
        ace.set_braking(1.0, false);
        ace.set_throttle(1.0, false);
        ace.set_slips([bad, 0.0, 0.0, 0.0]);
        assert_eq!(letting_go(&mut ace), [None, None], "only {bad}");
        // Another wheel's slip still counts.
        ace.set_slips([bad, 0.0, real, 0.0]);
        let felt = letting_go(&mut ace).map(|force| force.is_some());
        let locked = (real < 0.0) == (gear != 0);
        assert_eq!(felt, [locked, !locked], "{bad} and {real} in gear {gear}");
    }
}
