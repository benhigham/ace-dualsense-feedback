//! The app settings, which are remembered between runs, and the folder for all the player's files.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::message::TITLE;

/// Where the player's recordings, settings and log go: `%AppData%\ACE DualSense Feedback` on Windows.
/// It may not exist yet.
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

/// What the player has chosen, as it was last saved.
pub struct AppSettings {
    file: PathBuf,
    values: Values,
}

/// Any that the file doesn't have, such as one from an older version, are the default.
#[derive(Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Values {
    keep_in_tray: bool,
    record_a_drive: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            keep_in_tray: true,
            record_a_drive: false,
        }
    }
}

impl AppSettings {
    /// Reads the settings from this folder. If they're missing or damaged, they're the ones a new
    /// player gets.
    pub fn load(folder: &Path) -> Self {
        let file = folder.join("settings.json");
        let values = (fs::read(&file).ok())
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default();
        Self { file, values }
    }

    /// Whether there's a tray icon, where that's possible, and closing the window leaves the app
    /// running there.
    pub fn keep_in_tray(&self) -> bool {
        self.values.keep_in_tray
    }

    /// If this fails, the choice only lasts until the app closes.
    pub fn set_keep_in_tray(&mut self, on: bool) -> io::Result<()> {
        self.values.keep_in_tray = on;
        self.save()
    }

    pub fn record_a_drive(&self) -> bool {
        self.values.record_a_drive
    }

    /// If this fails, the choice only lasts until the app closes.
    pub fn set_record_a_drive(&mut self, on: bool) -> io::Result<()> {
        self.values.record_a_drive = on;
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Replaced in one go, so that a crash can't leave half a file.
        let new = self.file.with_extension("json.new");
        fs::write(&new, serde_json::to_vec_pretty(&self.values)?)?;
        fs::rename(&new, &self.file)
    }
}
