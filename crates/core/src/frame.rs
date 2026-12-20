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
