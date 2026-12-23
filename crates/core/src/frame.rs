/// What every output should do right now. The default is everything off.
///
/// The haptics scene joins it when haptics do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControllerFrame {
    pub brake_trigger: Trigger,
    pub throttle_trigger: Trigger,
    pub lightbar: Colour,
    pub rumble: Rumble,
}

/// What one adaptive trigger does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    /// Loose, with no resistance.
    #[default]
    Off,
    /// Pushes back by an amount that depends only on how far it's pressed.
    Resistance(Resistance),
    /// Pushes back this hard, out of 255, wherever it is in its travel. It takes the force mode, and
    /// is worked out again for every frame.
    Force(u8),
    /// Vibrates, and is otherwise loose.
    Vibration {
        /// From 1 to 8, which is as finely as the controller can tell them apart.
        amplitude: u8,
        /// In Hz.
        frequency: u8,
    },
}

impl Trigger {
    /// The force at a point in the travel, both from 0 to 1. Vibration isn't counted as a force.
    pub fn force_at(&self, travel: f32) -> f32 {
        match self {
            Self::Off | Self::Vibration { .. } => 0.0,
            Self::Resistance(resistance) => resistance.force_at(travel),
            Self::Force(force) => f32::from(*force) / 255.0,
        }
    }
}

/// How far each trigger is pressed, from 0 to 1. The controller measures it, and ACE's own pedal
/// values only stand in when there isn't one, because ACE applies a curve and a dead zone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriggerPositions {
    pub brake: f32,
    pub throttle: f32,
}

/// A trigger's resistance along its travel: two straight lines that meet at the wall. Everything is
/// a percentage, of the trigger's full force or of its travel. A gain can take the forces past 100,
/// and then the trigger gives all it has from where the lines pass that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resistance {
    /// The force as soon as the trigger is touched.
    pub initial: u8,
    /// The force at the wall.
    pub at_wall: u8,
    /// The force when the trigger is fully pressed.
    pub end: u8,
    /// Where the wall is in the travel. It can't be at either end.
    pub wall: u8,
}

impl Resistance {
    /// The force at a point in the travel, both from 0 to 1.
    pub fn force_at(&self, travel: f32) -> f32 {
        let [initial, at_wall, end, wall] = [self.initial, self.at_wall, self.end, self.wall]
            .map(|percent| f32::from(percent) / 100.0);
        let force = if travel <= wall {
            initial + (at_wall - initial) * travel / wall
        } else {
            at_wall + (end - at_wall) * (travel - wall) / (1.0 - wall)
        };
        force.min(1.0)
    }

    /// The same curve with no force past 100, for taking a share of what the trigger really gives.
    /// It gets to 100 a little later than the curve that a gain took past it.
    pub(crate) fn capped(self) -> Self {
        Self {
            initial: self.initial.min(100),
            at_wall: self.at_wall.min(100),
            end: self.end.min(100),
            wall: self.wall,
        }
    }

    /// The same curve with a share of its force, which can be more than 1. The wall stays where it
    /// is.
    pub(crate) fn scaled(self, share: f32) -> Self {
        let scale = |force: u8| (f32::from(force) * share).round() as u8;
        Self {
            initial: scale(self.initial),
            at_wall: scale(self.at_wall),
            end: scale(self.end),
            wall: self.wall,
        }
    }
}

/// The lightbar's colour. Black is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colour {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// The strengths of the two rumble motors. Zero is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rumble {
    pub heavy: u8,
    pub light: u8,
}
