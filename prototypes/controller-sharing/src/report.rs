//! DualSense USB report bytes. Layout from docs/research/dualsense-usb-output.md (issue #3).

pub const OFF: [u8; 11] = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const WEAPON: [u8; 11] = [0x25, 0x24, 0, 0x05, 0, 0, 0, 0, 0, 0, 0];

/// Our signature in the top bits of the host timestamp, which the controller should echo back.
pub const TAG: u32 = 0xACE0_0000;
pub const TAG_MASK: u32 = 0xFFF0_0000;

/// Output report 0x02. Only fields whose flag is set are applied.
#[derive(Clone, Copy, Default)]
pub struct Out {
    pub flags0: u8,
    pub flags1: u8,
    pub flags2: u8,
    pub motors: (u8, u8), // right (light), left (heavy)
    pub right: [u8; 11],
    pub left: [u8; 11],
    pub rgb: [u8; 3],
    pub light_setup: u8,
    pub tag: u32,
}

impl Out {
    pub fn triggers(left: [u8; 11], right: [u8; 11]) -> Self {
        Out { flags0: 0x0C, left, right, ..Default::default() }
    }
    pub fn lightbar(rgb: [u8; 3]) -> Self {
        Out { flags1: 0x04, rgb, ..Default::default() }
    }
    /// Improved = what SDL sends from firmware 2.24. Legacy = the older flags.
    pub fn rumble(improved: bool, right: u8, left: u8) -> Self {
        let (flags0, flags2) = if improved { (0x02, 0x04) } else { (0x03, 0x00) };
        Out { flags0, flags2, motors: (right, left), ..Default::default() }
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
        b[39] = self.flags2;
        b[42] = self.light_setup;
        b[45..48].copy_from_slice(&self.rgb);
        b
    }
}

fn zones(mode: u8, z: [u8; 10], hz: u8) -> [u8; 11] {
    let (mut mask, mut packed) = (0u16, 0u32);
    for (n, &s) in z.iter().enumerate().filter(|(_, s)| **s > 0) {
        mask |= 1 << n;
        packed |= ((s - 1) as u32) << (3 * n);
    }
    let mut e = [0u8; 11];
    e[0] = mode;
    e[1..3].copy_from_slice(&mask.to_le_bytes());
    e[3..7].copy_from_slice(&packed.to_le_bytes());
    e[9] = hz;
    e
}

pub fn weight(z: [u8; 10]) -> [u8; 11] {
    zones(0x21, z, 0)
}

pub fn vibrate(z: [u8; 10], hz: u8) -> [u8; 11] {
    zones(0x26, z, hz)
}

/// What input byte 48 should say for an effect: 1 feedback, 2 weapon, 3 vibration.
pub fn effect_id(e: &[u8; 11]) -> u8 {
    match e[0] {
        0x21 => 1,
        0x25 => 2,
        0x26 => 3,
        _ => 0,
    }
}

/// One input report, plus when it arrived.
#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub t: u64, // microseconds since the program started
    pub seq: u8,
    pub l2: u8,
    pub r2: u8,
    pub mute: bool,
    pub accel: [i16; 3],
    pub clock: u32,
    pub status_r: u8,
    pub status_l: u8,
    pub echo: u32,
    pub effect: u8, // low nibble right, high nibble left
}

pub fn parse(t: u64, b: &[u8]) -> Option<Sample> {
    if b.len() < 49 || b[0] != 0x01 {
        return None;
    }
    let i = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    Some(Sample {
        t,
        seq: b[7],
        l2: b[5],
        r2: b[6],
        mute: b[10] & 0x04 != 0,
        accel: [i(22), i(24), i(26)],
        clock: u(28),
        status_r: b[42],
        status_l: b[43],
        echo: u(44),
        effect: b[48],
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
        assert_eq!(hex(weight([0, 1, 2, 3, 4, 4, 5, 6, 7, 8])), "21 FE 03 40 B4 B1 3E 00 00 00 00");
        assert_eq!(hex(weight([3, 4, 4, 5, 6, 6, 7, 7, 8, 8])), "21 FF 03 DA D8 DA 3F 00 00 00 00");
        assert_eq!(hex(vibrate([0, 0, 4, 4, 4, 4, 4, 4, 4, 4], 15)), "26 FC 03 C0 B6 6D 1B 00 00 0F 00");
    }
}
