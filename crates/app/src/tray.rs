//! The tray icon, which shows the status whether or not the window is hidden.

use crate::message::{BACKGROUND, Message, TITLE};
use crate::status::AppStatus;

#[cfg(windows)]
mod icon;
#[cfg(windows)]
pub use icon::Tray;

/// The icon's width and height in pixels. Windows draws it at 16 on most displays, and at up to 32
/// on the sharpest.
pub const ICON_SIZE: u32 = 32;

/// How many samples across and down each pixel, to smooth the edges.
const SAMPLES: u32 = 4;

/// What the tray shows for a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look(Message);

impl From<AppStatus> for Look {
    fn from(status: AppStatus) -> Self {
        Self(status.into())
    }
}

impl Look {
    /// The status in words. The window has room to explain a new version, but here
    /// it has to be in the headline.
    pub fn words(&self) -> &'static str {
        match self.0 {
            Message::ReadyUntested(_) => "Ready (new ACE version)",
            message => message.headline(),
        }
    }

    pub fn tooltip(&self) -> String {
        format!("{TITLE}: {}", self.words())
    }

    /// The icon, as rows of red, green, blue and alpha. Each kind of status has its own symbol, so
    /// that nobody has to tell the colours apart.
    pub fn icon(&self) -> Vec<u8> {
        let symbol = match self.0 {
            Message::ControllerNotFound => question_mark,
            Message::Waiting => ring,
            Message::Ready => disc,
            Message::Driving => play,
            Message::ReadyUntested(_) | Message::DrivingUntested(_) => exclamation_mark,
            Message::Unrecognised => cross,
        };
        let pixels = (0..ICON_SIZE).flat_map(|y| (0..ICON_SIZE).map(move |x| (x, y)));
        pixels
            .flat_map(|(x, y)| {
                let badge = coverage(x, y, badge);
                let symbol = BACKGROUND.lerp_to_gamma(self.0.colour(), coverage(x, y, symbol));
                [symbol.r(), symbol.g(), symbol.b(), (badge * 255.0) as u8]
            })
            .collect()
    }
}

/// How much of a pixel is inside a shape. Shapes are drawn around the middle of the icon, and reach
/// from -1 to 1.
fn coverage(x: u32, y: u32, shape: fn(f32, f32) -> bool) -> f32 {
    let scale = |at, sample| {
        let at = at as f32 + (sample as f32 + 0.5) / SAMPLES as f32;
        at / ICON_SIZE as f32 * 2.0 - 1.0
    };
    let samples = (0..SAMPLES * SAMPLES).map(|i| (scale(x, i % SAMPLES), scale(y, i / SAMPLES)));
    let inside = samples.filter(|&(x, y)| shape(x, y)).count();
    inside as f32 / (SAMPLES * SAMPLES) as f32
}

/// Behind every symbol, so that they're as clear on a light taskbar as on a dark one.
fn badge(x: f32, y: f32) -> bool {
    let corner = |at: f32| (at.abs() - 0.6).max(0.0);
    corner(x).hypot(corner(y)) <= 0.4
}

fn ring(x: f32, y: f32) -> bool {
    (0.38..=0.66).contains(&x.hypot(y))
}

fn disc(x: f32, y: f32) -> bool {
    x.hypot(y) <= 0.5
}

/// A triangle pointing right.
fn play(x: f32, y: f32) -> bool {
    x >= -0.45 && y.abs() <= (0.7 - x) * 0.6
}

fn exclamation_mark(x: f32, y: f32) -> bool {
    x.abs() <= 0.16 && ((-0.72..=0.2).contains(&y) || (0.42..=0.74).contains(&y))
}

fn question_mark(x: f32, y: f32) -> bool {
    let from_middle = x.hypot(y + 0.28);
    let hook = (0.2..=0.48).contains(&from_middle) && (x >= 0.0 || y <= -0.28);
    let stem = x.abs() <= 0.14 && (0.0..=0.28).contains(&y);
    let dot = x.abs() <= 0.16 && (0.46..=0.76).contains(&y);
    hook || stem || dot
}

fn cross(x: f32, y: f32) -> bool {
    x.abs().max(y.abs()) <= 0.62 && (x.abs() - y.abs()).abs() <= 0.24
}
