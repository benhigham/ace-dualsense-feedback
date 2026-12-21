//! The small window that shows the status.
//!
//! It only receives statuses, over a channel, so however slow it is, the telemetry never waits for
//! it. The tray gets them from the same place, through a `Remote`, without waiting for the window.

use std::mem;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui::{
    CentralPanel, Color32, Context, FontId, Frame, RichText, ScrollArea, Sense, TextStyle, Theme,
    Ui, ViewportBuilder, ViewportCommand, accesskit::Live, vec2,
};
use feedback_core::Status;

use crate::message::{BACKGROUND, BLUE, Message, TITLE};
#[cfg(windows)]
use crate::tray::Tray;

/// The size of the window's contents, before the display's scale. It's also the smallest size,
/// because the longest message only just fits.
pub const SIZE: [f32; 2] = [440.0, 140.0];

const REPORT_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

const QUIET_TEXT: Color32 = Color32::from_rgb(150, 157, 170);

/// Why the window closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    ByPlayer,
    /// Nothing is left to send a status, such as when a recording has finished.
    StatusesEnded,
}

/// Shows the window until the player quits or the statuses end. On Windows there's a tray icon too,
/// and closing the window only hides it. It has to run on the main thread, which some systems need
/// for windows.
pub fn run(statuses: Receiver<Status>) -> eframe::Result<Closed> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ace-dualsense-feedback")
            .with_inner_size(SIZE)
            .with_min_inner_size(SIZE),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let shared = Arc::new(Mutex::new(Shared::default()));
    eframe::run_native(
        TITLE,
        options,
        Box::new({
            let shared = shared.clone();
            |cc| {
                let window = StatusWindow::with_shared(&cc.egui_ctx, statuses, shared);
                #[cfg(windows)]
                let window = window.with_tray();
                Ok(Box::new(window))
            }
        }),
    )?;
    let ended = shared.lock().unwrap().ended;
    Ok(match ended {
        true => Closed::StatusesEnded,
        false => Closed::ByPlayer,
    })
}

/// Where the window finds the latest status, and what else it needs to know.
#[derive(Default)]
struct Shared {
    status: Status,
    ended: bool,
    /// Whether there's a tray icon to bring the window back with.
    has_tray_icon: bool,
    /// Whether the player has asked the tray to open the window, until it has opened.
    open: bool,
    quit: bool,
}

/// How the tray follows the status and tells the window what to do, from any thread. The status is
/// the latest one however long it is since the window drew.
#[derive(Clone)]
pub struct Remote {
    ctx: Context,
    shared: Arc<Mutex<Shared>>,
}

impl Remote {
    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status
    }

    /// Brings the window back, in front of any others.
    pub fn open(&self) {
        self.shared.lock().unwrap().open = true;
        self.ctx.request_repaint();
    }

    /// Ends the app, whether or not the window is hidden.
    pub fn quit(&self) {
        self.shared.lock().unwrap().quit = true;
        self.ctx.request_repaint();
    }

    /// Says whether there's a tray icon. Closing the window only hides it while there is.
    pub fn set_has_tray_icon(&self, there: bool) {
        self.shared.lock().unwrap().has_tray_icon = there;
    }
}

pub struct StatusWindow {
    remote: Remote,
    /// Kept only so that the icon goes when the window does.
    #[cfg(windows)]
    tray: Option<Tray>,
}

impl StatusWindow {
    /// A window that shows the latest of these statuses, and closes when they end.
    pub fn new(ctx: &Context, statuses: Receiver<Status>) -> Self {
        Self::with_shared(ctx, statuses, Arc::default())
    }

    fn with_shared(ctx: &Context, statuses: Receiver<Status>, shared: Arc<Mutex<Shared>>) -> Self {
        set_style(ctx);
        // Waking the window can mean waiting for it, so a thread of its own does that.
        thread::spawn({
            let (ctx, shared) = (ctx.clone(), shared.clone());
            move || {
                for status in statuses {
                    shared.lock().unwrap().status = status;
                    ctx.request_repaint();
                }
                shared.lock().unwrap().ended = true;
                ctx.request_repaint();
            }
        });
        Self {
            remote: Remote {
                ctx: ctx.clone(),
                shared,
            },
            #[cfg(windows)]
            tray: None,
        }
    }

    #[cfg(windows)]
    fn with_tray(mut self) -> Self {
        self.tray = Some(Tray::start(self.remote()));
        self
    }

    pub fn remote(&self) -> Remote {
        self.remote.clone()
    }
}

impl eframe::App for StatusWindow {
    /// Unlike `ui`, this also runs while the window is hidden.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let mut shared = self.remote.shared.lock().unwrap();
        if shared.ended || shared.quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if shared.has_tray_icon && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else if mem::take(&mut shared.open) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let message = Message::from(self.remote.status());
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

impl Message {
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
