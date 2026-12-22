//! The bytes of the DualSense's USB reports. The USB research (issue #3) explains each one.

use std::array;

use crate::frame::{ControllerFrame, Trigger, TriggerPositions};

/// The bytes in a report that mean something. The device can ask for more, which have to be 0.
pub const REPORT_SIZE: usize = 48;

pub type Report = [u8; REPORT_SIZE];

pub const INPUT_REPORT_SIZE: usize = 64;

/// What the controller sends about every 4 ms.
pub type InputReport = [u8; INPUT_REPORT_SIZE];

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
const INPUT_REPORT_ID: u8 = 0x01;

/// Flags for byte 1, which say what the report changes.
const CHANGES_THROTTLE_TRIGGER: u8 = 0x04;
const CHANGES_BRAKE_TRIGGER: u8 = 0x08;
const BOTH_TRIGGERS: u8 = CHANGES_THROTTLE_TRIGGER | CHANGES_BRAKE_TRIGGER;
const RUMBLE: u8 = 0x02;
/// Flag for byte 2. Byte 37 can weaken the triggers, so it's set to 0 in case another program has.
const STRENGTH_REDUCTION: u8 = 0x40;
/// Flag for byte 39, which goes with `RUMBLE` on current firmware.
const IMPROVED_RUMBLE: u8 = 0x04;

/// Where each trigger's effect starts.
const THROTTLE_TRIGGER: usize = 11;
const BRAKE_TRIGGER: usize = 22;
const EFFECT_SIZE: usize = 11;

/// The app's mark on its reports, in a field that does nothing but come back in the input reports.
/// It's how the app knows that no other program has written since. The release doesn't have it.
const TAG: [u8; 4] = 0xACE0_D5E5_u32.to_le_bytes();
const TAG_AT: usize = 33;
const ECHO_AT: usize = 44;

/// Where an effect has its vibration frequency.
const VIBRATION_FREQUENCY: usize = 9;

const MODE_OFF: u8 = 0x05;
const MODE_ZONES: u8 = 0x21;
const MODE_VIBRATION: u8 = 0x26;
/// The force mode, which Sony doesn't document.
const MODE_FORCE: u8 = 0x01;

/// The report for a frame. The lightbar and the frame's rumble aren't sent yet, and the rumble
/// motors are kept silent.
pub fn report(frame: &ControllerFrame) -> Report {
    let mut report = [0; REPORT_SIZE];
    report[0] = REPORT_ID;
    report[1] = BOTH_TRIGGERS | RUMBLE;
    report[2] = STRENGTH_REDUCTION;
    report[TAG_AT..TAG_AT + TAG.len()].copy_from_slice(&TAG);
    report[39] = IMPROVED_RUMBLE;
    for (start, trigger) in [
        (THROTTLE_TRIGGER, frame.throttle_trigger),
        (BRAKE_TRIGGER, frame.brake_trigger),
    ] {
        let effect = TriggerEffect::from(trigger).0;
        report[start..start + EFFECT_SIZE].copy_from_slice(&effect);
    }
    report
}

/// What has to be written for a report to take effect after `last`, if anything.
///
/// The controller keeps up a trigger's resistance or vibration by itself, so that's only written when
/// it changes. A force is written every time.
pub fn changes(report: &Report, last: &Report) -> Option<Report> {
    let mut changes = *report;
    for (start, flag) in [
        (THROTTLE_TRIGGER, CHANGES_THROTTLE_TRIGGER),
        (BRAKE_TRIGGER, CHANGES_BRAKE_TRIGGER),
    ] {
        let effect = start..start + EFFECT_SIZE;
        if report[start] != MODE_FORCE && report[effect.clone()] == last[effect] {
            changes[1] &= !flag;
        }
    }
    (changes[1] & BOTH_TRIGGERS != 0 || report != last).then_some(changes)
}

/// How far the triggers are pressed, unless it's another kind of report.
pub fn trigger_positions(input: &InputReport) -> Option<TriggerPositions> {
    let position = |byte: usize| f32::from(input[byte]) / 255.0;
    (input[0] == INPUT_REPORT_ID).then(|| TriggerPositions {
        brake: position(5),
        throttle: position(6),
    })
}

/// Whether the last report the controller had taken in was one of the app's, unless this is another
/// kind of report. It takes the controller up to about 16 ms to take a report in.
pub fn is_ours(input: &InputReport) -> Option<bool> {
    let echo = &input[ECHO_AT..ECHO_AT + TAG.len()];
    (input[0] == INPUT_REPORT_ID).then(|| echo == TAG)
}

/// What the controller is told to do with one trigger.
///
/// It can only be made in ways that are safe to send. Modes `0xFC` to `0xFE` leave the trigger
/// broken until the controller is reset, so nothing here may ever take a mode from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEffect([u8; EFFECT_SIZE]);

impl TriggerEffect {
    pub const OFF: Self = Self([MODE_OFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    /// Resistance that the controller holds by itself, with a strength from 0 to 8 for each tenth
    /// of the travel. Without any strength it's `OFF`.
    pub fn zones(strengths: [u8; 10]) -> Self {
        Self::in_zones(MODE_ZONES, strengths)
    }

    /// Vibration that the controller keeps up by itself, with an amplitude from 0 to 8 for each
    /// tenth of the travel, and a frequency in Hz. Without any amplitude it's `OFF`.
    pub fn vibration(amplitudes: [u8; 10], frequency: u8) -> Self {
        let mut effect = Self::in_zones(MODE_VIBRATION, amplitudes);
        if effect != Self::OFF {
            effect.0[VIBRATION_FREQUENCY] = frequency;
        }
        effect
    }

    fn in_zones(mode: u8, strengths: [u8; 10]) -> Self {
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
        let mut effect = [0; EFFECT_SIZE];
        effect[0] = mode;
        effect[1..3].copy_from_slice(&active.to_le_bytes());
        effect[3..7].copy_from_slice(&packed.to_le_bytes());
        Self(effect)
    }

    /// The same force over the whole travel, out of 255.
    pub fn force(force: u8) -> Self {
        Self([MODE_FORCE, 0, force, 0, 0, 0, 0, 0, 0, 0, 0])
    }

    pub fn bytes(&self) -> &[u8; EFFECT_SIZE] {
        &self.0
    }
}

impl From<Trigger> for TriggerEffect {
    fn from(trigger: Trigger) -> Self {
        match trigger {
            Trigger::Off => Self::OFF,
            Trigger::Force(force) => Self::force(force),
            Trigger::Vibration {
                amplitude,
                frequency,
            } => Self::vibration([amplitude; 10], frequency),
            // The first zone is the trigger at rest and the last is fully pressed.
            Trigger::Resistance(resistance) => Self::zones(array::from_fn(|zone| {
                (resistance.force_at(zone as f32 / 9.0) * 8.0).round() as u8
            })),
        }
    }
}
