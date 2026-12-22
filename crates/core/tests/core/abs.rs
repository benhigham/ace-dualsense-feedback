//! ABS pulsing the brake trigger, from made-up pages.

use std::collections::BTreeSet;
use std::time::Duration;

use feedback_core::State::{Driving, Idle, Resuming};
use feedback_core::{Trigger, TriggerPositions};

use crate::ace::{ABS_RELEASE, Ace, FULL, LIVE, PAUSED};

/// Balanced's forces with the brake trigger 60% pressed: letting go, then pushing back.
const AT_60: [u8; 2] = [32, 204];
/// Its resistance there without ABS.
const RESISTANCE_AT_60: u8 = 161;

/// The force the brake trigger is told to push back with, out of 255.
fn force(ace: &Ace) -> u8 {
    match ace.frame.brake_trigger {
        Trigger::Force(force) => force,
        other => panic!("{other:?} at {:?}", ace.now),
    }
}

/// ABS that has faded all the way in, with the brake trigger at a position.
fn full_abs(position: f32) -> Ace {
    let mut ace = Ace::driving();
    ace.positions = TriggerPositions {
        brake: position,
        throttle: 0.0,
    };
    // Not the trigger's position, because ACE applies a curve and a dead zone.
    ace.set_braking(0.4, true);
    ace.run(100);
    ace
}

#[test]
fn the_forces_match_the_prototypes_at_each_trigger_position() {
    for (position, letting_go, pushing_back) in [
        (0.0, 18, 204),
        (0.3, 25, 204),
        (0.6, 32, 204),
        (0.85, 38, 204),
        (0.95, 47, 234),
        (1.0, 51, 255),
    ] {
        let mut ace = full_abs(position);
        let forces: BTreeSet<_> = (0..250)
            .map(|_| {
                ace.run(4);
                force(&ace)
            })
            .collect();
        assert_eq!(
            forces,
            BTreeSet::from([letting_go, pushing_back]),
            "at {position}"
        );
    }
}

#[test]
fn it_beats_16_times_a_second_and_pushes_back_for_40_percent_of_each() {
    let mut ace = full_abs(0.6);
    let pushing_back: Vec<_> = (0..2500)
        .map(|_| {
            ace.run(4);
            force(&ace) == AT_60[1]
        })
        .collect();
    let beats = pushing_back.windows(2).filter(|pair| !pair[0] && pair[1]);
    assert_eq!(beats.count(), 160);
    let share = pushing_back.iter().filter(|&&pushing| pushing).count();
    assert!((980..=1020).contains(&share), "{share} of 2500");
}

#[test]
fn it_starts_by_pushing_back_and_fades_in_over_30_ms() {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace.set_braking(0.4, true);
    ace.run(4);
    let mut last = RESISTANCE_AT_60;
    for _ in 0..5 {
        ace.run(4);
        assert!((last + 1..AT_60[1]).contains(&force(&ace)), "after {last}");
        last = force(&ace);
    }
    // By the next beat it's all there.
    ace.run(48);
    assert_eq!(force(&ace), AT_60[1]);
}

#[test]
fn the_fade_in_follows_the_time_however_late_the_steps_are() {
    // From 161 without ABS towards 204, 40% and then 80% of the way through 30 ms.
    for (ms, expected) in [(12, 178), (24, 195)] {
        for late in [false, true] {
            let mut ace = Ace::driving();
            ace.positions.brake = 0.6;
            ace.set_braking(0.4, true);
            ace.run(4);
            if late {
                ace.now += Duration::from_millis(u64::from(ms) - 4);
                ace.run(4);
            } else {
                ace.run(ms);
            }
            assert_eq!(force(&ace), expected, "after {ms} ms, late: {late}");
        }
    }
}

#[test]
fn it_fades_out_over_100_ms_and_then_the_held_curve_is_back() {
    let mut ace = full_abs(0.6);
    ace.set_braking(0.4, false);
    let mut letting_go = Vec::new();
    for _ in 0..25 {
        ace.run(4);
        let force = force(&ace);
        if force < RESISTANCE_AT_60 {
            letting_go.push(force);
        }
    }
    assert!(letting_go.is_sorted(), "{letting_go:?}");
    assert!(*letting_go.last().unwrap() > 120, "{letting_go:?}");
    ace.run(8);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn a_flicker_does_not_restart_the_beat() {
    let mut steady = Ace::driving();
    let mut flickering = Ace::driving();
    for step in 0..500 {
        steady.set_braking(0.4, true);
        flickering.set_braking(0.4, step % 10 < 6);
        steady.run(4);
        flickering.run(4);
        if step > 0 {
            let pushing_back = [&steady, &flickering].map(|ace| force(ace) > 89);
            assert_eq!(pushing_back[0], pushing_back[1], "at {:?}", steady.now);
        }
    }
}

#[test]
fn beats_keep_time_when_steps_are_late() {
    let mut on_time = full_abs(0.6);
    let mut late = full_abs(0.6);
    for missed in [0, 1, 4, 0, 11, 2, 7, 24, 3].into_iter().cycle().take(500) {
        late.now += Duration::from_millis(4 * missed);
        on_time.run(4 * missed as u32);
        on_time.run(4);
        late.run(4);
        assert_eq!(on_time.now, late.now);
        assert_eq!(on_time.frame, late.frame, "at {:?}", late.now);
    }
}

#[test]
fn it_needs_the_brake_past_2_percent() {
    let mut ace = Ace::driving();
    ace.set_braking(0.02, true);
    for _ in 0..50 {
        ace.run(4);
        assert_eq!(ace.frame, FULL);
    }
    ace.set_braking(0.021, true);
    ace.run(8);
    force(&ace);
}

#[test]
fn it_only_changes_the_brake_trigger() {
    let mut ace = full_abs(0.6);
    ace.positions.throttle = 1.0;
    for _ in 0..50 {
        ace.run(4);
        assert_eq!(ace.frame.throttle_trigger, FULL.throttle_trigger);
    }
}

#[test]
fn a_pause_fades_it_out_while_the_resistance_eases_off() {
    let mut ace = full_abs(0.6);
    ace.status = PAUSED;
    assert_eq!(ace.run(100), [Idle]);
    force(&ace);
    ace.run(8);
    let Trigger::Resistance(resistance) = ace.frame.brake_trigger else {
        panic!("{:?}", ace.frame);
    };
    assert!((60..70).contains(&resistance.end), "{resistance:?}");

    ace.run(1000);
    ace.status = LIVE;
    assert_eq!(ace.stall(2000), [Resuming]);
    assert_eq!(ace.frame, FULL);
    assert_eq!(ace.run(8), [Driving]);
    force(&ace);
}

#[test]
fn it_fades_out_while_resuming() {
    let mut ace = full_abs(0.6);
    assert_eq!(ace.stall(104), [Driving, Resuming]);
    force(&ace);
    ace.stall(ABS_RELEASE.as_millis() as u32);
    assert_eq!(ace.frame, FULL);
}

#[test]
fn a_skipped_frame_neither_stops_nor_starts_it() {
    let mut ace = full_abs(0.6);
    ace.set_braking(0.4, false);
    ace.set_rpms(5000, 9000);
    for _ in 0..20 {
        ace.run(4);
        assert!(AT_60.contains(&force(&ace)), "{:?}", ace.frame);
    }

    let mut ace = Ace::driving();
    ace.set_braking(0.4, true);
    ace.set_rpms(5000, 9000);
    for _ in 0..20 {
        ace.run(4);
        assert_eq!(ace.frame, FULL);
    }
}
