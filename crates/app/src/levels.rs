//! The levels: how strong each part of the feedback is, from a few named steps. Each preset has its
//! own values for every step, so no combination of them can spoil the feel.

/// The player's choice for each part of the feedback. It stays the same when the preset changes.
/// The default is Standard for all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels {
    pub brake_resistance: ResistanceStep,
    pub throttle_resistance: ResistanceStep,
    pub trigger_effects: EffectsStep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResistanceStep {
    Light,
    #[default]
    Standard,
}

impl ResistanceStep {
    /// Every step from the weakest to the strongest, with the name that players see.
    pub const NAMED: [(&str, Self); 2] = [("Light", Self::Light), ("Standard", Self::Standard)];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EffectsStep {
    Off,
    Subtle,
    #[default]
    Standard,
    Strong,
}

impl EffectsStep {
    /// As for `ResistanceStep::NAMED`.
    pub const NAMED: [(&str, Self); 4] = [
        ("Off", Self::Off),
        ("Subtle", Self::Subtle),
        ("Standard", Self::Standard),
        ("Strong", Self::Strong),
    ];
}
