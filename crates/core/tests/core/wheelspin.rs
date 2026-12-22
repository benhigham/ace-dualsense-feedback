//! Wheelspin pulsing the throttle trigger, from made-up pages.

use std::collections::BTreeSet;

use crate::ace::{Ace, FULL};

/// On the throttle with the throttle trigger 60% pressed, where its resistance is 93 out of 255.
fn on_throttle(slip: f32) -> Ace {
    let mut ace = Ace::driving();
    ace.positions.throttle = 0.6;
    ace.set_throttle(0.8, false);
    ace.set_slips([0.0, 0.05, slip, -0.01]);
    ace
}

/// Whether it's felt soon after the values are set.
fn felt(mut ace: Ace) -> bool {
    ace.run(8);
    ace.throttle_force().is_some()
}

/// Each force over a second once it has settled, or `None` for held resistance.
fn forces(ace: &mut Ace) -> BTreeSet<Option<u8>> {
    ace.run(200);
    (0..250)
        .map(|_| {
            ace.run(4);
            ace.throttle_force()
        })
        .collect()
}

#[test]
fn it_grows_from_20_percent_slip_to_60() {
    for (slip, expected) in [
        (0.19, BTreeSet::from([None])),
        // Half of the way from 93 to 153, and half of 70% less.
        (0.4, BTreeSet::from([Some(61), Some(123)])),
        (0.6, BTreeSet::from([Some(28), Some(153)])),
        (8.0, BTreeSet::from([Some(28), Some(153)])),
    ] {
        assert_eq!(forces(&mut on_throttle(slip)), expected, "at {slip}");
    }
}

#[test]
fn any_wheel_counts() {
    for wheel in 0..4 {
        let mut ace = on_throttle(0.0);
        let mut slips = [0.0; 4];
        slips[wheel] = 1.0;
        ace.set_slips(slips);
        assert!(felt(ace), "wheel {wheel}");
    }
}

#[test]
fn it_beats_20_times_a_second_and_pushes_back_for_40_percent_of_each() {
    let mut ace = on_throttle(1.0);
    ace.run(220);
    let pushing_back: Vec<_> = (0..2500)
        .map(|_| {
            ace.run(4);
            ace.throttle_force() == Some(153)
        })
        .collect();
    let beats = pushing_back.windows(2).filter(|pair| !pair[0] && pair[1]);
    assert_eq!(beats.count(), 200);
    let share = pushing_back.iter().filter(|&&pushing| pushing).count();
    assert!((980..=1020).contains(&share), "{share} of 2500");
}

#[test]
fn it_fades_in_over_18_ms_and_out_over_100() {
    let mut ace = on_throttle(1.0);
    ace.run(12);
    // 8 of the 18 ms, from 93 towards 153.
    assert_eq!(ace.throttle_force(), Some(120));
    ace.run(200);
    ace.set_slips([0.0; 4]);
    ace.run(100);
    assert!(ace.throttle_force().is_some());
    ace.run(12);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn the_wheel_has_to_turn_at_least_1_mps_faster_than_the_car() {
    // From a standstill, where slip is huge, to where 20% is enough.
    for (mps, slip, expected) in [
        (0.0, 24.0, false),
        (0.1, 9.9, false),
        (0.1, 10.1, true),
        (2.0, 0.49, false),
        (2.0, 0.51, true),
        (4.0, 0.24, false),
        (4.0, 0.26, true),
        (10.0, 0.21, true),
    ] {
        let mut ace = on_throttle(slip);
        ace.set_speeds(mps, mps, mps);
        assert_eq!(felt(ace), expected, "slip {slip} at {mps} m/s");
    }
}

#[test]
fn a_wheel_spins_the_other_way_in_reverse() {
    for (mps, slip, expected) in [
        (0.1, -115.0, true),
        (0.1, 115.0, false),
        (2.0, -0.49, false),
        (2.0, -0.51, true),
    ] {
        let mut ace = on_throttle(slip);
        ace.set_physics(16, 0);
        ace.set_speeds(mps, mps, mps);
        assert_eq!(felt(ace), expected, "slip {slip} at {mps} m/s");
    }
}

#[test]
fn it_needs_the_throttle_past_2_percent() {
    for (gas, expected) in [(0.02, false), (0.021, true)] {
        let mut ace = on_throttle(1.0);
        ace.set_throttle(gas, false);
        assert_eq!(felt(ace), expected, "at {gas}");
    }
}
