//! Everything around the core: telemetry sources and connections.

pub mod app_settings;
pub mod capture;
#[cfg(windows)]
pub mod live;
mod message;
pub mod playback;
pub mod recorder;
pub mod recording;
mod telemetry;
pub mod tray;
pub mod window;
#[cfg(windows)]
mod windows;
