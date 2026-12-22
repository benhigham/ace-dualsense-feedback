//! Report bytes, against the trigger prototype's own and the USB research's test vectors.

use feedback_core::usb::{self, RELEASE, TriggerEffect};
use feedback_core::{ControllerFrame, Resistance, Trigger};

const BALANCED_BRAKE: Resistance = Resistance {
    initial: 35,
    at_wall: 75,
    end: 100,
    wall: 85,
};

const BALANCED_THROTTLE: Resistance = Resistance {
    initial: 20,
    at_wall: 45,
    end: 60,
    wall: 90,
};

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
fn balanced_brake_resistance_becomes_the_prototypes_zones() {
    let expected = TriggerEffect::zones([3, 3, 4, 4, 4, 5, 5, 6, 7, 8]);
    let effect = TriggerEffect::from(Trigger::Resistance(BALANCED_BRAKE));
    assert_eq!(effect, expected);
    assert_eq!(hex(effect.bytes()), "21 FF 03 D2 36 B2 3E 00 00 00 00");
}

#[test]
fn balanced_throttle_resistance_becomes_the_prototypes_zones() {
    let expected = TriggerEffect::zones([2, 2, 2, 2, 3, 3, 3, 3, 4, 5]);
    let effect = TriggerEffect::from(Trigger::Resistance(BALANCED_THROTTLE));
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
fn a_report_has_both_triggers_and_silent_rumble() {
    let report = usb::report(&ControllerFrame {
        brake_trigger: Trigger::Resistance(BALANCED_BRAKE),
        throttle_trigger: Trigger::Resistance(BALANCED_THROTTLE),
        ..ControllerFrame::default()
    });
    assert_eq!(
        hex(&report),
        "02 0E 40 00 00 00 00 00 00 00 00 \
         21 FF 03 49 22 49 23 00 00 00 00 \
         21 FF 03 D2 36 B2 3E 00 00 00 00 \
         00 00 00 00 00 00 04 00 00 00 00 00 00 00 00"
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
