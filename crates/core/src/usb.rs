//! The bytes of the DualSense's USB output report. The USB research (issue #3) explains each one.

use std::array;

use crate::frame::{ControllerFrame, Trigger};

/// The bytes in a report that mean something. The device can ask for more, which have to be 0.
pub const REPORT_SIZE: usize = 48;

pub type Report = [u8; REPORT_SIZE];

/// Turns both triggers off and changes nothing else, to leave the controller as it was found.
pub const RELEASE: Report = {
    let mut report = [0; REPORT_SIZE];
    report[0] = REPORT_ID;
    report[1] = BOTH_TRIGGERS;
    report[THROTTLE_TRIGGER] = MODE_OFF;
    report[BRAKE_TRIGGER] = MODE_OFF;
    report
};

const REPORT_ID: u8 = 0x02;

/// Flags for byte 1, which say what the report changes.
const BOTH_TRIGGERS: u8 = 0x0C;
const RUMBLE: u8 = 0x02;
/// Flag for byte 2. Byte 37 can weaken the triggers, so it's set to 0 in case another program has.
const STRENGTH_REDUCTION: u8 = 0x40;
/// Flag for byte 39, which goes with `RUMBLE` on current firmware.
const IMPROVED_RUMBLE: u8 = 0x04;

/// Where each trigger's effect starts.
const THROTTLE_TRIGGER: usize = 11;
const BRAKE_TRIGGER: usize = 22;

const MODE_OFF: u8 = 0x05;
const MODE_ZONES: u8 = 0x21;

/// The report for a frame. The lightbar and the frame's rumble aren't sent yet, and the rumble
/// motors are kept silent.
pub fn report(frame: &ControllerFrame) -> Report {
    let mut report = [0; REPORT_SIZE];
    report[0] = REPORT_ID;
    report[1] = BOTH_TRIGGERS | RUMBLE;
    report[2] = STRENGTH_REDUCTION;
    report[39] = IMPROVED_RUMBLE;
    for (start, trigger) in [
        (THROTTLE_TRIGGER, frame.throttle_trigger),
        (BRAKE_TRIGGER, frame.brake_trigger),
    ] {
        let effect = TriggerEffect::from(trigger).0;
        report[start..start + effect.len()].copy_from_slice(&effect);
    }
    report
}

/// What the controller is told to do with one trigger.
///
/// It can only be made in ways that are safe to send. Modes `0xFC` to `0xFE` leave the trigger
/// broken until the controller is reset, so nothing here may ever take a mode from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEffect([u8; 11]);

impl TriggerEffect {
    pub const OFF: Self = Self([MODE_OFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    /// Resistance that the controller holds by itself, with a strength from 0 to 8 for each tenth
    /// of the travel. Without any strength it's `OFF`, so that easing never sends a report that
    /// changes nothing.
    pub fn zones(strengths: [u8; 10]) -> Self {
        let mut active = 0_u16;
        let mut packed = 0_u32;
        for (zone, strength) in strengths.into_iter().enumerate() {
            if strength > 0 {
                active |= 1 << zone;
                packed |= u32::from(strength.min(8) - 1) << (3 * zone);
            }
        }
        if active == 0 {
            return Self::OFF;
        }
        let mut effect = [0; 11];
        effect[0] = MODE_ZONES;
        effect[1..3].copy_from_slice(&active.to_le_bytes());
        effect[3..7].copy_from_slice(&packed.to_le_bytes());
        Self(effect)
    }

    pub fn bytes(&self) -> &[u8; 11] {
        &self.0
    }
}

impl From<Trigger> for TriggerEffect {
    fn from(trigger: Trigger) -> Self {
        match trigger {
            Trigger::Off => Self::OFF,
            // The first zone is the trigger at rest and the last is fully pressed.
            Trigger::Resistance(resistance) => Self::zones(array::from_fn(|zone| {
                (resistance.force_at(zone as f32 / 9.0) * 8.0).round() as u8
            })),
        }
    }
}
