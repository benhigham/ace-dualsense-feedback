//! The presets, which are readable JSON files. The built-in ones ship inside the app, and their
//! files are the source of truth for their values.

use std::cell::Cell;
use std::ops::RangeInclusive;

use feedback_core::{
    AidEffect, AidStyle, Burst, Fade, LimiterEffect, LimiterStyle, Preset, Pulse, Resistance,
    SlipEffect, SlipStyle, SteadySettings,
};

use crate::fields::{self, Fields};

/// A preset that comes with the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuiltIn {
    #[default]
    Balanced,
    Light,
}

impl BuiltIn {
    /// In the order that players see them.
    pub const ALL: [Self; 2] = [Self::Balanced, Self::Light];

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::Light => "Light",
        }
    }

    /// The preset's file.
    pub fn json(self) -> &'static str {
        match self {
            Self::Balanced => include_str!("../presets/balanced.json"),
            Self::Light => include_str!("../presets/light.json"),
        }
    }

    pub fn preset(self) -> Preset {
        read(self.json().as_bytes()).expect("the tests read every built-in preset")
    }
}

const PERCENT: RangeInclusive<u8> = 0..=100;
/// It can't be at either end of the travel.
const WALL: RangeInclusive<u8> = 10..=95;
const DUTY_CYCLE: RangeInclusive<u8> = 10..=90;
/// Of beats. The app takes about 250 steps a second, so it couldn't keep up with much faster ones.
const FREQUENCY: RangeInclusive<u8> = 2..=40;
const BURST_FREQUENCY: RangeInclusive<u8> = 10..=200;
const BURST_MS: RangeInclusive<u16> = 5..=60;
const ATTACK_MS: RangeInclusive<u16> = 1..=300;
const RELEASE_MS: RangeInclusive<u16> = 1..=500;

const AID_STYLES: [(&str, AidStyle); 3] = [
    ("pulse", AidStyle::Pulse),
    ("burst", AidStyle::Burst),
    ("vibration", AidStyle::Vibration),
];
const SLIP_STYLES: [(&str, SlipStyle); 4] = [
    ("pulse", SlipStyle::Pulse),
    ("burst", SlipStyle::Burst),
    ("vibration", SlipStyle::Vibration),
    ("resistanceDrop", SlipStyle::ResistanceDrop),
];
const LIMITER_STYLES: [(&str, LimiterStyle); 2] = [
    ("pulse", LimiterStyle::Pulse),
    ("burst", LimiterStyle::Burst),
];

/// Reads a preset file, which may come from another version of the app or have been edited by hand.
/// Numbers out of range are limited, and unknown settings are skipped. Any that are missing or make
/// no sense come from Balanced. It only fails if the file isn't JSON with named values.
pub fn read(json: &[u8]) -> serde_json::Result<Preset> {
    let file = fields::parse(json)?;
    // Nothing needs to say so until players can import presets.
    let lost = Cell::new(false);
    let file = Fields::new(&file, &lost);
    let balanced = Preset::default();
    Ok(Preset {
        brake_resistance: resistance(&file.part("brakeResistance"), balanced.brake_resistance),
        throttle_resistance: resistance(
            &file.part("throttleResistance"),
            balanced.throttle_resistance,
        ),
        abs: aid(&file.part("abs"), balanced.abs),
        wheel_lock: slip(&file.part("wheelLock"), balanced.wheel_lock),
        tc: aid(&file.part("tc"), balanced.tc),
        wheelspin: slip(&file.part("wheelspin"), balanced.wheelspin),
        limiter: limiter(&file.part("limiter"), balanced.limiter),
    })
}

fn resistance(file: &Fields, balanced: Resistance) -> Resistance {
    Resistance {
        initial: file.number("initial", PERCENT, balanced.initial),
        at_wall: file.number("atWall", PERCENT, balanced.at_wall),
        end: file.number("end", PERCENT, balanced.end),
        wall: file.number("wall", WALL, balanced.wall),
    }
}

fn aid(file: &Fields, balanced: AidEffect) -> AidEffect {
    AidEffect {
        style: file.choice("style", &AID_STYLES, balanced.style),
        steady: steady(file, balanced.steady),
    }
}

fn slip(file: &Fields, balanced: SlipEffect) -> SlipEffect {
    let drop = file.part("resistanceDrop");
    SlipEffect {
        style: file.choice("style", &SLIP_STYLES, balanced.style),
        steady: steady(file, balanced.steady),
        drop_depth: drop.number("depth", PERCENT, balanced.drop_depth),
    }
}

fn limiter(file: &Fields, balanced: LimiterEffect) -> LimiterEffect {
    LimiterEffect {
        style: file.choice("style", &LIMITER_STYLES, balanced.style),
        fade: fade(file, balanced.fade),
        pulse: pulse(&file.part("pulse"), balanced.pulse),
        burst: burst(&file.part("burst"), balanced.burst),
    }
}

fn steady(file: &Fields, balanced: SteadySettings) -> SteadySettings {
    let vibration = file.part("vibration");
    SteadySettings {
        fade: fade(file, balanced.fade),
        frequency: file.number("frequencyHz", FREQUENCY, balanced.frequency),
        pulse: pulse(&file.part("pulse"), balanced.pulse),
        duty_cycle: file.number("dutyCycle", DUTY_CYCLE, balanced.duty_cycle),
        burst: burst(&file.part("burst"), balanced.burst),
        vibration_amplitude: vibration.number("amplitude", PERCENT, balanced.vibration_amplitude),
    }
}

fn fade(file: &Fields, balanced: Fade) -> Fade {
    Fade {
        attack: file.milliseconds("attackMs", ATTACK_MS, balanced.attack),
        release: file.milliseconds("releaseMs", RELEASE_MS, balanced.release),
    }
}

fn pulse(file: &Fields, balanced: Pulse) -> Pulse {
    Pulse {
        force: file.number("force", PERCENT, balanced.force),
        depth: file.number("depth", PERCENT, balanced.depth),
    }
}

fn burst(file: &Fields, balanced: Burst) -> Burst {
    Burst {
        amplitude: file.number("amplitude", PERCENT, balanced.amplitude),
        duration: file.milliseconds("durationMs", BURST_MS, balanced.duration),
        frequency: file.number("frequencyHz", BURST_FREQUENCY, balanced.frequency),
    }
}
