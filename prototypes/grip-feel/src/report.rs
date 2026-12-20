//! DualSense USB report bytes. Layout from docs/research/dualsense-usb-output.md (issue #3),
//! carried over from the trigger-feel prototype (issues #9 and #15). Issue #10 adds optional
//! rumble (no rumble flags at all while haptics play) and the motion sensors.

pub const OFF: [u8; 11] = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// Our signature in the top bits of the host timestamp, which the controller echoes back.
pub const TAG: u32 = 0xACE9_0000;
pub const TAG_MASK: u32 = 0xFFFF_0000;

/// Output report 0x02. Only fields whose flag is set are applied.
#[derive(Clone, Copy, Default)]
pub struct Out {
    pub flags0: u8,
    pub flags1: u8,
    pub flags2: u8,
    /// Byte 37: high nibble trigger strength reduction (0 full strength), low nibble rumble.
    pub reduction: u8,
    pub motors: (u8, u8), // right (light), left (heavy)
    pub right: [u8; 11],
    pub left: [u8; 11],
    pub tag: u32,
}

impl Out {
    /// Both triggers, and rumble only when `rumble` is given as (right/light, left/heavy).
    /// Without rumble the report carries no rumble flags, so the actuators play the haptics audio:
    /// any rumble flag, even with both motors at 0, mutes it (research for issue #3).
    pub fn new(left: [u8; 11], right: [u8; 11], rumble: Option<(u8, u8)>) -> Self {
        match rumble {
            // Improved rumble, firmware 2.24 or later.
            Some(m) => Out { flags0: 0x0E, flags2: 0x04, motors: m, left, right, ..Default::default() },
            None => Out { flags0: 0x0C, left, right, ..Default::default() },
        }
    }
    pub fn released() -> Self {
        Out { flags0: 0x0C, left: OFF, right: OFF, ..Default::default() }
    }
    pub fn bytes(&self) -> [u8; 48] {
        let mut b = [0u8; 48];
        b[0] = 0x02;
        b[1] = self.flags0;
        b[2] = self.flags1;
        b[3] = self.motors.0;
        b[4] = self.motors.1;
        b[11..22].copy_from_slice(&self.right);
        b[22..33].copy_from_slice(&self.left);
        b[33..37].copy_from_slice(&self.tag.to_le_bytes());
        b[37] = self.reduction;
        b[39] = self.flags2;
        b
    }
}

fn zones(mode: u8, z: [u8; 10], hz: u8) -> [u8; 11] {
    let (mut mask, mut packed) = (0u16, 0u32);
    for (n, &s) in z.iter().enumerate().filter(|(_, s)| **s > 0) {
        mask |= 1 << n;
        packed |= ((s.min(8) - 1) as u32) << (3 * n);
    }
    let mut e = [0u8; 11];
    e[0] = mode;
    e[1..3].copy_from_slice(&mask.to_le_bytes());
    e[3..7].copy_from_slice(&packed.to_le_bytes());
    e[9] = hz;
    e
}

/// Resistance, a strength 0-8 for each of ten zones along the travel (mode 0x21).
pub fn weight(z: [u8; 10]) -> [u8; 11] {
    zones(0x21, z, 0)
}

/// Vibration, an amplitude 0-8 for each zone, at one frequency (mode 0x26).
pub fn vibrate(z: [u8; 10], hz: u8) -> [u8; 11] {
    zones(0x26, z, hz)
}

/// Unofficial "simple feedback" (mode 0x01): one resistance from the top of the travel, 0-255.
/// Finer steps than the official 0-8, which matters when the app moves the force itself.
pub fn simple_feedback(strength: u8) -> [u8; 11] {
    [0x01, 0, strength, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// The parts of an input report this prototype uses.
#[derive(Clone, Copy, Default)]
pub struct Input {
    pub l2: u8,
    pub r2: u8,
    pub mute: bool,
    pub echo: u32,
    pub effect: u8, // low nibble right, high nibble left
    /// Bytes 42 (right) and 43 (left): high nibble trigger status, low nibble stop location.
    pub status_r: u8,
    pub status_l: u8,
    /// Angular rate and acceleration, raw. About 8192 per g for the accelerometer.
    pub gyro: [i16; 3],
    pub accel: [i16; 3],
}

pub fn parse(b: &[u8]) -> Option<Input> {
    if b.len() < 49 || b[0] != 0x01 {
        return None;
    }
    Some(Input {
        l2: b[5],
        r2: b[6],
        mute: b[10] & 0x04 != 0,
        echo: u32::from_le_bytes([b[44], b[45], b[46], b[47]]),
        effect: b[48],
        status_r: b[42],
        status_l: b[43],
        gyro: std::array::from_fn(|i| i16::from_le_bytes([b[16 + 2 * i], b[17 + 2 * i]])),
        accel: std::array::from_fn(|i| i16::from_le_bytes([b[22 + 2 * i], b[23 + 2 * i]])),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    // Vectors from the research note.
    #[test]
    fn vectors() {
        let hex = |e: [u8; 11]| e.map(|b| format!("{b:02X}")).join(" ");
        assert_eq!(hex(weight([5; 10])), "21 FF 03 24 49 92 24 00 00 00 00");
        assert_eq!(hex(weight([3, 4, 4, 5, 6, 6, 7, 7, 8, 8])), "21 FF 03 DA D8 DA 3F 00 00 00 00");
        assert_eq!(hex(vibrate([0, 0, 4, 4, 4, 4, 4, 4, 4, 4], 15)), "26 FC 03 C0 B6 6D 1B 00 00 0F 00");
    }
}
