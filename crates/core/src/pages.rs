use std::fmt;

use crate::frame::TriggerPositions;

/// ACE's graphics status while the player is in the car and not paused.
pub(crate) const LIVE: i32 = 2;

/// ACE's value for reverse gear.
pub(crate) const REVERSE: i32 = 0;

/// ACE's `engine_type` for an electric car. Every petrol car so far reads something else.
const ELECTRIC: u8 = 1;

/// Where the pedals are in the physics page.
const GAS: usize = 4;
const BRAKE: usize = 8;

/// ACE's shared-memory pages as they are now, exactly as ACE wrote them.
///
/// A page is `None` while it isn't open. The physics and graphics pages each start with their
/// packet counter. The source must check that it didn't change during the copy, and never pass on a
/// half-written page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pages<'a> {
    pub ace_running: bool,
    pub physics: Option<&'a [u8]>,
    pub graphics: Option<&'a [u8]>,
    pub static_page: Option<&'a [u8]>,
}

impl Pages<'_> {
    /// Whether any of the three pages is open.
    pub fn any_open(&self) -> bool {
        self.physics.is_some() || self.graphics.is_some() || self.static_page.is_some()
    }

    /// ACE's own status, from the graphics page: 0 off, 1 replay, 2 live, 3 paused.
    pub(crate) fn status(&self) -> Option<i32> {
        int(self.graphics?, 4)
    }

    /// The physics page's packet counter, which ACE moves on with every physics frame.
    pub fn counter(&self) -> Option<i32> {
        int(self.physics?, 0)
    }

    /// ACE's own pedal values, for when there's no controller to say where its triggers are.
    pub fn pedals(&self) -> Option<TriggerPositions> {
        let physics = self.physics?;
        Some(TriggerPositions {
            brake: float(physics, BRAKE)?.clamp(0.0, 1.0),
            throttle: float(physics, GAS)?.clamp(0.0, 1.0),
        })
    }

    /// Whether ACE is running and says it's live, with its physics page open.
    pub(crate) fn live(&self) -> bool {
        self.ace_running && self.counter().is_some() && self.status() == Some(LIVE)
    }

    /// The values the checks read, if both pages are open and big enough.
    pub(crate) fn values(&self) -> Option<Values<'_>> {
        let (physics, graphics) = (self.physics?, self.graphics?);
        let vector = |offset| -> Option<[f32; 3]> {
            Some([
                float(physics, offset)?,
                float(physics, offset + 4)?,
                float(physics, offset + 8)?,
            ])
        };
        let wheels = |offset| -> Option<[f32; 4]> {
            Some([
                float(physics, offset)?,
                float(physics, offset + 4)?,
                float(physics, offset + 8)?,
                float(physics, offset + 12)?,
            ])
        };
        Some(Values {
            gas: float(physics, GAS)?,
            brake: float(physics, BRAKE)?,
            gear: int(physics, 16)?,
            rpm: int(physics, 20)?,
            speed_kmh: float(physics, 28)?,
            velocity: vector(32)?,
            tc: float(physics, 204)?,
            abs: float(physics, 252)?,
            local_velocity: vector(568)?,
            max_rpm: int(physics, 588)?,
            slip_ratio: wheels(640)?,
            graphics_rpm: bytes(graphics, 40).map(u16::from_le_bytes)?,
            electric: *graphics.get(2416)? == ELECTRIC,
            car_model: graphics.get(3086..3086 + 33)?,
        })
    }

    /// The version of the page layout, `sm_version`. Empty while a session loads.
    pub(crate) fn format_version(&self) -> Option<Version> {
        Some(Version::read(self.static_page?.get(..15)?))
    }

    /// ACE's own version, `ac_evo_version`. Empty while a session loads.
    pub(crate) fn game_version(&self) -> Option<Version> {
        Some(Version::read(self.static_page?.get(15..30)?))
    }
}

/// One of the versions on ACE's static page, such as `0.10.1`. It's at most 15 bytes, and isn't
/// always text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Version {
    bytes: [u8; 15],
    len: usize,
}

impl Version {
    /// Reads zero-terminated text. Without a zero, all 15 bytes are the version.
    fn read(field: &[u8]) -> Self {
        let mut bytes = [0; 15];
        let len = field.iter().position(|&byte| byte == 0).unwrap_or(15);
        bytes[..len].copy_from_slice(&field[..len]);
        Self { bytes, len }
    }

    /// The version without its terminating zero.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        String::from_utf8_lossy(self.as_bytes()).fmt(f)
    }
}

impl fmt::Debug for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Version({:?})", self.to_string())
    }
}

/// The values from the physics page, with a few from the graphics page, which ACE updates less
/// often.
pub(crate) struct Values<'a> {
    pub gas: f32,
    pub brake: f32,
    /// 0 is reverse and 1 is neutral.
    pub gear: i32,
    pub rpm: i32,
    pub speed_kmh: f32,
    /// In the world's axes, in m/s.
    pub velocity: [f32; 3],
    /// Whether traction control is working: 0 or 1.
    pub tc: f32,
    /// Whether ABS is working: 0 or 1.
    pub abs: f32,
    /// In the car's axes, in m/s.
    pub local_velocity: [f32; 3],
    /// The car's redline. 0 while ACE has no value for it, such as during a pause.
    pub max_rpm: i32,
    /// How much faster each wheel turns than the car moves, as a share of the car's speed. A locked
    /// wheel reads -1. In reverse the signs are the other way round.
    pub slip_ratio: [f32; 4],
    pub graphics_rpm: u16,
    /// Whether the car is electric, so that its engine never cuts.
    pub electric: bool,
    /// Zero-terminated text.
    pub car_model: &'a [u8],
}

fn bytes<const N: usize>(page: &[u8], offset: usize) -> Option<[u8; N]> {
    page.get(offset..)?.first_chunk().copied()
}

fn int(page: &[u8], offset: usize) -> Option<i32> {
    bytes(page, offset).map(i32::from_le_bytes)
}

fn float(page: &[u8], offset: usize) -> Option<f32> {
    bytes(page, offset).map(f32::from_le_bytes)
}
