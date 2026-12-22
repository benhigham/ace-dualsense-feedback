//! A locked wheel pulsing the brake trigger, from made-up pages.

use std::collections::BTreeSet;

use crate::ace::{Ace, FULL};

/// Braking with the brake trigger 60% pressed, where its resistance is 161 out of 255.
fn braking(slip: f32) -> Ace {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace.set_braking(0.8, false);
    ace.set_slips([-0.05, slip, 0.0, -0.1]);
    ace
}

/// Each force over a second of an event that has settled, or `None` for held resistance.
fn forces(ace: &mut Ace) -> BTreeSet<Option<u8>> {
    ace.run(200);
    (0..250)
        .map(|_| {
            ace.run(4);
            ace.brake_force()
        })
        .collect()
}

#[test]
fn it_grows_from_30_percent_slip_to_80() {
    for (slip, expected) in [
        (-0.29, BTreeSet::from([None])),
        // Half of the way from 161 to 204, and half of 85% less.
        (-0.55, BTreeSet::from([Some(93), Some(183)])),
        (-0.8, BTreeSet::from([Some(24), Some(204)])),
        (-1.0, BTreeSet::from([Some(24), Some(204)])),
    ] {
        assert_eq!(forces(&mut braking(slip)), expected, "at {slip}");
    }
}

#[test]
fn any_wheel_counts() {
    for wheel in 0..4 {
        let mut ace = braking(0.0);
        let mut slips = [0.0; 4];
        slips[wheel] = -1.0;
        ace.set_slips(slips);
        ace.run(8);
        assert!(ace.brake_force().is_some(), "wheel {wheel}");
    }
}

#[test]
fn it_beats_8_times_a_second_and_pushes_back_for_40_percent_of_each() {
    let mut ace = braking(-1.0);
    ace.run(200);
    let pushing_back: Vec<_> = (0..2500)
        .map(|_| {
            ace.run(4);
            ace.brake_force() == Some(204)
        })
        .collect();
    let beats = pushing_back.windows(2).filter(|pair| !pair[0] && pair[1]);
    assert_eq!(beats.count(), 80);
    let share = pushing_back.iter().filter(|&&pushing| pushing).count();
    assert!((980..=1020).contains(&share), "{share} of 2500");
}

#[test]
fn it_fades_in_over_50_ms_and_out_over_135() {
    let mut ace = braking(-1.0);
    ace.run(4);
    // Each beat starts by pushing back for 50 ms: 40% and then 80% of the way from 161 to 204.
    for expected in [178, 195] {
        ace.run(20);
        assert_eq!(ace.brake_force(), Some(expected));
    }
    ace.run(200);
    ace.set_slips([0.0; 4]);
    ace.run(136);
    assert!(ace.brake_force().is_some());
    ace.run(8);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn it_eases_down_when_the_slip_does() {
    let mut ace = braking(-1.0);
    ace.run(200);
    ace.set_slips([-0.55; 4]);
    let mut last = 24;
    for _ in 0..500 {
        ace.run(4);
        let force = ace.brake_force().unwrap();
        if force < 161 {
            assert!((last..=93).contains(&force), "{last} to {force}");
            last = force;
        }
    }
    assert_eq!(last, 93);
}

#[test]
fn it_fades_out_between_20_and_10_kmh() {
    for (kmh, letting_go) in [(21.0, 24), (20.0, 24), (15.0, 93)] {
        let mut ace = braking(-1.0);
        ace.set_speed_kmh(kmh);
        let forces = forces(&mut ace);
        assert_eq!(forces.first(), Some(&Some(letting_go)), "at {kmh} km/h");
    }
    for kmh in [10.0, 5.0, 0.0] {
        let mut ace = braking(-1.0);
        ace.set_speed_kmh(kmh);
        assert_eq!(forces(&mut ace), BTreeSet::from([None]), "at {kmh} km/h");
    }
}

#[test]
fn it_needs_the_brake_past_2_percent() {
    for (brake, felt) in [(0.02, false), (0.021, true)] {
        let mut ace = braking(-1.0);
        ace.set_braking(brake, false);
        ace.run(8);
        assert_eq!(ace.brake_force().is_some(), felt, "at {brake}");
    }
}

#[test]
fn a_wheel_locks_the_other_way_in_reverse() {
    for (slip, felt) in [(1.0, true), (-1.0, false)] {
        let mut ace = braking(slip);
        ace.set_physics(16, 0);
        ace.run(8);
        assert_eq!(ace.brake_force().is_some(), felt, "at {slip}");
    }
}
