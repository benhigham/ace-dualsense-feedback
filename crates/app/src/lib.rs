//! Everything around the core: telemetry sources and connections.

pub mod capture;
#[cfg(windows)]
pub mod live;
pub mod playback;
pub mod recording;
mod telemetry;
#[cfg(windows)]
mod windows;
