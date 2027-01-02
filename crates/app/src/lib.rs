//! Everything around the core: telemetry sources and connections.

pub mod capture;
pub mod connection;
pub mod controller;
pub mod dualsense;
mod fields;
pub mod levels;
#[cfg(windows)]
pub mod live;
pub mod log;
mod message;
pub mod playback;
pub mod player_settings;
pub mod presets;
pub mod recorder;
pub mod recording;
pub mod status;
mod telemetry;
pub mod test_controller;
pub mod tray;
pub mod usb;
pub mod watchdog;
pub mod window;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{
    OnlyCopy, PcChange, before_terminal_ends_app, on_pc_change, print_in_terminal, show_message,
};
