//! Preset files in, settings for the core out.

use std::time::Duration;

use ace_dualsense_feedback::presets::{self, BuiltIn};
use feedback_core::{AidStyle, LimiterStyle, Preset, Pulse, Resistance, SlipStyle};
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
fn balanced_is_the_same_as_the_cores_defaults() {
    assert_eq!(BuiltIn::default(), BuiltIn::Balanced);
    assert_eq!(BuiltIn::Balanced.preset(), Preset::default());
}

/// Otherwise, a name with a mistake in it would go unnoticed, because its value would come from the
/// core's defaults.
#[test]
fn every_value_in_a_built_in_file_is_used() {
    for preset in BuiltIn::ALL {
        let file = file(preset);
        let places = places(&file);
        assert_eq!(places.len(), 62, "{preset:?}");
        for place in places {
            let mut changed = file.clone();
            let value = changed.pointer_mut(&place).unwrap();
            *value = match value.as_i64() {
                Some(number) => json!(number - 1),
                None => json!("burst"),
            };
            assert_ne!(read(changed), preset.preset(), "{preset:?}: {place}");
        }
    }
}

#[test]
fn light_has_the_specs_values() {
    let light = BuiltIn::Light.preset();
    let resistance = |initial, at_wall, end, wall| Resistance {
        initial,
        at_wall,
        end,
        wall,
    };
    assert_eq!(light.brake_resistance, resistance(20, 45, 65, 85));
    assert_eq!(light.throttle_resistance, resistance(10, 30, 40, 90));
    for (pulse, force, depth) in [
        (light.abs.steady.pulse, 55, 60),
        (light.wheel_lock.steady.pulse, 60, 70),
        (light.tc.steady.pulse, 40, 45),
        (light.wheelspin.steady.pulse, 45, 55),
        (light.limiter.pulse, 55, 60),
    ] {
        assert_eq!(pulse, Pulse { force, depth });
    }
}

#[test]
fn missing_values_come_from_balanced() {
    assert_eq!(read(json!({})), Preset::default());
    let preset = read(json!({ "abs": { "pulse": { "force": 50 } } }));
    let mut expected = Preset::default();
    expected.abs.steady.pulse.force = 50;
    assert_eq!(preset, expected);
}

#[test]
fn unknown_settings_are_skipped() {
    let preset = read(json!({
        "fromTheFuture": { "style": "wobble" },
        "brakeResistance": { "initial": 40, "colour": "red" },
    }));
    let mut expected = Preset::default();
    expected.brake_resistance.initial = 40;
    assert_eq!(preset, expected);
}

#[test]
fn numbers_out_of_range_are_limited() {
    let with = |number: f64| {
        read(json!({
            "brakeResistance": { "initial": number, "atWall": number, "end": number, "wall": number },
            "abs": {
                "attackMs": number,
                "releaseMs": number,
                "frequencyHz": number,
                "dutyCycle": number,
                "burst": { "durationMs": number, "frequencyHz": number },
            },
            "wheelspin": { "resistanceDrop": { "depth": number } },
        }))
    };
    let check =
        |preset: Preset, percent, wall, frequency, duty_cycle, burst_frequency, ms: [u64; 3]| {
            let resistance = Resistance {
                initial: percent,
                at_wall: percent,
                end: percent,
                wall,
            };
            assert_eq!(preset.brake_resistance, resistance);
            assert_eq!(preset.wheelspin.drop_depth, percent);
            let abs = preset.abs.steady;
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
        "abs": { "style": "wobble", "pulse": { "force": "80", "depth": null } },
        "wheelLock": { "style": "resistanceDrop" },
        "limiter": { "style": "vibration", "pulse": { "force": 50 } },
        "tc": { "style": "vibration" },
    }));
    let mut expected = Preset::default();
    expected.wheel_lock.style = SlipStyle::ResistanceDrop;
    expected.limiter.pulse.force = 50;
    expected.tc.style = AidStyle::Vibration;
    assert_eq!(expected.limiter.style, LimiterStyle::Pulse);
    assert_eq!(preset, expected);
}

#[test]
fn a_file_that_is_not_a_preset_at_all_is_refused() {
    for json in ["", "{\"abs\": ", "[1, 2]", "\"Balanced\""] {
        assert!(presets::read(json.as_bytes()).is_err(), "{json:?}");
    }
}
