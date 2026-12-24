//! Changing the preset mid-drive, from made-up pages.

use std::time::Duration;

use feedback_core::{Preset, Resistance};

use crate::ace::Ace;

/// Driving with the brake trigger 60% pressed.
fn driving() -> Ace {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace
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
fn changing_the_preset_does_not_make_the_beat_jump() {
    let mut changed = driving();
    let mut same = driving();
    for ace in [&mut changed, &mut same] {
        ace.set_braking(1.0, true);
        // Between two pushes, where Light lets go less far.
        ace.run(230);
    }
    changed.settings.preset = light();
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
        ace.settings.preset.abs.steady.frequency = 8;
        let mut left = 0;
        while !pushing_back(&ace) {
            ace.run(4);
            left += 4;
        }
        assert!((48..=60).contains(&left), "{left} ms after {beats} beats");
    }
}
