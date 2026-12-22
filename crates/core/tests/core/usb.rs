//! Report bytes, against the trigger prototype's own and the USB research's test vectors.

use feedback_core::usb::{self, RELEASE, TriggerEffect};
use feedback_core::{Resistance, Trigger, TriggerPositions};

use crate::ace::FULL;

fn hex(bytes: &[u8]) -> String {
    let bytes: Vec<_> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    bytes.join(" ")
}

#[test]
fn zones_match_the_research_test_vectors() {
    for (zones, expected) in [
        ([5; 10], "21 FF 03 24 49 92 24 00 00 00 00"),
        (
            [0, 1, 2, 3, 4, 4, 5, 6, 7, 8],
            "21 FE 03 40 B4 B1 3E 00 00 00 00",
        ),
        (
            [3, 4, 4, 5, 6, 6, 7, 7, 8, 8],
            "21 FF 03 DA D8 DA 3F 00 00 00 00",
        ),
    ] {
        assert_eq!(hex(TriggerEffect::zones(zones).bytes()), expected);
    }
}

#[test]
fn vibration_matches_the_research_test_vector_with_its_frequency_in_byte_9() {
    let effect = TriggerEffect::vibration([0, 0, 4, 4, 4, 4, 4, 4, 4, 4], 15);
    assert_eq!(hex(effect.bytes()), "26 FC 03 C0 B6 6D 1B 00 00 0F 00");
    assert_eq!(effect.bytes()[9], 15);
}

#[test]
fn a_vibration_is_the_same_along_the_whole_travel() {
    for (amplitude, frequency, expected) in [
        (1, 8, "26 FF 03 00 00 00 00 00 00 08 00"),
        (8, 60, "26 FF 03 FF FF FF 3F 00 00 3C 00"),
        (0, 60, "05 00 00 00 00 00 00 00 00 00 00"),
    ] {
        let effect = TriggerEffect::from(Trigger::Vibration {
            amplitude,
            frequency,
        });
        assert_eq!(hex(effect.bytes()), expected);
    }
}

#[test]
fn balanced_brake_resistance_becomes_the_prototypes_zones() {
    let expected = TriggerEffect::zones([3, 3, 4, 4, 4, 5, 5, 6, 7, 8]);
    let effect = TriggerEffect::from(FULL.brake_trigger);
    assert_eq!(effect, expected);
    assert_eq!(hex(effect.bytes()), "21 FF 03 D2 36 B2 3E 00 00 00 00");
}

#[test]
fn balanced_throttle_resistance_becomes_the_prototypes_zones() {
    let expected = TriggerEffect::zones([2, 2, 2, 2, 3, 3, 3, 3, 4, 5]);
    let effect = TriggerEffect::from(FULL.throttle_trigger);
    assert_eq!(effect, expected);
    assert_eq!(hex(effect.bytes()), "21 FF 03 49 22 49 23 00 00 00 00");
}

#[test]
fn resistance_too_weak_for_any_zone_is_the_same_as_off() {
    let effect = TriggerEffect::from(Trigger::Resistance(Resistance {
        initial: 1,
        at_wall: 3,
        end: 6,
        wall: 85,
    }));
    assert_eq!(hex(effect.bytes()), "05 00 00 00 00 00 00 00 00 00 00");
}

#[test]
fn a_report_has_both_triggers_silent_rumble_and_the_apps_tag() {
    let report = usb::report(&FULL);
    assert_eq!(
        hex(&report),
        "02 0E 40 00 00 00 00 00 00 00 00 \
         21 FF 03 49 22 49 23 00 00 00 00 \
         21 FF 03 D2 36 B2 3E 00 00 00 00 \
         E5 D5 E0 AC 00 00 04 00 00 00 00 00 00 00 00"
    );
}

#[test]
fn the_release_report_only_turns_both_triggers_off() {
    let mut expected = [0; 48];
    expected[..2].copy_from_slice(&[0x02, 0x0C]);
    expected[11] = 0x05;
    expected[22] = 0x05;
    assert_eq!(RELEASE, expected);
}

#[test]
fn a_force_uses_the_force_mode_with_all_255_steps() {
    for (force, expected) in [
        (18, "01 00 12 00 00 00 00 00 00 00 00"),
        (204, "01 00 CC 00 00 00 00 00 00 00 00"),
        (255, "01 00 FF 00 00 00 00 00 00 00 00"),
    ] {
        let effect = TriggerEffect::from(Trigger::Force(force));
        assert_eq!(hex(effect.bytes()), expected);
    }
}

#[test]
fn an_input_report_has_both_trigger_positions() {
    let mut input = [0x80; usb::INPUT_REPORT_SIZE];
    input[0] = 0x01;
    input[5] = 255;
    input[6] = 51;
    let expected = TriggerPositions {
        brake: 1.0,
        throttle: 0.2,
    };
    assert_eq!(usb::trigger_positions(&input), Some(expected));
    input[0] = 0x31;
    assert_eq!(usb::trigger_positions(&input), None, "another report");
}

#[test]
fn an_input_report_says_whether_the_app_was_the_last_to_write() {
    let mut input = [0; usb::INPUT_REPORT_SIZE];
    input[0] = 0x01;
    assert_eq!(usb::is_ours(&input), Some(false));
    input[44..48].copy_from_slice(&[0xE5, 0xD5, 0xE0, 0xAC]);
    assert_eq!(usb::is_ours(&input), Some(true));
    input[0] = 0x31;
    assert_eq!(usb::is_ours(&input), None, "another report");
}
