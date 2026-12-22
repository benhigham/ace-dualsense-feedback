//! What the app says about a status, wherever it says it.

use std::borrow::Cow;

use eframe::egui::Color32;
use feedback_core::{State, Version};

use crate::status::AppStatus;

pub const TITLE: &str = "ACE DualSense Feedback";

/// What to do when there's no controller.
pub const CONNECT_IT: &str = "Connect your DualSense via USB. If it's already connected, close DSX \
     or similar apps, which can hide it.";

pub const BACKGROUND: Color32 = Color32::from_rgb(20, 22, 27);
const GREY: Color32 = Color32::from_rgb(130, 138, 152);
pub const BLUE: Color32 = Color32::from_rgb(110, 168, 254);
const GREEN: Color32 = Color32::from_rgb(80, 200, 120);
pub const AMBER: Color32 = Color32::from_rgb(240, 180, 60);
const RED: Color32 = Color32::from_rgb(240, 90, 80);

/// One of the things the app can say about a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    ControllerNotFound,
    Waiting,
    Ready,
    ReadyUntested(Version),
    Driving,
    DrivingUntested(Version),
    Unrecognised,
}

impl From<AppStatus> for Message {
    fn from(app: AppStatus) -> Self {
        let status = app.core;
        match (status.state, status.untested_version) {
            _ if !app.controller_found => Self::ControllerNotFound,
            _ if status.unrecognised.is_some() => Self::Unrecognised,
            _ if !status.ace_running => Self::Waiting,
            (State::Idle, None) => Self::Ready,
            (State::Idle, Some(version)) => Self::ReadyUntested(version),
            (State::Driving | State::Resuming, None) => Self::Driving,
            (State::Driving | State::Resuming, Some(version)) => Self::DrivingUntested(version),
        }
    }
}

impl Message {
    pub fn headline(&self) -> &'static str {
        match self {
            Self::ControllerNotFound => "Controller not found",
            Self::Waiting => "Waiting for ACE",
            Self::Ready | Self::ReadyUntested(_) => "Ready",
            Self::Driving => "Driving",
            Self::DrivingUntested(_) => "Driving (new ACE version)",
            Self::Unrecognised => "This version of ACE isn't supported yet",
        }
    }

    pub fn detail(&self) -> Cow<'static, str> {
        match self {
            Self::ControllerNotFound => CONNECT_IT.into(),
            Self::Waiting => "Start Assetto Corsa EVO and this app will connect by itself.".into(),
            Self::Ready => "ACE is running. Its driving data starts once you're on track.".into(),
            Self::Driving => "Reading the car's driving data from ACE.".into(),
            Self::ReadyUntested(version) | Self::DrivingUntested(version) => format!(
                "This app hasn't been tested with ACE {version}. Everything still runs. \
                 If something seems wrong, tell us."
            )
            .into(),
            Self::Unrecognised => "ACE's driving data isn't what this app expects, probably \
                 because of an ACE update. The app does nothing until ACE restarts. Check for a \
                 new version of this app."
                .into(),
        }
    }

    /// It only adds to the headline, for players who can see it.
    pub fn colour(&self) -> Color32 {
        match self {
            Self::Waiting => GREY,
            Self::Ready => BLUE,
            Self::Driving => GREEN,
            Self::ControllerNotFound | Self::ReadyUntested(_) | Self::DrivingUntested(_) => AMBER,
            Self::Unrecognised => RED,
        }
    }

    /// Whether something may be wrong that the player might want to report.
    pub fn needs_attention(&self) -> bool {
        match self {
            Self::ControllerNotFound | Self::Waiting | Self::Ready | Self::Driving => false,
            Self::ReadyUntested(_) | Self::DrivingUntested(_) | Self::Unrecognised => true,
        }
    }
}
