//! The small window that shows the status, the preset and the gains, and a page of app settings,
//! which can also record a drive for a bug report.
//!
//! It receives statuses over a channel, and the recorder does its work on other threads, so however
//! slow the window is, the telemetry never waits for it. The tray gets the statuses from the same
//! place, through a `Remote`, without waiting for the window. Opening the app again uses one too.

use std::mem;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui::{
    Align, CentralPanel, Color32, ComboBox, Context, DragValue, FontId, Frame, Layout, Response,
    RichText, ScrollArea, Sense, Sides, Slider, TextStyle, Theme, Ui, ViewportBuilder,
    ViewportCommand, accesskit::Live, vec2,
};
use feedback_core::Gains;

use crate::app_settings::AppSettings;
use crate::log::Log;
use crate::message::{AMBER, BACKGROUND, BLUE, Message, TITLE};
use crate::presets::BuiltIn;
use crate::recorder::Recorder;
use crate::status::AppStatus;
#[cfg(windows)]
use crate::tray::Tray;

/// The size of the window's contents, before the display's scale. It's also the smallest size,
/// because the longest message only just fits.
pub const SIZE: [f32; 2] = [440.0, 370.0];

const REPORT_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

const QUIET_TEXT: Color32 = Color32::from_rgb(150, 157, 170);

/// The room for what a control is for, for its number, and for the least of a slider.
const NAME_WIDTH: f32 = 130.0;
const NUMBER_WIDTH: f32 = 56.0;
const MIN_SLIDER_WIDTH: f32 = 60.0;

/// Why the window closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    ByPlayer,
    /// Nothing is left to send a status, such as when a recording has finished.
    StatusesEnded,
}

/// Shows the window until the player quits or the statuses end. On Windows there's a tray icon too,
/// and closing the window only hides it, unless the player has turned those off. Problems with the
/// icon go in the log. `on_open` gets what controls the window once it's there. This has to run on
/// the main thread, which some systems need for windows.
pub fn run(
    statuses: Receiver<AppStatus>,
    recorder: Recorder,
    settings: AppSettings,
    log: Log,
    on_open: impl FnOnce(Remote),
) -> eframe::Result<Closed> {
    #[cfg(not(windows))]
    let _ = log;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ace-dualsense-feedback")
            .with_inner_size(SIZE)
            .with_min_inner_size(SIZE),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let shared = Shared::new(settings);
    eframe::run_native(
        TITLE,
        options,
        Box::new({
            let shared = shared.clone();
            |cc| {
                let window = StatusWindow::with_shared(&cc.egui_ctx, statuses, recorder, shared);
                on_open(window.remote());
                #[cfg(windows)]
                let window = window.with_tray(log);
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
struct Shared {
    /// The tray can change these too.
    settings: AppSettings,
    status: AppStatus,
    ended: bool,
    tray_icon: TrayIconState,
    /// Whether the player has asked for the window, from the tray or by opening the app again. It
    /// lasts until the window has opened.
    open: bool,
    /// Whether the player has quit, from the tray or by closing the window when that doesn't just
    /// hide it.
    quit: bool,
    note: Note,
}

impl Shared {
    fn new(settings: AppSettings) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            settings,
            status: AppStatus::default(),
            ended: false,
            tray_icon: TrayIconState::default(),
            open: false,
            quit: false,
            note: Note::default(),
        }))
    }
}

/// Whether there's a tray icon to bring the window back with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayIconState {
    /// There can't be one, such as on Linux or while the taskbar isn't there.
    #[default]
    Unavailable,
    /// There could be, but the player doesn't want one.
    Off,
    Shown,
}

/// What the app settings say about recording, under its controls.
#[derive(Default)]
enum Note {
    /// What it's for.
    #[default]
    Explanation,
    Saving,
    Saved(String),
    Problem(String),
}

impl Note {
    fn text(&self) -> &str {
        match self {
            Self::Explanation => {
                "While it's on, this keeps the last 2 minutes of driving data, so you can save it \
                 for a bug report. Your name and car IDs are left out."
            }
            Self::Saving => "Saving…",
            Self::Saved(text) | Self::Problem(text) => text,
        }
    }

    fn colour(&self) -> Color32 {
        match self {
            Self::Problem(_) => AMBER,
            _ => QUIET_TEXT,
        }
    }
}

/// How the tray and a second copy of the app reach the window, from any thread. The status is
/// the latest one however long it is since the window drew.
#[derive(Clone)]
pub struct Remote {
    ctx: Context,
    shared: Arc<Mutex<Shared>>,
}

impl Remote {
    pub fn status(&self) -> AppStatus {
        self.shared.lock().unwrap().status
    }

    /// Brings the window back, in front of any others. Returns false if it can't, because the app
    /// is ending.
    pub fn open(&self) -> bool {
        let mut shared = self.shared.lock().unwrap();
        if shared.ended || shared.quit {
            return false;
        }
        shared.open = true;
        drop(shared);
        self.ctx.request_repaint();
        true
    }

    /// Ends the app, whether or not the window is hidden.
    pub fn quit(&self) {
        self.shared.lock().unwrap().quit = true;
        self.ctx.request_repaint();
    }

    /// Whether the player wants a tray icon.
    pub fn wants_tray_icon(&self) -> bool {
        self.shared.lock().unwrap().settings.keep_in_tray()
    }

    pub fn preset(&self) -> BuiltIn {
        self.shared.lock().unwrap().settings.preset()
    }

    /// Changes the preset at once, whether or not the window is hidden, and has the window show it.
    pub fn choose_preset(&self, preset: BuiltIn) {
        self.shared.lock().unwrap().settings.set_preset(preset);
        self.ctx.request_repaint();
    }

    /// Says whether there's a tray icon. Closing the window can only hide it while there is.
    pub fn set_tray_icon(&self, icon: TrayIconState) {
        let mut shared = self.shared.lock().unwrap();
        let changed = mem::replace(&mut shared.tray_icon, icon) != icon;
        let closing = shared.ended || shared.quit;
        drop(shared);
        // The app settings depend on it. The icon also goes as the window closes, which waits for
        // that, so it mustn't be woken then.
        if changed && !closing {
            self.ctx.request_repaint();
        }
    }
}

/// What's under the status.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Main,
    AppSettings,
}

pub struct StatusWindow {
    remote: Remote,
    recorder: Recorder,
    page: Page,
    /// Kept only so that the icon goes when the window does.
    #[cfg(windows)]
    tray: Option<Tray>,
}

impl StatusWindow {
    /// A window that shows the latest of these statuses, and closes when they end. The recorder
    /// starts as the settings say.
    pub fn new(
        ctx: &Context,
        statuses: Receiver<AppStatus>,
        recorder: Recorder,
        settings: AppSettings,
    ) -> Self {
        Self::with_shared(ctx, statuses, recorder, Shared::new(settings))
    }

    fn with_shared(
        ctx: &Context,
        statuses: Receiver<AppStatus>,
        recorder: Recorder,
        shared: Arc<Mutex<Shared>>,
    ) -> Self {
        set_style(ctx);
        recorder.set_on(shared.lock().unwrap().settings.record_a_drive());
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
            recorder,
            page: Page::default(),
            #[cfg(windows)]
            tray: None,
        }
    }

    #[cfg(windows)]
    fn with_tray(mut self, log: Log) -> Self {
        self.tray = Some(Tray::start(self.remote(), log));
        self
    }

    pub fn remote(&self) -> Remote {
        self.remote.clone()
    }

    fn show_status(&mut self, ui: &mut Ui) {
        let message = Message::from(self.remote.status());
        // The button keeps its place, so the text wraps if the player zooms in.
        Sides::new().shrink_left().wrap().show(
            ui,
            |ui| message.show_headline(ui),
            |ui| self.show_page_button(ui),
        );
        message.show_detail(ui);
    }

    /// Opens the app settings, or goes back. It's the same button to egui, so the keyboard stays on
    /// it.
    fn show_page_button(&mut self, ui: &mut Ui) {
        let button = match self.page {
            Page::Main => {
                let name = "App settings";
                let gear = ui.button("⚙").on_hover_text(name);
                // Otherwise, screen readers would only have the symbol.
                ui.ctx()
                    .accesskit_node_builder(gear.id, |node| node.set_label(name));
                gear
            }
            Page::AppSettings => ui.button("Done"),
        };
        if button.clicked() {
            self.page = match self.page {
                Page::Main => Page::AppSettings,
                Page::AppSettings => Page::Main,
            };
        }
        keep_in_view(&button);
    }

    fn show_preset(&self, ui: &mut Ui) {
        let in_use = self.remote.preset();
        let mut from_keyboard = false;
        show_named(ui, "Preset", ui.spacing().combo_width, |ui, label, _| {
            let picker = ComboBox::from_id_salt("preset").selected_text(in_use.name());
            let picker = picker.show_ui(ui, |ui| {
                for preset in BuiltIn::ALL {
                    let option = ui.selectable_label(preset == in_use, preset.name());
                    if option.clicked() {
                        self.remote.choose_preset(preset);
                        from_keyboard = option.has_focus();
                        // Only a click with the mouse would close it by itself.
                        ui.close();
                    }
                }
            });
            let picker = picker.response.labelled_by(label.id);
            if from_keyboard {
                picker.request_focus();
            }
            keep_in_view(&picker);
        });
    }

    fn show_gains(&self, ui: &mut Ui) {
        let before = self.remote.shared.lock().unwrap().settings.gains();
        let mut gains = before;
        show_gain(ui, "Brake resistance", &mut gains.brake_resistance);
        show_gain(ui, "Throttle resistance", &mut gains.throttle_resistance);
        show_gain(ui, "Trigger effects", &mut gains.trigger_effects);
        let settings = &mut self.remote.shared.lock().unwrap().settings;
        if gains != before {
            settings.set_gains(gains);
        }
        if !ui.input(|input| input.pointer.any_down()) {
            settings.save_gains();
        }
    }

    /// Says what went wrong with remembering the player's choices, if anything.
    fn show_problem(&self, ui: &mut Ui) {
        let problem = self.remote.shared.lock().unwrap().settings.problem();
        if let Some(problem) = problem {
            show_note(ui, &problem, AMBER);
        }
    }

    fn show_app_settings(&mut self, ui: &mut Ui) {
        let (tray_icon, mut on) = {
            let shared = self.remote.shared.lock().unwrap();
            (shared.tray_icon, shared.settings.keep_in_tray())
        };
        // It couldn't do anything then.
        if tray_icon != TrayIconState::Unavailable {
            show_heading(ui, "Window");
            let switch = ui.checkbox(&mut on, "Keep running in the tray when I close the window");
            if switch.changed() {
                let mut shared = self.remote.shared.lock().unwrap();
                shared.settings.set_keep_in_tray(on);
            }
            keep_in_view(&switch);
        }
        show_heading(ui, "Reporting a problem");
        self.show_recording(ui);
    }

    fn show_recording(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut on = self.recorder.is_on();
            let switch = ui.checkbox(&mut on, "Record a drive");
            if switch.changed() {
                self.set_recording(on);
            }
            keep_in_view(&switch);
            let save = ui.button("Save recording");
            if save.clicked() {
                self.save_recording();
            }
            keep_in_view(&save);
        });
        let shared = self.remote.shared.lock().unwrap();
        let note = &shared.note;
        show_note(ui, note.text(), note.colour());
    }

    fn set_recording(&mut self, on: bool) {
        self.recorder.set_on(on);
        let mut shared = self.remote.shared.lock().unwrap();
        shared.settings.set_record_a_drive(on);
        if !matches!(shared.note, Note::Saving) {
            shared.note = Note::default();
        }
    }

    fn save_recording(&self) {
        let mut shared = self.remote.shared.lock().unwrap();
        if matches!(shared.note, Note::Saving) {
            return;
        }
        shared.note = Note::Saving;
        let Remote { ctx, shared } = self.remote();
        self.recorder.save(move |result| {
            shared.lock().unwrap().note = match result {
                Ok(path) => Note::Saved(format!("Saved to {}", path.display())),
                Err(reason) => Note::Problem(reason.to_string()),
            };
            ctx.request_repaint();
        });
    }
}

fn show_heading(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).color(Color32::WHITE).strong())
}

/// Shows a control after its name. `show` gets the name, and how much room there is. If the player has
/// zoomed in so far that there's less than `least`, the name has its own line.
fn show_named(ui: &mut Ui, name: &str, least: f32, show: impl FnOnce(&mut Ui, &Response, f32)) {
    let whole_line = ui.available_width();
    let beside_name = whole_line - NAME_WIDTH - ui.spacing().item_spacing.x;
    if beside_name < least {
        let label = ui.label(name);
        ui.horizontal(|ui| show(ui, &label, whole_line));
        return;
    }
    ui.horizontal(|ui| {
        let size = vec2(NAME_WIDTH, ui.spacing().interact_size.y);
        let layout = Layout::left_to_right(Align::Center);
        let name = ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_width(NAME_WIDTH);
            ui.label(name)
        });
        show(ui, &name.inner, beside_name);
    });
}

/// Shows a slider for a gain, and a number that can be typed over.
fn show_gain(ui: &mut Ui, name: &str, gain: &mut u8) {
    let beside_slider = NUMBER_WIDTH + ui.spacing().item_spacing.x;
    show_named(
        ui,
        name,
        beside_slider + MIN_SLIDER_WIDTH,
        |ui, label, room| {
            ui.spacing_mut().slider_width = room - beside_slider;
            let range = 0..=Gains::MAX;
            let slider = ui.add(Slider::new(gain, range.clone()).show_value(false));
            keep_in_view(&slider.labelled_by(label.id));
            let number = DragValue::new(gain)
                .range(range)
                .speed(1.0)
                .suffix("%")
                // The triggers shouldn't follow a number that's only half typed.
                .update_while_editing(false)
                .custom_parser(parse_percent);
            let number = ui.add_sized([NUMBER_WIDTH, ui.spacing().interact_size.y], number);
            keep_in_view(&number.labelled_by(label.id));
        },
    );
}

/// The nearest whole percentage. Players may type the % too.
fn parse_percent(text: &str) -> Option<f64> {
    let number: f64 = text.trim().trim_end_matches('%').trim_end().parse().ok()?;
    number.is_finite().then(|| number.round())
}

/// Shows small text that screen readers announce when it appears or changes.
fn show_note(ui: &mut Ui, text: &str, colour: Color32) {
    let label = ui.label(RichText::new(text).color(colour).size(12.5));
    ui.ctx()
        .accesskit_node_builder(label.id, |node| node.set_live(Live::Polite));
}

/// Scrolls to a control when the keyboard reaches it.
fn keep_in_view(control: &Response) {
    if control.gained_focus() {
        control.scroll_to_me(None);
    }
}

impl eframe::App for StatusWindow {
    /// Unlike `ui`, this also runs while the window is hidden.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        let mut shared = self.remote.shared.lock().unwrap();
        if shared.ended || shared.quit {
            if !close_requested {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else if close_requested {
            if shared.settings.keep_in_tray() && shared.tray_icon == TrayIconState::Shown {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                shared.quit = true;
            }
        } else if mem::take(&mut shared.open) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND).inner_margin(14))
            .show(ui, |ui| {
                // Everything fits, unless the player zooms in with Ctrl and +.
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| {
                        self.show_status(ui);
                        ui.separator();
                        match self.page {
                            Page::Main => {
                                self.show_preset(ui);
                                self.show_gains(ui);
                            }
                            Page::AppSettings => self.show_app_settings(ui),
                        }
                        self.show_problem(ui);
                    });
            });
    }
}

impl Message {
    fn show_headline(&self, ui: &mut Ui) {
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, self.colour());
        let headline = show_heading(ui, self.headline());
        // Screen readers announce it when it changes, without the player having to look for it.
        ui.ctx()
            .accesskit_node_builder(headline.id, |node| node.set_live(Live::Polite));
    }

    fn show_detail(&self, ui: &mut Ui) {
        let needs_attention = self.needs_attention();
        let colour = match needs_attention {
            true => self.colour(),
            false => QUIET_TEXT,
        };
        ui.label(RichText::new(self.detail()).color(colour).size(12.5));
        if needs_attention {
            keep_in_view(&ui.hyperlink_to("Report a problem", REPORT_URL));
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
