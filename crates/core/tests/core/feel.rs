//! What changes with the values in use, also mid-drive, from made-up pages.

use std::collections::BTreeSet;
use std::time::Duration;

use feedback_core::{AidStyle, Feel, LimiterStyle, Resistance, SlipStyle};

use crate::ace::{Ace, FULL, REDLINE, settled_forces};

/// Driving with the brake trigger 60% pressed.
fn driving() -> Ace {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace
}

/// Whether ABS is pushing back, whatever its forces are.
fn pushing_back(ace: &Ace) -> bool {
    let resistance = f32::from(ace.settings.feel.brake_resistance.at_wall) / 100.0;
    ace.frame.brake_trigger.force_at(0.6) > resistance * 0.6
}

/// Less resistance, with an ABS that's weaker in every way.
fn weaker() -> Feel {
    let mut abs = Feel::default().abs;
    (abs.steady.pulse.force, abs.steady.pulse.depth) = (55, 60);
    Feel {
        brake_resistance: Resistance {
            initial: 20,
            at_wall: 45,
            end: 65,
            wall: 85,
        },
        abs,
        ..Feel::default()
    }
}

#[test]
fn a_change_does_not_make_the_beat_jump() {
    let mut changed = driving();
    let mut same = driving();
    for ace in [&mut changed, &mut same] {
        ace.set_braking(1.0, true);
        // Between two pushes, so that only how far it lets go tells them apart.
        ace.run(230);
    }
    changed.settings.feel = weaker();
    changed.run(4);
    same.run(4);
    assert_ne!(changed.frame, same.frame, "it waited");
    for _ in 0..100 {
        changed.run(4);
        same.run(4);
        assert_eq!(pushing_back(&changed), pushing_back(&same));
    }
}

/// Presets can have different frequencies, so a beat carries on from as far through as it was.
#[test]
fn a_beat_does_not_start_again_when_its_frequency_changes() {
    for beats in 1..6 {
        let mut ace = driving();
        ace.set_braking(1.0, true);
        ace.run(4);
        for _ in 0..beats {
            while pushing_back(&ace) || ace.now < Duration::from_millis(440) {
                ace.run(4);
            }
            while !pushing_back(&ace) {
                ace.run(4);
            }
        }
        // 58% of the way through 62.5 ms leaves 42% of 125.
        ace.run(36);
        ace.settings.feel.abs.steady.frequency = 8;
        let mut left = 0;
        while !pushing_back(&ace) {
            ace.run(4);
            left += 4;
        }
        assert!((48..=60).contains(&left), "{left} ms after {beats} beats");
    }
}

/// The resistance is 161 and 255 out of 255, and the pulse force is 204.
#[test]
fn a_softer_push_lets_go_just_as_far() {
    for (position, push, letting_go, pushing_back) in [
        (0.6, 100, 32, 204),
        (0.6, 50, 32, 183),
        (0.6, 25, 32, 172),
        (0.6, 0, 32, 161),
        (1.0, 25, 20, 255),
    ] {
        let mut ace = driving();
        ace.positions.brake = position;
        ace.settings.feel.abs.steady.pulse.push = push;
        ace.set_braking(1.0, true);
        let forces = settled_forces(&mut ace, Ace::brake_force);
        let expected = BTreeSet::from([Some(letting_go), Some(pushing_back)]);
        assert_eq!(forces, expected, "{push}% of the push at {position}");
    }
}

#[test]
fn an_effect_that_is_off_is_never_felt_in_any_style() {
    for (aid, slip, limiter) in [
        (AidStyle::Pulse, SlipStyle::Pulse, LimiterStyle::Pulse),
        (AidStyle::Burst, SlipStyle::Burst, LimiterStyle::Burst),
        (
            AidStyle::Vibration,
            SlipStyle::Vibration,
            LimiterStyle::Burst,
        ),
        (
            AidStyle::Pulse,
            SlipStyle::ResistanceDrop,
            LimiterStyle::Pulse,
        ),
    ] {
        for force_mode in [true, false] {
            let mut ace = driving();
            ace.settings.force_mode = force_mode;
            let feel = &mut ace.settings.feel;
            (feel.abs.on, feel.abs.style) = (false, aid);
            (feel.wheel_lock.on, feel.wheel_lock.style) = (false, slip);
            (feel.tc.on, feel.tc.style) = (false, aid);
            (feel.wheelspin.on, feel.wheelspin.style) = (false, slip);
            (feel.limiter.on, feel.limiter.style) = (false, limiter);
            ace.set_braking(1.0, true);
            ace.set_throttle(1.0, true);
            ace.set_slips([-1.0, 1.0, 0.0, 0.0]);
            ace.set_rpm(REDLINE);
            for _ in 0..100 {
                ace.run(4);
                assert_eq!(ace.frame, FULL, "{aid:?}, {slip:?}, {force_mode}");
            }
        }
    }
}

#[test]
fn another_event_can_use_the_trigger_of_an_effect_that_is_off() {
    let mut ace = driving();
    ace.settings.feel.wheel_lock.on = false;
    // The wheel lock is as strong as ABS, so it would have the trigger.
    ace.set_braking(1.0, true);
    ace.set_slips([-1.0, 0.0, 0.0, 0.0]);
    let forces = settled_forces(&mut ace, Ace::brake_force);
    assert_eq!(forces, BTreeSet::from([Some(32), Some(204)]));
}
