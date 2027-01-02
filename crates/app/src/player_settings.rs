//! Everything the player has chosen: the preset, the levels and the app settings. They're
//! remembered between runs, in the folder for all the player's files.

use std::cell::Cell;
use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use feedback_core::Settings;
use serde_json::json;

use crate::fields::{self, Fields};
use crate::levels::{EffectsStep, Levels, ResistanceStep};
use crate::message::TITLE;
use crate::presets::BuiltIn;

/// Where the player's recordings, settings and log go, which is
/// `%AppData%\ACE DualSense Feedback` on Windows. It may not exist yet.
pub fn folder() -> PathBuf {
    let variable = |name| env::var_os(name).filter(|value| !value.is_empty());
    let base = if cfg!(windows) {
        variable("APPDATA").map(PathBuf::from)
    } else {
        (variable("XDG_DATA_HOME").map(PathBuf::from))
            .or_else(|| Some(Path::new(&variable("HOME")?).join(".local/share")))
    };
    // Without any of those, it's in the current folder.
    base.unwrap_or_default().join(TITLE)
}

/// The core's settings, for the control loop to follow while the player changes them. Every clone of
/// this has the same ones.
#[derive(Clone, Default)]
pub struct LatestSettings(Arc<Mutex<Settings>>);

impl LatestSettings {
    fn set(&self, settings: Settings) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = settings;
    }

    /// Brings these up to date. It never waits: if they're being changed right now, they stay as
    /// they are until the next step.
    pub fn update(&self, settings: &mut Settings) {
        if let Ok(latest) = self.0.try_lock() {
            *settings = *latest;
        }
    }
}

/// What the player has chosen, and the file that remembers it.
pub struct PlayerSettings {
    file: PathBuf,
    values: Values,
    latest: LatestSettings,
    problem: Option<Problem>,
}

/// The default is what a new player gets.
#[derive(Clone, Copy)]
struct Values {
    preset: BuiltIn,
    levels: Levels,
    keep_in_tray: bool,
    record_a_drive: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            preset: BuiltIn::default(),
            levels: Levels::default(),
            keep_in_tray: true,
            record_a_drive: false,
        }
    }
}

/// What went wrong with the file, until it's saved again.
enum Problem {
    /// None of it could be read.
    LostAll,
    /// Some values made no sense.
    LostSome,
    NotSaved(io::Error),
}

impl Values {
    /// Any that the file doesn't have, such as when an older version wrote it, are the default. So
    /// are any that make no sense.
    fn read(file: &Path) -> (Self, Option<Problem>) {
        let json = match fs::read(file) {
            Ok(json) => json,
            Err(error) => {
                let is_new = matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
                return (Self::default(), (!is_new).then_some(Problem::LostAll));
            }
        };
        let Ok(json) = fields::parse(&json) else {
            return (Self::default(), Some(Problem::LostAll));
        };
        let lost = Cell::new(false);
        let file = Fields::new(&json, &lost);
        let new = Self::default();
        let levels = file.part("levels");
        let resistance = |name, otherwise| levels.choice(name, &ResistanceStep::NAMED, otherwise);
        let values = Self {
            preset: file.choice(
                "preset",
                &BuiltIn::ALL.map(|preset| (preset.name(), preset)),
                new.preset,
            ),
            levels: Levels {
                brake_resistance: resistance("brakeResistance", new.levels.brake_resistance),
                throttle_resistance: resistance(
                    "throttleResistance",
                    new.levels.throttle_resistance,
                ),
                trigger_effects: levels.choice(
                    "triggerEffects",
                    &EffectsStep::NAMED,
                    new.levels.trigger_effects,
                ),
            },
            keep_in_tray: file.switch("keepInTray", new.keep_in_tray),
            record_a_drive: file.switch("recordADrive", new.record_a_drive),
        };
        (values, lost.get().then_some(Problem::LostSome))
    }

    fn json(&self) -> serde_json::Value {
        let levels = self.levels;
        json!({
            "preset": self.preset.name(),
            "levels": {
                "brakeResistance": name_of(&ResistanceStep::NAMED, levels.brake_resistance),
                "throttleResistance": name_of(&ResistanceStep::NAMED, levels.throttle_resistance),
                "triggerEffects": name_of(&EffectsStep::NAMED, levels.trigger_effects),
            },
            "keepInTray": self.keep_in_tray,
            "recordADrive": self.record_a_drive,
        })
    }

    fn for_core(&self) -> Settings {
        Settings {
            feel: self.preset.preset().at(self.levels),
            ..Settings::default()
        }
    }
}

/// What a step is called, which is also how the file says it.
fn name_of<T: PartialEq>(named: &[(&'static str, T)], step: T) -> &'static str {
    let (name, _) =
        (named.iter().find(|(_, other)| *other == step)).expect("every step has a name");
    name
}

/// If a choice can't be saved, it only lasts until the app closes, and `problem` says so.
impl PlayerSettings {
    /// Reads the settings from this folder. If they're missing or damaged, they're the ones a new
    /// player gets.
    pub fn load(folder: &Path) -> Self {
        let file = folder.join("settings.json");
        let (values, problem) = Values::read(&file);
        let latest = LatestSettings::default();
        latest.set(values.for_core());
        Self {
            file,
            values,
            latest,
            problem,
        }
    }

    /// Follows these settings, wherever they're changed.
    pub fn latest(&self) -> LatestSettings {
        self.latest.clone()
    }

    pub fn preset(&self) -> BuiltIn {
        self.values.preset
    }

    pub fn set_preset(&mut self, preset: BuiltIn) {
        self.values.preset = preset;
        self.change_feel();
    }

    pub fn levels(&self) -> Levels {
        self.values.levels
    }

    pub fn set_levels(&mut self, levels: Levels) {
        self.values.levels = levels;
        self.change_feel();
    }

    /// Has the control loop use what the player has just chosen, and remembers it.
    fn change_feel(&mut self) {
        self.latest.set(self.values.for_core());
        self.save();
    }

    /// Whether there's a tray icon, where that's possible, and closing the window leaves the app
    /// running there.
    pub fn keep_in_tray(&self) -> bool {
        self.values.keep_in_tray
    }

    pub fn set_keep_in_tray(&mut self, on: bool) {
        self.values.keep_in_tray = on;
        self.save();
    }

    pub fn record_a_drive(&self) -> bool {
        self.values.record_a_drive
    }

    pub fn set_record_a_drive(&mut self, on: bool) {
        self.values.record_a_drive = on;
        self.save();
    }

    /// What the player should know about how their choices are remembered, if anything.
    pub fn problem(&self) -> Option<String> {
        Some(match self.problem.as_ref()? {
            Problem::LostAll => {
                "Your settings couldn't be read, so you have Balanced with every level at \
                 Standard, and the app settings are back to how they started."
                    .into()
            }
            Problem::LostSome => "Some of your settings couldn't be read, so those are back to \
                 how they started."
                .into(),
            Problem::NotSaved(error) => {
                format!("Your choices won't be remembered when the app closes: {error}")
            }
        })
    }

    fn save(&mut self) {
        self.problem = self.write().err().map(Problem::NotSaved);
    }

    fn write(&self) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Replaced in one go, so that a crash can't leave half a file.
        let new = self.file.with_extension("json.new");
        fs::write(&new, format!("{:#}\n", self.values.json()))?;
        fs::rename(&new, &self.file)
    }
}
