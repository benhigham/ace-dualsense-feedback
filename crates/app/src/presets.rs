//! The presets, which are readable JSON files. The built-in ones ship inside the app, and their
//! files are the source of truth for their values.

use std::cell::Cell;
use std::ops::RangeInclusive;

use feedback_core::{
    AidEffect, AidStyle, Burst, Fade, Feel, LimiterEffect, LimiterStyle, Pulse, Resistance,
    SlipEffect, SlipStyle, SteadySettings,
};

use crate::fields::{self, Fields};
use crate::levels::{EffectsStep, Levels, ResistanceStep};

/// A preset that comes with the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuiltIn {
    #[default]
    Balanced,
}

impl BuiltIn {
    /// In the order that players see them.
    pub const ALL: [Self; 1] = [Self::Balanced];

    /// Whether there's more than one to choose from. The window and the tray only show them then.
    pub const ANY_CHOICE: bool = Self::ALL.len() > 1;

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
        }
    }

    /// The preset's file.
    pub fn json(self) -> &'static str {
        match self {
            Self::Balanced => include_str!("../presets/balanced.json"),
        }
    }

    pub fn preset(self) -> Preset {
        let json = self.json().as_bytes();
        let preset = match self {
            // It's what fills the gaps in the others, so it can't have any itself.
            Self::Balanced => read_over(json, |_, _| Feel::default()),
        };
        preset.expect("the tests read every built-in preset")
    }
}

/// A preset, which has its own values for every step of the levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    /// For each step of both resistances, and of the effects that are matched to it.
    feels: [[Feel; TUNED.len()]; RESISTANCES.len()],
}

/// The steps with values in a preset's file, with their names there. Without any effects, there's
/// nothing to have values for.
const RESISTANCES: [(&str, ResistanceStep); 2] = [
    ("light", ResistanceStep::Light),
    ("standard", ResistanceStep::Standard),
];
const TUNED: [(&str, EffectsStep); 3] = [
    ("subtle", EffectsStep::Subtle),
    ("standard", EffectsStep::Standard),
    ("strong", EffectsStep::Strong),
];

impl Preset {
    /// What the core needs for these levels. The triggers don't affect each other, so each one's
    /// effects are matched to its own resistance.
    pub fn at(&self, levels: Levels) -> Feel {
        let brake = self.matched(levels.brake_resistance, levels.trigger_effects);
        let throttle = self.matched(levels.throttle_resistance, levels.trigger_effects);
        let mut feel = Feel {
            brake_resistance: brake.brake_resistance,
            abs: brake.abs,
            wheel_lock: brake.wheel_lock,
            ..throttle
        };
        if levels.trigger_effects == EffectsStep::Off {
            for on in [
                &mut feel.abs.on,
                &mut feel.wheel_lock.on,
                &mut feel.tc.on,
                &mut feel.wheelspin.on,
                &mut feel.limiter.on,
            ] {
                *on = false;
            }
        }
        feel
    }

    /// The values of both triggers with the same resistance step.
    fn matched(&self, resistance: ResistanceStep, effects: EffectsStep) -> Feel {
        let resistance = match resistance {
            ResistanceStep::Light => 0,
            ResistanceStep::Standard => 1,
        };
        let effects = match effects {
            EffectsStep::Subtle => 0,
            EffectsStep::Standard | EffectsStep::Off => 1,
            EffectsStep::Strong => 2,
        };
        self.feels[resistance][effects]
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
/// no sense come from Balanced at the same steps. It only fails if the file isn't JSON with named
/// values.
pub fn read(json: &[u8]) -> serde_json::Result<Preset> {
    let balanced = BuiltIn::Balanced.preset();
    read_over(json, |resistance, effects| {
        balanced.matched(resistance, effects)
    })
}

/// Reads a preset file, with `otherwise` for the values that it doesn't have at each step.
fn read_over(
    json: &[u8],
    otherwise: impl Fn(ResistanceStep, EffectsStep) -> Feel,
) -> serde_json::Result<Preset> {
    let file = fields::parse(json)?;
    // Nothing needs to say so until players can import presets.
    let lost = Cell::new(false);
    let file = Fields::new(&file, &lost);
    let feels = RESISTANCES.map(|(resistance, resistance_step)| {
        TUNED.map(|(effects, effects_step)| {
            let steps = [resistance, effects];
            feel(&file, steps, otherwise(resistance_step, effects_step))
        })
    });
    Ok(Preset { feels })
}

/// The values for two steps, by their names in the file: the resistance's and then the effects'.
fn feel(file: &Fields, steps: [&str; 2], otherwise: Feel) -> Feel {
    let held = |name, otherwise| resistance(&file.part(name).part(steps[0]), otherwise);
    Feel {
        brake_resistance: held("brakeResistance", otherwise.brake_resistance),
        throttle_resistance: held("throttleResistance", otherwise.throttle_resistance),
        abs: aid(&file.part("abs"), steps, otherwise.abs),
        wheel_lock: slip(&file.part("wheelLock"), steps, otherwise.wheel_lock),
        tc: aid(&file.part("tc"), steps, otherwise.tc),
        wheelspin: slip(&file.part("wheelspin"), steps, otherwise.wheelspin),
        limiter: limiter(&file.part("limiter"), steps, otherwise.limiter),
    }
}

fn resistance(file: &Fields, otherwise: Resistance) -> Resistance {
    Resistance {
        initial: file.number("initial", PERCENT, otherwise.initial),
        at_wall: file.number("atWall", PERCENT, otherwise.at_wall),
        end: file.number("end", PERCENT, otherwise.end),
        wall: file.number("wall", WALL, otherwise.wall),
    }
}

fn aid(file: &Fields, steps: [&str; 2], otherwise: AidEffect) -> AidEffect {
    AidEffect {
        on: otherwise.on,
        style: file.choice("style", &AID_STYLES, otherwise.style),
        steady: steady(file, steps, otherwise.steady),
    }
}

fn slip(file: &Fields, steps: [&str; 2], otherwise: SlipEffect) -> SlipEffect {
    let drop = file.part("resistanceDrop");
    SlipEffect {
        on: otherwise.on,
        style: file.choice("style", &SLIP_STYLES, otherwise.style),
        steady: steady(file, steps, otherwise.steady),
        drop_depth: drop.number("depth", PERCENT, otherwise.drop_depth),
    }
}

fn limiter(file: &Fields, steps: [&str; 2], otherwise: LimiterEffect) -> LimiterEffect {
    LimiterEffect {
        on: otherwise.on,
        style: file.choice("style", &LIMITER_STYLES, otherwise.style),
        fade: fade(file, otherwise.fade),
        pulse: pulse(file, steps, otherwise.pulse),
        burst: burst(&file.part("burst"), otherwise.burst),
    }
}

fn steady(file: &Fields, steps: [&str; 2], otherwise: SteadySettings) -> SteadySettings {
    let vibration = file.part("vibration");
    SteadySettings {
        fade: fade(file, otherwise.fade),
        frequency: file.number("frequencyHz", FREQUENCY, otherwise.frequency),
        pulse: pulse(file, steps, otherwise.pulse),
        duty_cycle: file.number("dutyCycle", DUTY_CYCLE, otherwise.duty_cycle),
        burst: burst(&file.part("burst"), otherwise.burst),
        vibration_amplitude: vibration.number("amplitude", PERCENT, otherwise.vibration_amplitude),
    }
}

fn fade(file: &Fields, otherwise: Fade) -> Fade {
    Fade {
        attack: file.milliseconds("attackMs", ATTACK_MS, otherwise.attack),
        release: file.milliseconds("releaseMs", RELEASE_MS, otherwise.release),
    }
}

fn pulse(file: &Fields, steps: [&str; 2], otherwise: Pulse) -> Pulse {
    let file = file.part("pulse").part(steps[0]).part(steps[1]);
    Pulse {
        force: file.number("force", PERCENT, otherwise.force),
        push: file.number("push", PERCENT, otherwise.push),
        depth: file.number("depth", PERCENT, otherwise.depth),
        depth_at_full_press: file.number(
            "depthAtFullPress",
            PERCENT,
            otherwise.depth_at_full_press,
        ),
    }
}

fn burst(file: &Fields, otherwise: Burst) -> Burst {
    Burst {
        amplitude: file.number("amplitude", PERCENT, otherwise.amplitude),
        duration: file.milliseconds("durationMs", BURST_MS, otherwise.duration),
        frequency: file.number("frequencyHz", BURST_FREQUENCY, otherwise.frequency),
    }
}
