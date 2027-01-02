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
            Self::Balanced => read_over(json, |_| Feel::default()),
        };
        preset.expect("the tests read every built-in preset")
    }
}

/// A preset, which has its own values for every step of the levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    /// One for each of `Steps::with_values`.
    feels: Vec<(Steps, Feel)>,
}

/// A step of a trigger's resistance, with a step of the effects that are matched to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Steps {
    resistance: ResistanceStep,
    effects: EffectsStep,
}

impl Steps {
    /// Every pair that a preset has values for. Off has none of its own.
    fn with_values() -> impl Iterator<Item = Self> {
        ResistanceStep::NAMED
            .into_iter()
            .flat_map(|(_, resistance)| {
                let effects = EffectsStep::NAMED.into_iter().map(|(_, effects)| effects);
                effects
                    .filter(|effects| *effects != EffectsStep::Off)
                    .map(move |effects| Self {
                        resistance,
                        effects,
                    })
            })
    }

    /// The part of a preset file's pulse that's for these steps.
    fn pulse<'a>(self, pulse: &Fields<'a>) -> Fields<'a> {
        self.resistance(pulse).part(match self.effects {
            EffectsStep::Subtle => "subtle",
            EffectsStep::Standard | EffectsStep::Off => "standard",
            EffectsStep::Strong => "strong",
        })
    }

    /// The part that's for the resistance step, of a resistance or a pulse.
    fn resistance<'a>(self, file: &Fields<'a>) -> Fields<'a> {
        file.part(match self.resistance {
            ResistanceStep::Light => "light",
            ResistanceStep::Standard => "standard",
        })
    }
}

impl Preset {
    /// What the core needs for these levels. The triggers don't affect each other, so each one's
    /// effects are matched to its own resistance.
    pub fn at(&self, levels: Levels) -> Feel {
        let effects = levels.trigger_effects;
        let [brake, throttle] =
            [levels.brake_resistance, levels.throttle_resistance].map(|resistance| {
                self.both_triggers(Steps {
                    resistance,
                    effects,
                })
            });
        let mut feel = Feel {
            brake_resistance: brake.brake_resistance,
            abs: brake.abs,
            wheel_lock: brake.wheel_lock,
            ..throttle
        };
        if effects == EffectsStep::Off {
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

    /// The values for two steps, with both triggers' resistance at the same one.
    fn both_triggers(&self, mut steps: Steps) -> Feel {
        if steps.effects == EffectsStep::Off {
            steps.effects = EffectsStep::Standard;
        }
        let (_, feel) = (self.feels.iter().find(|(other, _)| *other == steps))
            .expect("a preset has values for every pair of steps");
        *feel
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
    read_over(json, |steps| balanced.both_triggers(steps))
}

/// Reads a preset file, with `otherwise` for the values that it doesn't have at each step.
fn read_over(json: &[u8], otherwise: impl Fn(Steps) -> Feel) -> serde_json::Result<Preset> {
    let file = fields::parse(json)?;
    // Nothing needs to say so until players can import presets.
    let lost = Cell::new(false);
    let file = Fields::new(&file, &lost);
    let feels = Steps::with_values()
        .map(|steps| (steps, feel(&file, steps, otherwise(steps))))
        .collect();
    Ok(Preset { feels })
}

fn feel(file: &Fields, steps: Steps, otherwise: Feel) -> Feel {
    let held = |name, otherwise| resistance(&steps.resistance(&file.part(name)), otherwise);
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

fn aid(file: &Fields, steps: Steps, otherwise: AidEffect) -> AidEffect {
    AidEffect {
        on: file.switch("on", otherwise.on),
        style: file.choice("style", &AID_STYLES, otherwise.style),
        steady: steady(file, steps, otherwise.steady),
    }
}

fn slip(file: &Fields, steps: Steps, otherwise: SlipEffect) -> SlipEffect {
    let drop = file.part("resistanceDrop");
    SlipEffect {
        on: file.switch("on", otherwise.on),
        style: file.choice("style", &SLIP_STYLES, otherwise.style),
        steady: steady(file, steps, otherwise.steady),
        drop_depth: drop.number("depth", PERCENT, otherwise.drop_depth),
    }
}

fn limiter(file: &Fields, steps: Steps, otherwise: LimiterEffect) -> LimiterEffect {
    LimiterEffect {
        on: file.switch("on", otherwise.on),
        style: file.choice("style", &LIMITER_STYLES, otherwise.style),
        fade: fade(file, otherwise.fade),
        pulse: pulse(file, steps, otherwise.pulse),
        burst: burst(&file.part("burst"), otherwise.burst),
    }
}

fn steady(file: &Fields, steps: Steps, otherwise: SteadySettings) -> SteadySettings {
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

fn pulse(file: &Fields, steps: Steps, otherwise: Pulse) -> Pulse {
    let file = steps.pulse(&file.part("pulse"));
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
