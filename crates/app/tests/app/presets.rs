//! Preset files in, settings for the core out.

use std::time::Duration;

use ace_dualsense_feedback::levels::{EffectsStep, Levels, ResistanceStep};
use ace_dualsense_feedback::presets::{self, BuiltIn, Preset};
use feedback_core::{AidStyle, Feel, LimiterStyle, Pulse, Resistance, SlipStyle};
use serde_json::{Value, json};

fn read(json: Value) -> Preset {
    presets::read(json.to_string().as_bytes()).unwrap()
}

fn file(preset: BuiltIn) -> Value {
    serde_json::from_str(preset.json()).unwrap()
}

/// Where every value in a file is, in the form that `Value::pointer` takes.
fn places(json: &Value) -> Vec<String> {
    let Value::Object(fields) = json else {
        return vec![String::new()];
    };
    (fields.iter())
        .flat_map(|(name, value)| {
            let places = places(value).into_iter();
            places.map(move |place| format!("/{name}{place}"))
        })
        .collect()
}

#[test]
fn balanced_at_standard_is_the_same_as_the_cores_defaults() {
    assert_eq!(BuiltIn::default(), BuiltIn::Balanced);
    let feel = BuiltIn::Balanced.preset().at(Levels::default());
    assert_eq!(feel, Feel::default());
}

/// Otherwise, a name with a mistake in it, or a step without values, would go unnoticed, because
/// its value would come from somewhere else.
#[test]
fn every_value_in_a_built_in_file_is_used() {
    for preset in BuiltIn::ALL {
        let file = file(preset);
        let places = places(&file);
        assert_eq!(places.len(), 185, "{preset:?}");
        for place in places {
            let mut changed = file.clone();
            let value = changed.pointer_mut(&place).unwrap();
            *value = match value {
                Value::Number(number) => json!(number.as_i64().unwrap() - 1),
                Value::Bool(on) => json!(!*on),
                _ => json!("burst"),
            };
            assert_ne!(read(changed), preset.preset(), "{preset:?}: {place}");
        }
    }
}

/// Both triggers with each pair of steps.
fn every_combination() -> Vec<Levels> {
    let mut all = vec![];
    for (_, brake_resistance) in ResistanceStep::NAMED {
        for (_, throttle_resistance) in ResistanceStep::NAMED {
            for (_, trigger_effects) in EffectsStep::NAMED {
                all.push(Levels {
                    brake_resistance,
                    throttle_resistance,
                    trigger_effects,
                });
            }
        }
    }
    all
}

/// Balanced with both triggers' resistance at the same step.
fn balanced(resistance: ResistanceStep, trigger_effects: EffectsStep) -> Feel {
    BuiltIn::Balanced.preset().at(Levels {
        brake_resistance: resistance,
        throttle_resistance: resistance,
        trigger_effects,
    })
}

/// The pulses of ABS, wheel lock, TC, wheelspin and the limiter.
fn pulses(feel: &Feel) -> [Pulse; 5] {
    [
        feel.abs.steady.pulse,
        feel.wheel_lock.steady.pulse,
        feel.tc.steady.pulse,
        feel.wheelspin.steady.pulse,
        feel.limiter.pulse,
    ]
}

/// They were chosen in issue #101, from trials on the real controller. It says which ones weren't
/// felt there.
#[test]
fn balanced_has_the_chosen_values_at_every_step() {
    use EffectsStep::{Standard, Strong, Subtle};
    for (step, brake, throttle) in [
        (ResistanceStep::Light, [20, 45, 65, 85], [10, 30, 40, 90]),
        (
            ResistanceStep::Standard,
            [35, 75, 100, 85],
            [20, 45, 60, 90],
        ),
    ] {
        let feel = balanced(step, Standard);
        for (resistance, expected) in [
            (feel.brake_resistance, brake),
            (feel.throttle_resistance, throttle),
        ] {
            let [initial, at_wall, end, wall] = expected;
            let expected = Resistance {
                initial,
                at_wall,
                end,
                wall,
            };
            assert_eq!(resistance, expected, "{step:?}");
        }
    }
    // Force, push, depth, and depth at full press.
    for (resistance, effects, expected) in [
        (
            ResistanceStep::Light,
            Subtle,
            [
                [55, 60, 80, 80],
                [60, 50, 85, 85],
                [40, 50, 70, 70],
                [60, 25, 70, 70],
                [78, 25, 80, 80],
            ],
        ),
        (
            ResistanceStep::Light,
            Standard,
            [
                [55, 100, 80, 80],
                [60, 100, 85, 85],
                [40, 100, 70, 70],
                [45, 100, 70, 70],
                [55, 100, 80, 80],
            ],
        ),
        (
            ResistanceStep::Light,
            Strong,
            [
                [55, 100, 90, 90],
                [60, 100, 92, 92],
                [40, 100, 78, 78],
                [45, 100, 84, 84],
                [55, 100, 90, 90],
            ],
        ),
        (
            ResistanceStep::Standard,
            Subtle,
            [
                [80, 25, 80, 92],
                [80, 25, 85, 92],
                [55, 25, 60, 60],
                [60, 25, 70, 70],
                [78, 25, 80, 80],
            ],
        ),
        (
            ResistanceStep::Standard,
            Standard,
            [
                [80, 100, 80, 92],
                [80, 100, 85, 92],
                [55, 100, 60, 60],
                [60, 100, 70, 70],
                [78, 100, 80, 80],
            ],
        ),
        (
            ResistanceStep::Standard,
            Strong,
            [
                [80, 100, 90, 96],
                [80, 100, 92, 96],
                [55, 100, 78, 78],
                [60, 100, 84, 84],
                [78, 100, 90, 90],
            ],
        ),
    ] {
        let expected = expected.map(|[force, push, depth, depth_at_full_press]| Pulse {
            force,
            push,
            depth,
            depth_at_full_press,
        });
        let pulses = pulses(&balanced(resistance, effects));
        assert_eq!(pulses, expected, "{resistance:?}, {effects:?}");
    }
}

/// Every version that let go less felt strange or muddy.
#[test]
fn no_step_lets_go_less_than_standard() {
    for preset in BuiltIn::ALL {
        for levels in every_combination() {
            let at_standard = Levels {
                trigger_effects: EffectsStep::Standard,
                ..levels
            };
            let [pulses, standard] =
                [levels, at_standard].map(|levels| pulses(&preset.preset().at(levels)));
            for (pulse, standard) in pulses.into_iter().zip(standard) {
                let goes_as_far = pulse.depth >= standard.depth
                    && pulse.depth_at_full_press >= standard.depth_at_full_press;
                assert!(goes_as_far, "{preset:?}, {levels:?}: {pulse:?}");
            }
        }
    }
}

/// How hard a pulse pushes back at a point in the travel, out of 255. The core works it out in the
/// same way, once the effect has faded in.
fn pushes_back(pulse: Pulse, resistance: Resistance, travel: f32) -> u8 {
    let resistance = resistance.force_at(travel);
    let [force, push] = [pulse.force, pulse.push].map(|percent| f32::from(percent) / 100.0);
    ((resistance + (force - resistance).max(0.0) * push) * 255.0).round() as u8
}

/// Comparing the values isn't enough, because a higher force with less push can be softer or harder,
/// depending on the resistance.
#[test]
fn subtle_never_pushes_harder_than_standard() {
    for preset in BuiltIn::ALL {
        for levels in every_combination() {
            let [subtle, standard] =
                [EffectsStep::Subtle, EffectsStep::Standard].map(|trigger_effects| {
                    preset.preset().at(Levels {
                        trigger_effects,
                        ..levels
                    })
                });
            let (brake, throttle) = (standard.brake_resistance, standard.throttle_resistance);
            let effects = [
                ("ABS", brake),
                ("wheel lock", brake),
                ("TC", throttle),
                ("wheelspin", throttle),
                ("limiter", throttle),
            ];
            let pulses = pulses(&subtle).into_iter().zip(pulses(&standard));
            for ((effect, resistance), (subtle, standard)) in effects.into_iter().zip(pulses) {
                for percent in 0..=100_u8 {
                    let [subtle, standard] = [subtle, standard]
                        .map(|pulse| pushes_back(pulse, resistance, f32::from(percent) / 100.0));
                    assert!(
                        subtle <= standard,
                        "{preset:?}, {levels:?}: {effect} at {percent}%, {subtle} > {standard}"
                    );
                }
            }
        }
    }
}

#[test]
fn each_triggers_effects_are_matched_to_its_own_resistance() {
    use ResistanceStep::{Light, Standard};
    // The force at the end of the travel, and the pulse forces of ABS and TC.
    for (brake_resistance, throttle_resistance, brake, throttle) in [
        (Light, Standard, [65, 55], [60, 55]),
        (Standard, Light, [100, 80], [40, 40]),
    ] {
        let feel = BuiltIn::Balanced.preset().at(Levels {
            brake_resistance,
            throttle_resistance,
            trigger_effects: EffectsStep::Strong,
        });
        let forces = [feel.brake_resistance.end, feel.abs.steady.pulse.force];
        assert_eq!(forces, brake, "{brake_resistance:?} brake");
        let forces = [feel.throttle_resistance.end, feel.tc.steady.pulse.force];
        assert_eq!(forces, throttle, "{throttle_resistance:?} throttle");
    }
}

#[test]
fn an_effect_that_a_preset_leaves_out_stays_off_at_every_step() {
    let preset = read(json!({ "tc": { "on": false } }));
    for levels in every_combination() {
        let feel = preset.at(levels);
        assert!(!feel.tc.on, "{levels:?}");
        let on = levels.trigger_effects != EffectsStep::Off;
        assert_eq!(feel.wheelspin.on, on, "{levels:?}");
    }
}

/// The frequency is how players tell the effects apart.
#[test]
fn the_levels_only_change_resistances_pulses_and_whether_effects_are_on() {
    let preset = BuiltIn::Balanced.preset();
    for levels in every_combination() {
        let feel = preset.at(levels);
        let on = levels.trigger_effects != EffectsStep::Off;
        let mut same = feel;
        let standard = Feel::default();
        (same.brake_resistance, same.throttle_resistance) =
            (standard.brake_resistance, standard.throttle_resistance);
        for (effect, standard) in [(&mut same.abs, standard.abs), (&mut same.tc, standard.tc)] {
            assert_eq!(effect.on, on, "{levels:?}");
            (effect.on, effect.steady.pulse) = (true, standard.steady.pulse);
        }
        for (effect, standard) in [
            (&mut same.wheel_lock, standard.wheel_lock),
            (&mut same.wheelspin, standard.wheelspin),
        ] {
            assert_eq!(effect.on, on, "{levels:?}");
            (effect.on, effect.steady.pulse) = (true, standard.steady.pulse);
        }
        assert_eq!(same.limiter.on, on, "{levels:?}");
        (same.limiter.on, same.limiter.pulse) = (true, standard.limiter.pulse);
        assert_eq!(same, standard, "{levels:?} changed more than the pulses");
    }
}

#[test]
fn missing_values_come_from_balanced() {
    assert_eq!(read(json!({})), BuiltIn::Balanced.preset());
    let preset = read(json!({ "abs": { "pulse": { "light": { "strong": { "force": 50 } } } } }));
    for levels in every_combination() {
        let mut expected = BuiltIn::Balanced.preset().at(levels);
        let is_light = levels.brake_resistance == ResistanceStep::Light;
        if is_light && levels.trigger_effects == EffectsStep::Strong {
            expected.abs.steady.pulse.force = 50;
        }
        assert_eq!(preset.at(levels), expected, "{levels:?}");
    }
}

#[test]
fn unknown_settings_are_skipped() {
    let preset = read(json!({
        "fromTheFuture": { "style": "wobble" },
        "brakeResistance": { "standard": { "initial": 40, "colour": "red" }, "firm": {} },
    }));
    let mut expected = Feel::default();
    expected.brake_resistance.initial = 40;
    assert_eq!(preset.at(Levels::default()), expected);
}

#[test]
fn numbers_out_of_range_are_limited() {
    let with = |number: f64| {
        read(json!({
            "brakeResistance": {
                "standard": { "initial": number, "atWall": number, "end": number, "wall": number },
            },
            "abs": {
                "attackMs": number,
                "releaseMs": number,
                "frequencyHz": number,
                "dutyCycle": number,
                "burst": { "durationMs": number, "frequencyHz": number },
            },
            "wheelspin": { "resistanceDrop": { "depth": number } },
        }))
        .at(Levels::default())
    };
    let check =
        |feel: Feel, percent, wall, frequency, duty_cycle, burst_frequency, ms: [u64; 3]| {
            let resistance = Resistance {
                initial: percent,
                at_wall: percent,
                end: percent,
                wall,
            };
            assert_eq!(feel.brake_resistance, resistance);
            assert_eq!(feel.wheelspin.drop_depth, percent);
            let abs = feel.abs.steady;
            assert_eq!((abs.frequency, abs.duty_cycle), (frequency, duty_cycle));
            assert_eq!(abs.burst.frequency, burst_frequency);
            let times = [abs.fade.attack, abs.fade.release, abs.burst.duration];
            assert_eq!(times, ms.map(Duration::from_millis));
        };
    check(with(-5.0), 0, 10, 2, 10, 10, [1, 1, 5]);
    check(with(1e300), 100, 95, 40, 90, 200, [300, 500, 60]);
    assert_eq!(with(50.4).brake_resistance.initial, 50);
}

/// The rest of the file still counts.
#[test]
fn a_value_that_makes_no_sense_comes_from_balanced() {
    let preset = read(json!({
        "brakeResistance": "strong",
        "abs": {
            "style": "wobble",
            "pulse": { "standard": { "standard": { "force": "80", "depth": null } } },
        },
        "wheelLock": { "style": "resistanceDrop" },
        "limiter": {
            "style": "vibration",
            "pulse": { "standard": { "standard": { "force": 50 } } },
        },
        "tc": { "style": "vibration" },
    }));
    let mut expected = Feel::default();
    expected.wheel_lock.style = SlipStyle::ResistanceDrop;
    expected.limiter.pulse.force = 50;
    expected.tc.style = AidStyle::Vibration;
    assert_eq!(expected.limiter.style, LimiterStyle::Pulse);
    assert_eq!(preset.at(Levels::default()), expected);
}

#[test]
fn a_file_that_is_not_a_preset_at_all_is_refused() {
    for json in ["", "{\"abs\": ", "[1, 2]", "\"Balanced\""] {
        assert!(presets::read(json.as_bytes()).is_err(), "{json:?}");
    }
}
