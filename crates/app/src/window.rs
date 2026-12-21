//! The small window that shows the status.
//!
//! It only receives statuses, over a channel, so however slow it is, the telemetry never waits for
//! it.

use std::borrow::Cow;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui::{
    CentralPanel, Color32, Context, FontId, Frame, RichText, ScrollArea, Sense, TextStyle, Theme,
    Ui, ViewportBuilder, ViewportCommand, accesskit::Live, vec2,
};
use feedback_core::{State, Status, Version};

const TITLE: &str = "ACE DualSense Feedback";

/// The size of the window's contents, before the display's scale. It's also the smallest size,
/// because the longest message only just fits.
pub const SIZE: [f32; 2] = [440.0, 140.0];

const REPORT_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

const BACKGROUND: Color32 = Color32::from_rgb(20, 22, 27);
const QUIET_TEXT: Color32 = Color32::from_rgb(150, 157, 170);
const GREY: Color32 = Color32::from_rgb(130, 138, 152);
const BLUE: Color32 = Color32::from_rgb(110, 168, 254);
const GREEN: Color32 = Color32::from_rgb(80, 200, 120);
const AMBER: Color32 = Color32::from_rgb(240, 180, 60);
const RED: Color32 = Color32::from_rgb(240, 90, 80);

/// Why the window closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    ByPlayer,
    /// Nothing is left to send a status, such as when a recording has finished.
    StatusesEnded,
}

/// Shows the window until the player closes it or the statuses end. It has to run on the main
/// thread, which some systems need for windows.
pub fn run(statuses: Receiver<Status>) -> eframe::Result<Closed> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ace-dualsense-feedback")
            .with_inner_size(SIZE)
            .with_min_inner_size(SIZE),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let latest = Arc::new(Mutex::new(Slot::default()));
    eframe::run_native(
        TITLE,
        options,
        Box::new({
            let latest = latest.clone();
            |cc| {
                Ok(Box::new(StatusWindow::with_slot(
                    &cc.egui_ctx,
                    statuses,
                    latest,
                )))
            }
        }),
    )?;
    let ended = latest.lock().unwrap().ended;
    Ok(match ended {
        true => Closed::StatusesEnded,
        false => Closed::ByPlayer,
    })
}

/// Where the window finds the latest status.
#[derive(Default)]
struct Slot {
    status: Status,
    ended: bool,
}

pub struct StatusWindow {
    latest: Arc<Mutex<Slot>>,
}

impl StatusWindow {
    /// A window that shows the latest of these statuses, and closes when they end.
    pub fn new(ctx: &Context, statuses: Receiver<Status>) -> Self {
        Self::with_slot(ctx, statuses, Arc::default())
    }

    fn with_slot(ctx: &Context, statuses: Receiver<Status>, latest: Arc<Mutex<Slot>>) -> Self {
        set_style(ctx);
        // Waking the window can mean waiting for it, so a thread of its own does that.
        thread::spawn({
            let (ctx, latest) = (ctx.clone(), latest.clone());
            move || {
                for status in statuses {
                    latest.lock().unwrap().status = status;
                    ctx.request_repaint();
                }
                latest.lock().unwrap().ended = true;
                ctx.request_repaint();
            }
        });
        Self { latest }
    }
}

impl eframe::App for StatusWindow {
    /// Unlike `ui`, this also runs while the window is hidden.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.latest.lock().unwrap().ended {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let message = Message::from(self.latest.lock().unwrap().status);
        CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND).inner_margin(14))
            .show(ui, |ui| {
                // Everything fits, unless the player zooms in with Ctrl and +.
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| message.show(ui));
            });
    }
}

/// What the window says about a status.
enum Message {
    Waiting,
    Ready,
    ReadyUntested(Version),
    Driving,
    DrivingUntested(Version),
    Unrecognised,
}

impl From<Status> for Message {
    fn from(status: Status) -> Self {
        match (status.state, status.untested_version) {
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
    fn headline(&self) -> &'static str {
        match self {
            Self::Waiting => "Waiting for ACE",
            Self::Ready | Self::ReadyUntested(_) => "Ready",
            Self::Driving => "Driving",
            Self::DrivingUntested(_) => "Driving (new ACE version)",
            Self::Unrecognised => "This version of ACE isn't supported yet",
        }
    }

    fn detail(&self) -> Cow<'static, str> {
        match self {
            Self::Waiting => "Start Assetto Corsa EVO and this app will connect by itself.".into(),
            Self::Ready => "ACE is running. Its driving data starts once you're on track.".into(),
            Self::Driving => "Reading the car's driving data from ACE.".into(),
            Self::ReadyUntested(version) | Self::DrivingUntested(version) => format!(
                "This app hasn't been tested with ACE {version}. Everything still runs. \
                 If something seems wrong, tell us."
            )
            .into(),
            Self::Unrecognised => "ACE's driving data isn't what this app expects, probably because \
                 of an ACE update. The app does nothing until ACE restarts. Check for a new version \
                 of this app."
                .into(),
        }
    }

    /// It only adds to the headline, for players who can see it.
    fn colour(&self) -> Color32 {
        match self {
            Self::Waiting => GREY,
            Self::Ready => BLUE,
            Self::Driving => GREEN,
            Self::ReadyUntested(_) | Self::DrivingUntested(_) => AMBER,
            Self::Unrecognised => RED,
        }
    }

    /// Whether something may be wrong, so the player might want to report it.
    fn needs_attention(&self) -> bool {
        match self {
            Self::Waiting | Self::Ready | Self::Driving => false,
            Self::ReadyUntested(_) | Self::DrivingUntested(_) | Self::Unrecognised => true,
        }
    }

    fn show(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, self.colour());
            let headline = ui.label(
                RichText::new(self.headline())
                    .color(Color32::WHITE)
                    .strong(),
            );
            // Screen readers announce it when it changes, without the player having to look for it.
            ui.ctx()
                .accesskit_node_builder(headline.id, |node| node.set_live(Live::Polite));
        });
        let needs_attention = self.needs_attention();
        let colour = match needs_attention {
            true => self.colour(),
            false => QUIET_TEXT,
        };
        ui.label(RichText::new(self.detail()).color(colour).size(12.5));
        if needs_attention {
            let link = ui.hyperlink_to("Report a problem", REPORT_URL);
            if link.gained_focus() {
                link.scroll_to_me(None);
            }
        }
    }
}

fn set_style(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.visuals.hyperlink_color = BLUE;
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 7.0);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
    });
}
