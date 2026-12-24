//! The player's gains, and changing them or the preset mid-drive, from made-up pages.

use std::collections::BTreeSet;
use std::time::Duration;

use feedback_core::{
    AidStyle, Gains, LimiterStyle, Preset, Resistance, Settings, SlipStyle, Trigger,
};

use crate::ace::{Ace, FULL, PAUSED, REDLINE, settled_forces};

/// Driving with both triggers 60% pressed, where Balanced's resistance is 161 and 93 out of 255.
fn driving(change: impl FnOnce(&mut Settings)) -> Ace {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace.positions.throttle = 0.6;
    change(&mut ace.settings);
    ace
}

/// The brake trigger's forces while ABS works, with these gains.
fn abs_forces(gains: Gains) -> BTreeSet<Option<u8>> {
    let mut ace = driving(|settings| settings.gains = gains);
    ace.set_braking(0.4, true);
    settled_forces(&mut ace, Ace::brake_force)
}

#[test]
fn a_resistance_gain_scales_its_own_curve_at_the_next_step() {
    let mut ace = driving(|settings| settings.gains.brake_resistance = 50);
    ace.run(4);
    let half = Resistance {
        initial: 18,
        at_wall: 38,
        end: 50,
        wall: 85,
    };
    assert_eq!(ace.frame.brake_trigger, Trigger::Resistance(half));
    assert_eq!(ace.frame.throttle_trigger, FULL.throttle_trigger);

    ace.settings.gains = Gains {
        throttle_resistance: 50,
        ..Gains::default()
    };
    ace.run(4);
    let half = Resistance {
        initial: 10,
        at_wall: 23,
        end: 30,
        wall: 90,
    };
    assert_eq!(ace.frame.brake_trigger, FULL.brake_trigger);
    assert_eq!(ace.frame.throttle_trigger, Trigger::Resistance(half));
}

/// Balanced's brake curve goes from 35% to 75% at the wall, and then to 100%.
#[test]
fn a_gain_above_100_reaches_full_force_sooner_and_never_more() {
    let mut ace = driving(|settings| settings.gains.brake_resistance = 150);
    ace.run(4);
    for (travel, expected) in [
        (0.0, 0.525),
        (0.425, 0.825),
        (0.7, 1.0),
        (0.85, 1.0),
        (1.0, 1.0),
    ] {
        let force = ace.frame.brake_trigger.force_at(travel);
        assert!((force - expected).abs() < 0.01, "{force} at {travel}");
    }
}

#[test]
fn a_resistance_gain_leaves_the_force_of_a_pulse_alone() {
    // Letting go leaves a fifth of the resistance, which is 161 without a gain.
    for (gain, letting_go) in [(100, 32), (50, 16), (0, 0)] {
        let forces = abs_forces(Gains {
            brake_resistance: gain,
            ..Gains::default()
        });
        let expected = BTreeSet::from([Some(letting_go), Some(204)]);
        assert_eq!(forces, expected, "at {gain}%");
    }
    // The same goes for one that has been made stronger.
    for gain in [100, 50, 0] {
        let forces = abs_forces(Gains {
            brake_resistance: gain,
            trigger_effects: 150,
            ..Gains::default()
        });
        assert_eq!(forces.last(), Some(&Some(255)), "at {gain}%");
    }
}

/// Otherwise, the trigger would only let go, which feels wrong. Checked on the real controller.
#[test]
fn a_weaker_pulse_still_pushes_back_as_well_as_letting_go() {
    for preset in [Preset::default(), light()] {
        for brake_resistance in [50, 100] {
            for trigger_effects in [25, 50, 75] {
                let mut ace = driving(|settings| {
                    settings.preset = preset;
                    settings.gains.brake_resistance = brake_resistance;
                });
                ace.run(4);
                let held = (ace.frame.brake_trigger.force_at(0.6) * 255.0).round() as u8;
                ace.settings.gains.trigger_effects = trigger_effects;
                ace.set_braking(0.4, true);
                let forces = settled_forces(&mut ace, Ace::brake_force);
                let [Some(letting_go), Some(pushing_back)] = forces.iter().collect::<Vec<_>>()[..]
                else {
                    panic!("{forces:?}");
                };
                assert!(
                    *letting_go < held && *pushing_back > held,
                    "{forces:?} around {held} at {trigger_effects}%"
                );
            }
        }
    }
}

#[test]
fn the_trigger_is_loose_with_a_resistance_gain_of_0() {
    let mut ace = driving(|settings| {
        settings.gains.brake_resistance = 0;
        settings.gains.throttle_resistance = 0;
    });
    ace.run(4);
    for trigger in [ace.frame.brake_trigger, ace.frame.throttle_trigger] {
        assert_eq!(trigger, Trigger::Off);
    }
}

#[test]
fn the_trigger_effects_gain_scales_the_force_and_depth_of_a_pulse() {
    // Both are 80% without a gain, and the resistance is 161. A weaker push goes less far above it.
    for (gain, letting_go, pushing_back) in
        [(50, 97, 183), (90, 45, 200), (100, 32, 204), (150, 0, 255)]
    {
        let forces = abs_forces(Gains {
            trigger_effects: gain,
            ..Gains::default()
        });
        let expected = BTreeSet::from([Some(letting_go), Some(pushing_back)]);
        assert_eq!(forces, expected, "at {gain}%");
    }
}

/// Makes every event happen in full.
fn start_every_event(ace: &mut Ace) {
    ace.set_braking(1.0, true);
    ace.set_throttle(1.0, true);
    ace.set_slips([-1.0, 1.0, 0.0, 0.0]);
    ace.set_rpm(REDLINE);
}

/// Every style that the effects offer.
const STYLES: [(AidStyle, SlipStyle, LimiterStyle); 4] = [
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
];

fn set_styles(settings: &mut Settings, (aid, slip, limiter): (AidStyle, SlipStyle, LimiterStyle)) {
    let preset = &mut settings.preset;
    (preset.abs.style, preset.tc.style) = (aid, aid);
    (preset.wheel_lock.style, preset.wheelspin.style) = (slip, slip);
    preset.limiter.style = limiter;
}

#[test]
fn no_event_is_felt_with_a_trigger_effects_gain_of_0() {
    for styles in STYLES {
        for force_mode in [true, false] {
            let mut ace = driving(|settings| {
                set_styles(settings, styles);
                settings.force_mode = force_mode;
                settings.gains.trigger_effects = 0;
            });
            start_every_event(&mut ace);
            for _ in 0..100 {
                ace.run(4);
                assert_eq!(ace.frame, FULL, "{styles:?}, force mode: {force_mode}");
            }
        }
    }
}

#[test]
fn the_trigger_effects_gain_scales_vibration_up_to_the_most_there_is() {
    // Balanced's is 90% of 8.
    for (gain, expected) in [(50, 4), (100, 7), (150, 8)] {
        let mut ace = driving(|settings| {
            set_styles(settings, STYLES[2]);
            settings.gains.trigger_effects = gain;
        });
        start_every_event(&mut ace);
        ace.set_rpm(5000);
        ace.run(200);
        for trigger in [ace.frame.brake_trigger, ace.frame.throttle_trigger] {
            let Trigger::Vibration { amplitude, .. } = trigger else {
                panic!("{trigger:?}");
            };
            assert_eq!(amplitude, expected, "at {gain}%");
        }
    }
}

#[test]
fn the_trigger_effects_gain_scales_a_resistance_drop() {
    for force_mode in [true, false] {
        for (gain, brake, throttle) in [(50, 81, 47), (100, 0, 0), (150, 0, 0)] {
            let mut ace = driving(|settings| {
                set_styles(settings, STYLES[3]);
                settings.force_mode = force_mode;
                settings.gains.trigger_effects = gain;
            });
            ace.set_braking(1.0, false);
            ace.set_throttle(1.0, false);
            ace.set_slips([-1.0, 1.0, 0.0, 0.0]);
            ace.run(200);
            for (trigger, expected) in [
                (ace.frame.brake_trigger, brake),
                (ace.frame.throttle_trigger, throttle),
            ] {
                let force = (trigger.force_at(0.6) * 255.0).round() as u8;
                assert!(force.abs_diff(expected) <= 1, "{force} at {gain}%");
            }
        }
    }
}

/// The trigger can't give more than all it has, so that's what a drop takes its share of.
#[test]
fn a_resistance_drop_is_the_same_with_and_without_the_force_mode_at_any_gain() {
    let [with, without] = [true, false].map(|force_mode| {
        let mut ace = driving(|settings| {
            set_styles(settings, STYLES[3]);
            settings.force_mode = force_mode;
            settings.gains.brake_resistance = 150;
        });
        ace.positions.brake = 1.0;
        ace.set_braking(1.0, false);
        ace.set_slips([-0.55, 0.0, 0.0, 0.0]);
        ace.run(200);
        ace.frame.brake_trigger.force_at(1.0)
    });
    // Halfway from where wheel lock starts to where it's full.
    assert!((with - 0.5).abs() < 0.01, "{with}");
    assert!((without - 0.5).abs() < 0.01, "{without}");
}

/// As without a gain, a burst counts from when it's strong enough for the lowest amplitude.
#[test]
fn a_weak_limiter_burst_still_lasts_at_least_15_ms() {
    let mut ace = driving(|settings| {
        set_styles(settings, STYLES[1]);
        settings.gains.trigger_effects = 30;
    });
    ace.set_throttle(1.0, false);
    let mut bursting = 0;
    for (below, ms) in [(0, 12), (35, 40)] {
        ace.set_rpm(REDLINE - below);
        for _ in 0..ms / 4 {
            ace.run(4);
            let trigger = ace.frame.throttle_trigger;
            bursting += u32::from(matches!(trigger, Trigger::Vibration { .. }));
        }
    }
    assert_eq!(bursting, 4);
}

/// Whether ABS is pushing back, whatever the preset's forces are.
fn pushing_back(ace: &Ace) -> bool {
    let resistance = f32::from(ace.settings.preset.brake_resistance.at_wall) / 100.0;
    ace.frame.brake_trigger.force_at(0.6) > resistance * 0.6
}

fn light() -> Preset {
    let mut abs = Preset::default().abs;
    (abs.steady.pulse.force, abs.steady.pulse.depth) = (55, 60);
    Preset {
        brake_resistance: Resistance {
            initial: 20,
            at_wall: 45,
            end: 65,
            wall: 85,
        },
        abs,
        ..Preset::default()
    }
}

#[test]
fn changing_the_preset_or_a_gain_does_not_make_the_beat_jump() {
    for change in [
        (|settings| settings.preset = light()) as fn(&mut Settings),
        |settings| settings.gains.brake_resistance = 70,
        |settings| settings.gains.trigger_effects = 130,
    ] {
        let mut changed = driving(|_| {});
        let mut same = driving(|_| {});
        for ace in [&mut changed, &mut same] {
            ace.set_braking(1.0, true);
            // Between two pushes, so that every one of these changes the force.
            ace.run(230);
        }
        change(&mut changed.settings);
        changed.run(4);
        same.run(4);
        assert_ne!(changed.frame, same.frame, "it waited");
        for _ in 0..100 {
            changed.run(4);
            same.run(4);
            assert_eq!(pushing_back(&changed), pushing_back(&same));
        }
    }
}

/// Presets can have different frequencies, so a beat carries on from as far through as it was.
#[test]
fn a_beat_does_not_start_again_when_its_frequency_changes() {
    for beats in 1..6 {
        let mut ace = driving(|_| {});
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
        ace.settings.preset.abs.steady.frequency = 8;
        let mut left = 0;
        while !pushing_back(&ace) {
            ace.run(4);
            left += 4;
        }
        assert!((48..=60).contains(&left), "{left} ms after {beats} beats");
    }
}

#[test]
fn a_gain_changes_nothing_while_the_triggers_are_off() {
    let mut ace = driving(|settings| settings.gains.brake_resistance = 150);
    ace.status = PAUSED;
    ace.run(400);
    assert_eq!(ace.frame.brake_trigger, Trigger::Off);
}
