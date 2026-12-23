//! The window, driven by egui's test tool. Its statuses come from playing made-up recordings.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::player_settings::{LatestSettings, PlayerSettings};
use ace_dualsense_feedback::presets::BuiltIn;
use ace_dualsense_feedback::recorder::Recorder;
use ace_dualsense_feedback::status::AppStatus;
use ace_dualsense_feedback::window::{self, Remote, StatusWindow, TrayIconState};
use eframe::egui::accesskit::{Action, Live, Role, Toggled};
use eframe::egui::{
    Key, Modifiers, OutputCommand, Rect, ViewportCommand, ViewportEvent, ViewportId,
};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};

use feedback_core::{Gains, Settings};
use serde_json::{Value, json};

use crate::made_up::MadeUp;
use crate::play_all;
use crate::recorder::{empty_folder, frames, record};

struct Window {
    harness: Harness<'static, StatusWindow>,
    statuses: Option<Sender<AppStatus>>,
    /// What the tray has, to tell the window what to do.
    remote: Remote,
    recorder: Recorder,
    /// What the control loop follows.
    latest: LatestSettings,
}

impl Window {
    /// Nothing is written to this folder, because only tests that use `open_in` record.
    fn open(scale: f32) -> Self {
        Self::open_in(Path::new("not used"), scale)
    }

    /// Opens the window as the app would with its files in this folder.
    fn open_in(folder: &Path, scale: f32) -> Self {
        let recorder = Recorder::new(folder.to_owned());
        let settings = PlayerSettings::load(folder);
        let latest = settings.latest();
        let (statuses, receiver) = mpsc::channel();
        let mut remote = None;
        let harness = Harness::builder()
            .with_size(window::SIZE)
            .with_pixels_per_point(scale)
            .build_eframe(|cc| {
                let window = StatusWindow::new(&cc.egui_ctx, receiver, recorder.clone(), settings);
                remote = Some(window.remote());
                window
            });
        Self {
            harness,
            statuses: Some(statuses),
            remote: remote.unwrap(),
            recorder,
            latest,
        }
    }

    /// Sends a status, and waits until the window shows this headline.
    fn show(&mut self, status: AppStatus, headline: &str) {
        self.statuses.as_ref().unwrap().send(status).unwrap();
        self.wait_for(headline, |harness| {
            harness.query_by_label(headline).is_some()
        });
        self.harness.run();
    }

    /// What the window asked the system to do with it in the last step.
    fn commands(harness: &Harness<StatusWindow>) -> Vec<ViewportCommand> {
        harness.output().viewport_output[&ViewportId::ROOT]
            .commands
            .clone()
    }

    fn is_closing(harness: &Harness<StatusWindow>) -> bool {
        Self::commands(harness).contains(&ViewportCommand::Close)
    }

    /// Clicks the window's close button, or presses Alt+F4. Returns what the window asked for. The
    /// app ends unless that includes `CancelClose`.
    fn close(&mut self) -> Vec<ViewportCommand> {
        let events = |window: &mut Self, events| {
            let viewports = &mut window.harness.input_mut().viewports;
            viewports.entry(ViewportId::ROOT).or_default().events = events;
        };
        events(self, vec![ViewportEvent::Close]);
        self.harness.step();
        events(self, vec![]);
        Self::commands(&self.harness)
    }

    fn nodes(&self) -> Vec<Node<'_>> {
        self.harness.root().children_recursive().collect()
    }

    /// The names of everything the player can use, in the order they're drawn.
    fn controls(&self) -> Vec<Option<String>> {
        self.nodes()
            .iter()
            .filter(|node| {
                let node = node.accesskit_node();
                let can = |action| node.data().supports_action(action);
                can(Action::Click) || can(Action::SetValue)
            })
            .map(text)
            .collect()
    }

    /// The link the window asked the browser to open in the last step, if any.
    fn opened(&self) -> Option<&str> {
        let commands = &self.harness.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            OutputCommand::OpenUrl(open) => Some(&*open.url),
            _ => None,
        })
    }

    fn is_ticked(&self, checkbox: &str) -> bool {
        let checkbox = self.harness.get_by_label(checkbox);
        checkbox.accesskit_node().toggled() == Some(Toggled::True)
    }

    /// The name of the control that the keyboard would use.
    fn focused(&self) -> Option<String> {
        text(&self.nodes().into_iter().find(Node::is_focused)?)
    }

    /// Presses Shift+Tab until the keyboard reaches this control.
    fn tab_back_to(&mut self, control: &str) {
        for _ in 0..10 {
            self.harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            self.harness.run();
            if self.focused().as_deref() == Some(control) {
                return;
            }
        }
        panic!("Shift+Tab never reached {control:?}");
    }

    fn press_enter(&mut self) {
        self.harness.key_down(Key::Enter);
        self.harness.step();
    }

    fn release_enter(&mut self) {
        self.harness.key_up(Key::Enter);
        self.harness.run();
    }

    fn wait_for_note(&mut self, note: &str) {
        self.wait_for(note, |harness| {
            harness.query_by_label_contains(note).is_some()
        });
    }

    fn click(&mut self, control: &str) {
        self.harness.get_by_label(control).click();
        self.harness.run();
    }

    /// What the control loop has at its next step.
    fn settings(&self) -> Settings {
        let mut settings = Settings::default();
        self.latest.update(&mut settings);
        settings
    }

    /// The preset that the picker shows.
    fn preset(&self) -> Option<String> {
        let picker = (self.harness).get_by_role_and_label(Role::ComboBox, PRESET);
        picker.accesskit_node().value()
    }

    fn choose_preset(&mut self, preset: &str) {
        let picker = (self.harness).get_by_role_and_label(Role::ComboBox, PRESET);
        picker.click();
        self.harness.run();
        self.click(preset);
    }

    /// The numbers beside the three gains, as the player sees them.
    fn gains(&self) -> [String; 3] {
        [BRAKE, THROTTLE, EFFECTS].map(|gain| self.gain(Role::SpinButton, gain).value().unwrap())
    }

    /// A gain's `Slider`, or the number beside it, which is a `SpinButton`.
    fn gain<'a>(&'a self, role: Role, gain: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(role, gain)
    }

    /// Clicks a gain's number and types over it, without leaving it.
    fn type_gain(&mut self, gain: &str, text: &str) {
        self.gain(Role::SpinButton, gain).click();
        self.harness.run();
        self.gain(Role::SpinButton, gain).type_text(text);
        self.harness.run();
    }

    /// Opens the window as `open_in` does, and then the app settings.
    fn open_settings_in(folder: &Path, scale: f32) -> Self {
        let mut window = Self::open_in(folder, scale);
        window.click(SETTINGS);
        window
    }

    /// The same, but with a tray icon.
    fn open_settings_with_tray_in(folder: &Path, scale: f32) -> Self {
        let mut window = Self::open_in(folder, scale);
        window.remote.set_tray_icon(TrayIconState::Shown);
        window.click(SETTINGS);
        window
    }

    fn wait_for(&mut self, what: &str, wanted: impl Fn(&Harness<StatusWindow>) -> bool) {
        let started = Instant::now();
        while !wanted(&self.harness) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "never saw {what:?}, only {:?}",
                self.harness.root()
            );
            thread::sleep(Duration::from_millis(1));
            self.harness.step();
        }
    }
}

/// What a screen reader reads for a node. For plain text, that's its value.
fn text(node: &Node) -> Option<String> {
    let node = node.accesskit_node();
    node.label().or_else(|| node.value())
}

/// The headline a new window shows for a status.
pub fn headline(status: AppStatus) -> String {
    let mut window = Window::open(1.0);
    window.statuses.take().unwrap().send(status).unwrap();
    // It closes only after the last status has reached it.
    window.wait_for("it closing", Window::is_closing);
    (window.nodes().iter())
        .find(|node| node.accesskit_node().live() == Live::Polite)
        .and_then(text)
        .unwrap()
}

const NOT_FOUND: &str = "Controller not found";
const WAITING: &str = "Waiting for ACE";
const READY: &str = "Ready";
const DRIVING: &str = "Driving";
const NEW_VERSION: &str = "Driving (new ACE version)";
const NOT_SUPPORTED: &str = "This version of ACE isn't supported yet";

const SETTINGS: &str = "App settings";
const PRESET: &str = "Preset";
const BRAKE: &str = "Brake resistance";
const THROTTLE: &str = "Throttle resistance";
const EFFECTS: &str = "Trigger effects";
/// The controls for how the feedback feels. Each gain has a slider and a number.
const FEEL: &[&str] = &[PRESET, BRAKE, BRAKE, THROTTLE, THROTTLE, EFFECTS, EFFECTS];
const DONE: &str = "Done";
const KEEP_IN_TRAY: &str = "Keep running in the tray when I close the window";
const RECORD: &str = "Record a drive";
const SAVE: &str = "Save recording";
const REPORT: &str = "Report a problem";
const REPORT_URL: &str = "https://github.com/benhigham/ace-dualsense-feedback/issues/new";

fn names(names: &[&str]) -> Vec<Option<String>> {
    names.iter().map(|name| Some((*name).to_owned())).collect()
}

/// The status at the end of a made-up recording.
pub fn status(recording: MadeUp, name: &str) -> AppStatus {
    let (changes, ..) = play_all(&recording.save(name));
    changes.last().unwrap().1.into()
}

/// The same status, but with no controller.
pub fn without_controller(status: AppStatus) -> AppStatus {
    AppStatus {
        controller_found: false,
        ..status
    }
}

pub fn drive(version: &str) -> MadeUp {
    MadeUp::new()
        .versions(0, "1.0", version)
        .status(1, 2)
        .counter_runs(6, 100)
}

/// Every status the window can show, with its headline. `test` keeps the files of tests that run at
/// the same time apart.
pub fn every_status(test: &str) -> [(AppStatus, &'static str); 6] {
    let status = |recording, name| status(recording, &format!("window-{test}-{name}"));
    [
        (
            without_controller(status(drive("0.10.1"), "not-found")),
            NOT_FOUND,
        ),
        (
            status(MadeUp::new().event(9, "game process exited"), "waiting"),
            WAITING,
        ),
        (status(drive("0.10.1").status(100, 3), "ready"), READY),
        (status(drive("0.10.1"), "driving"), DRIVING),
        (status(drive("0.11"), "new-version"), NEW_VERSION),
        (
            status(MadeUp::new().versions(0, "2.0", "0.12"), "not-supported"),
            NOT_SUPPORTED,
        ),
    ]
}

#[test]
fn shows_one_headline_for_each_status() {
    let mut window = Window::open(1.0);
    let every_status = every_status("headlines");
    for (status, headline) in every_status {
        window.show(status, headline);
        for (_, other) in every_status {
            assert_eq!(
                window.harness.query_by_label(other).is_some(),
                other == headline,
                "{other:?} with {headline:?}"
            );
        }
    }
}

#[test]
fn no_controller_replaces_every_other_status_and_says_what_to_do() {
    let mut window = Window::open(1.0);
    for (status, headline) in every_status("no-controller") {
        window.show(status, headline);
        window.show(without_controller(status), NOT_FOUND);
        let detail = "Connect your DualSense via USB. If it's already connected, close DSX or \
                      similar apps, which can hide it.";
        assert!(window.harness.query_by_label(detail).is_some());
        assert_eq!(window.controls(), names(&[&[SETTINGS], FEEL].concat()));
        window.show(status, headline);
    }
}

#[test]
fn resuming_counts_as_driving() {
    let resuming = |version, name| {
        let recording = MadeUp::new().versions(0, "1.0", version).status(1, 2);
        headline(status(recording, name))
    };
    assert_eq!(resuming("0.10.1", "window-resuming"), DRIVING);
    assert_eq!(resuming("0.11", "window-resuming-new"), NEW_VERSION);
}

#[test]
fn a_new_version_can_still_be_reported_while_paused() {
    let mut window = Window::open(1.0);
    window.show(
        status(drive("0.11").status(100, 3), "window-new-paused"),
        READY,
    );
    let expected = names(&[&[SETTINGS, REPORT], FEEL].concat());
    assert_eq!(window.controls(), expected);
    let note = window
        .harness
        .query_by_label_contains("hasn't been tested with ACE 0.11");
    assert!(note.is_some());

    let exited = drive("0.11").event(100, "game process exited");
    window.show(status(exited, "window-new-exited"), WAITING);
    assert_eq!(window.controls(), names(&[&[SETTINGS], FEEL].concat()));
}

#[test]
fn the_gear_opens_the_app_settings_and_done_goes_back() {
    let mut window = Window::open(1.0);
    for (status, headline) in every_status("settings") {
        window.show(status, headline);
        assert!(window.harness.query_by_label(RECORD).is_none());
        window.click(SETTINGS);
        assert!(window.harness.query_by_label(headline).is_some());
        assert!(window.harness.query_by_label(RECORD).is_some());
        assert!(window.harness.query_by_label(SETTINGS).is_none());
        window.click(DONE);
        assert!(window.harness.query_by_label(headline).is_some());
        assert!(window.harness.query_by_label(RECORD).is_none());
    }
}

#[test]
fn the_status_changes_while_the_app_settings_are_open() {
    let mut window = Window::open(1.0);
    window.click(SETTINGS);
    for (status, headline) in every_status("settings-change") {
        window.show(status, headline);
        assert!(window.harness.query_by_label(DONE).is_some());
    }
}

#[test]
fn every_control_has_a_name_and_works_from_the_keyboard() {
    let folder = empty_folder("window-keyboard");
    for (status, headline) in every_status("keyboard") {
        let mut window = Window::open_in(&folder, 1.0);
        window.remote.set_tray_icon(TrayIconState::Shown);
        window.show(status, headline);
        let report = match headline {
            NEW_VERSION | NOT_SUPPORTED => &[REPORT][..],
            _ => &[],
        };
        let main = [&[SETTINGS], report, FEEL].concat();
        assert_eq!(window.controls(), names(&main), "with {headline:?}");
        for control in report.iter().rev().chain([&SETTINGS]) {
            window.tab_back_to(control);
            window.press_enter();
            if *control == REPORT {
                assert_eq!(window.opened(), Some(REPORT_URL), "with {headline:?}");
            }
            window.release_enter();
        }

        let after_done = [report, &[KEEP_IN_TRAY, RECORD, SAVE]].concat();
        let expected = [&[DONE], &after_done[..]].concat();
        assert_eq!(window.controls(), names(&expected), "with {headline:?}");
        assert_eq!(window.focused().as_deref(), Some(DONE), "it stays there");
        for control in after_done {
            window.harness.key_press(Key::Tab);
            window.harness.run();
            assert_eq!(window.focused().as_deref(), Some(control));
            let was_kept = window.is_ticked(KEEP_IN_TRAY);
            let was_on = window.recorder.is_on();
            window.press_enter();
            match control {
                REPORT => assert_eq!(window.opened(), Some(REPORT_URL), "with {headline:?}"),
                KEEP_IN_TRAY => {
                    assert_ne!(
                        window.is_ticked(KEEP_IN_TRAY),
                        was_kept,
                        "with {headline:?}"
                    );
                }
                RECORD => assert_ne!(window.recorder.is_on(), was_on, "with {headline:?}"),
                _ => window.wait_for_note("Nothing to save yet"),
            }
            window.release_enter();
        }

        window.tab_back_to(DONE);
        window.press_enter();
        window.release_enter();
        assert_eq!(
            window.focused().as_deref(),
            Some(SETTINGS),
            "it stays there"
        );
    }
}

#[test]
fn the_browser_opens_only_when_the_report_link_is_clicked() {
    let mut window = Window::open(1.0);
    for (status, headline) in every_status("link") {
        window.show(status, headline);
        for _ in 0..100 {
            window.harness.step();
            assert_eq!(window.opened(), None, "with {headline:?}");
        }
    }
    window.harness.get_by_label(REPORT).click();
    window.harness.step();
    assert_eq!(window.opened(), Some(REPORT_URL));
    window.harness.step();
    assert_eq!(window.opened(), None, "it opened twice");
}

#[test]
fn screen_readers_can_read_the_status_and_announce_changes() {
    let mut window = Window::open(1.0);
    for (status, headline) in every_status("screen-reader") {
        window.show(status, headline);
        let label = window.harness.get_by_role_and_label(Role::Label, headline);
        assert_eq!(label.accesskit_node().live(), Live::Polite, "{headline:?}");
        let announced = (window.nodes().into_iter())
            .filter(|node| node.accesskit_node().live() == Live::Polite)
            .count();
        assert_eq!(announced, 1, "only the headline");
    }
}

#[test]
fn nothing_is_cut_off_at_any_scale() {
    for scale in [1.0, 1.5, 2.0] {
        // The longest note says that it couldn't save to a folder with a long name.
        let in_the_way = empty_folder(&format!("window-cut-off-{scale}")).join("file");
        fs::write(&in_the_way, "").unwrap();
        let folder = in_the_way.join("a long name ".repeat(10).trim_end());
        let mut window = Window::open_settings_with_tray_in(&folder, scale);
        // It can't be remembered in that folder either, which takes another line.
        window.click(KEEP_IN_TRAY);
        window.wait_for_note("won't be remembered");
        window.recorder.set_on(true);
        let recorded = drive("0.10.1").save(&format!("window-cut-off-drive-{scale}"));
        record(&recorded, &window.recorder);
        let whole = Rect::from_min_size(Default::default(), window::SIZE.into());
        let longest_version = status(drive("0.10.99-preview"), &format!("window-long-{scale}"));
        let statuses = every_status(&format!("scale-{scale}"));
        window.click(SAVE);
        window.wait_for_note("Couldn't save to");
        for (status, headline) in statuses.into_iter().chain([(longest_version, NEW_VERSION)]) {
            window.show(status, headline);
            // The app settings, and then the main window.
            for (other_page, at_least) in [(DONE, 8), (SETTINGS, 3)] {
                let nodes = window.nodes();
                let texts: Vec<_> = nodes.iter().filter(|node| text(node).is_some()).collect();
                assert!(texts.len() >= at_least, "only found {texts:?}");
                for node in texts {
                    let rect = node.rect();
                    assert!(
                        whole.contains_rect(rect),
                        "{:?} is at {rect:?} at {scale}, outside {whole:?}",
                        text(node)
                    );
                }
                window.click(other_page);
            }
        }
    }
}

#[test]
fn closes_when_the_statuses_end() {
    let mut window = Window::open(1.0);
    window.show(status(drive("0.10.1"), "window-closes"), DRIVING);
    assert!(!Window::is_closing(&window.harness));
    window.statuses = None;
    window.wait_for("it closing", Window::is_closing);
}

/// The text no longer fits once the player zooms in with Ctrl and +.
#[test]
fn a_control_scrolls_into_view_when_the_keyboard_reaches_it() {
    let mut window = Window::open(1.0);
    let [.., (not_supported, _)] = every_status("scroll");
    window.show(not_supported, NOT_SUPPORTED);
    window.harness.set_size([440.0, 70.0].into());
    window.harness.run();
    let bottom = |window: &Window| window.harness.get_by_label(REPORT).rect().bottom();
    assert!(bottom(&window) > 70.0, "it already fits");

    window.tab_back_to(REPORT);
    assert!(bottom(&window) <= 70.0, "it's at {}", bottom(&window));
}

const HIDE: [ViewportCommand; 2] = [
    ViewportCommand::CancelClose,
    ViewportCommand::Visible(false),
];

#[test]
fn closing_hides_the_window_while_there_is_a_tray_icon() {
    let mut window = Window::open(1.0);
    window.remote.set_tray_icon(TrayIconState::Shown);
    assert_eq!(window.close(), HIDE);
}

#[test]
fn closing_quits_while_there_is_no_tray_icon() {
    let mut window = Window::open(1.0);
    assert_eq!(window.close(), [], "before there was an icon");
    window.remote.set_tray_icon(TrayIconState::Shown);
    window.remote.set_tray_icon(TrayIconState::Unavailable);
    assert_eq!(window.close(), [], "after the icon went");
}

#[test]
fn closing_quits_with_keep_in_tray_off_until_it_is_on_again() {
    let mut window = Window::open_settings_with_tray_in(&empty_folder("window-keep-in-tray"), 1.0);
    window.click(KEEP_IN_TRAY);
    window.click(KEEP_IN_TRAY);
    assert_eq!(window.close(), HIDE, "it's on again");
    window.click(KEEP_IN_TRAY);
    assert_eq!(window.close(), []);
    assert!(!window.remote.open(), "it's closing for good");
}

#[test]
fn keep_in_tray_is_on_at_first_and_then_stays_as_the_player_left_it() {
    let folder = empty_folder("window-remembers-tray").join("ACE DualSense Feedback");
    let open = || Window::open_settings_with_tray_in(&folder, 1.0);
    let mut window = open();
    assert!(window.is_ticked(KEEP_IN_TRAY));
    window.click(KEEP_IN_TRAY);
    window.click(RECORD);

    let mut window = open();
    assert!(!window.is_ticked(KEEP_IN_TRAY));
    assert!(window.is_ticked(RECORD));
    assert_eq!(window.close(), []);

    let mut window = open();
    window.click(KEEP_IN_TRAY);
    let mut window = open();
    assert!(window.is_ticked(KEEP_IN_TRAY));
    assert_eq!(window.close(), HIDE);
}

#[test]
fn the_tray_icon_goes_with_keep_in_tray_off_and_comes_back_with_it_on() {
    let folder = empty_folder("window-tray-icon");
    let mut window = Window::open_settings_with_tray_in(&folder, 1.0);
    assert!(window.remote.wants_tray_icon());
    window.click(KEEP_IN_TRAY);
    assert!(!window.remote.wants_tray_icon());

    let mut window = Window::open_in(&folder, 1.0);
    assert!(!window.remote.wants_tray_icon(), "after opening again");
    window.remote.set_tray_icon(TrayIconState::Off);
    window.click(SETTINGS);
    window.click(KEEP_IN_TRAY);
    assert!(window.remote.wants_tray_icon());
}

/// Otherwise, nothing would be left to bring it back with.
#[test]
fn closing_only_hides_the_window_once_the_icon_is_there() {
    for (icon, expected) in [
        (TrayIconState::Off, &[][..]),
        (TrayIconState::Unavailable, &[]),
        (TrayIconState::Shown, &HIDE),
    ] {
        let mut window = Window::open(1.0);
        window.remote.set_tray_icon(icon);
        assert_eq!(window.close(), expected, "with {icon:?}");
    }
}

/// Versions before "Keep in tray" only wrote this much.
#[test]
fn a_settings_file_from_an_older_version_still_loads() {
    let folder = empty_folder("window-older");
    fs::write(
        folder.join("settings.json"),
        "{\n  \"recordADrive\": true\n}",
    )
    .unwrap();
    let window = Window::open_settings_with_tray_in(&folder, 1.0);
    assert!(window.is_ticked(RECORD));
    assert!(window.is_ticked(KEEP_IN_TRAY));
}

/// It couldn't do anything then.
#[test]
fn keep_in_tray_only_shows_where_there_can_be_a_tray_icon() {
    let mut window = Window::open(1.0);
    window.click(SETTINGS);
    assert_eq!(window.controls(), names(&[DONE, RECORD, SAVE]));
    assert!(!window.harness.ctx.has_requested_repaint());
    window.remote.set_tray_icon(TrayIconState::Shown);
    assert!(
        window.harness.ctx.has_requested_repaint(),
        "it would only show once something else changed"
    );
    window.harness.run();
    assert_eq!(
        window.controls(),
        names(&[DONE, KEEP_IN_TRAY, RECORD, SAVE])
    );
    window.remote.set_tray_icon(TrayIconState::Off);
    window.harness.run();
    assert!(
        window.controls().contains(&Some(KEEP_IN_TRAY.to_owned())),
        "the player couldn't turn it on again"
    );
}

#[test]
fn the_tray_opens_the_window_in_front_with_the_current_status() {
    let mut window = Window::open(1.0);
    window.show(status(drive("0.10.1"), "window-before-hiding"), DRIVING);
    window.remote.set_tray_icon(TrayIconState::Shown);
    assert_eq!(window.close(), HIDE);

    // The window doesn't draw while it's hidden, so no steps here.
    let paused = status(drive("0.10.1").status(100, 3), "window-while-hidden");
    window.statuses.as_ref().unwrap().send(paused).unwrap();
    wait_for_status(&window.remote, paused);

    window.remote.open();
    window.harness.step();
    let open = [
        ViewportCommand::Visible(true),
        ViewportCommand::Minimized(false),
        ViewportCommand::Focus,
    ];
    assert_eq!(Window::commands(&window.harness), open);
    assert!(window.harness.query_by_label(READY).is_some());

    window.harness.step();
    assert_eq!(Window::commands(&window.harness), [], "it opened twice");
}

/// Waits until the tray can see a status, without the window's help.
fn wait_for_status(remote: &Remote, status: AppStatus) {
    let started = Instant::now();
    while remote.status() != status {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "only {:?}",
            remote.status()
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn quitting_from_the_tray_ends_the_app_even_though_there_is_an_icon() {
    let mut window = Window::open(1.0);
    window.remote.set_tray_icon(TrayIconState::Shown);
    window.close();
    window.remote.quit();
    window.harness.step();
    assert!(Window::is_closing(&window.harness));
    // The system passes that on as if the player had closed the window, and it mustn't hide again.
    assert!(!window.close().contains(&ViewportCommand::CancelClose));
}

#[test]
fn the_app_ends_with_the_statuses_even_while_the_window_is_hidden() {
    let mut window = Window::open(1.0);
    window.remote.set_tray_icon(TrayIconState::Shown);
    window.close();
    window.statuses = None;
    window.wait_for("it closing", Window::is_closing);
    assert!(!window.close().contains(&ViewportCommand::CancelClose));
}

/// So that a second copy of the app knows to run instead.
#[test]
fn a_window_that_is_closing_for_good_says_it_cannot_open() {
    let window = Window::open(1.0);
    assert!(window.remote.open());
    window.remote.quit();
    assert!(!window.remote.open(), "after quitting from the tray");

    let mut window = Window::open(1.0);
    window.remote.set_tray_icon(TrayIconState::Shown);
    window.close();
    assert!(window.remote.open(), "while hidden");
    window.remote.set_tray_icon(TrayIconState::Unavailable);
    window.close();
    assert!(!window.remote.open(), "after closing without an icon");

    let mut window = Window::open(1.0);
    window.statuses = None;
    window.wait_for("it closing", Window::is_closing);
    assert!(!window.remote.open(), "after the statuses ended");
}

fn saved_files(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    let mut files: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    files.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "acetrec")
    });
    files
}

#[test]
fn records_a_drive_and_shows_where_it_was_saved() {
    let folder = empty_folder("window-records");
    let mut window = Window::open_settings_in(&folder, 1.0);
    window.click(RECORD);
    record(
        &drive("0.10.1").save("window-recorded-drive"),
        &window.recorder,
    );
    assert_eq!(saved_files(&folder), [] as [PathBuf; 0]);

    window.click(SAVE);
    window.wait_for_note("Saved to");
    let [file] = &saved_files(&folder)[..] else {
        panic!("there should be one file");
    };
    let note = window.harness.get_by_label_contains(file.to_str().unwrap());
    assert_eq!(note.accesskit_node().live(), Live::Polite);
    assert!(frames(file).len() > 30);
}

#[test]
fn says_why_a_recording_was_not_saved_and_carries_on() {
    let folder = empty_folder("window-not-saved");
    let mut window = Window::open_settings_in(&folder, 1.0);
    window.click(RECORD);
    let unrecognised = MadeUp::new().versions(0, "2.0", "0.12");
    record(
        &unrecognised.save("window-not-saved-drive"),
        &window.recorder,
    );
    window.click(SAVE);
    window.wait_for_note("Not saved, because ACE's telemetry format is 2.0, not 1.0");
    assert_eq!(saved_files(&folder), [] as [PathBuf; 0]);
    window.show(status(drive("0.10.1"), "window-not-saved-after"), DRIVING);
}

#[test]
fn recording_is_off_at_first_and_then_stays_as_the_player_left_it() {
    let folder = empty_folder("window-remembers").join("ACE DualSense Feedback");
    let is_on = |window: &Window| {
        let on = window.is_ticked(RECORD);
        assert_eq!(on, window.recorder.is_on());
        on
    };
    let mut window = Window::open_settings_in(&folder, 1.0);
    assert!(!is_on(&window));
    window.click(RECORD);
    assert!(is_on(&window));

    let mut window = Window::open_settings_in(&folder, 1.0);
    assert!(is_on(&window), "it was on when the app closed");
    window.click(RECORD);
    assert!(!is_on(&Window::open_settings_in(&folder, 1.0)));
}

#[test]
fn a_damaged_settings_file_counts_as_a_new_one() {
    let folder = empty_folder("window-damaged");
    fs::write(folder.join("settings.json"), "{\"recordADr").unwrap();
    let mut window = Window::open_settings_in(&folder, 1.0);
    assert!(!window.recorder.is_on());
    window.click(RECORD);
    assert!(Window::open_in(&folder, 1.0).recorder.is_on());
}

#[test]
fn says_so_when_the_switch_cannot_be_remembered_and_still_records() {
    let folder = empty_folder("window-forgets").join("in the way");
    fs::write(&folder, "a file where the folder should be").unwrap();
    let mut window = Window::open_settings_in(&folder, 1.0);
    window.click(RECORD);
    window.wait_for_note("won't be remembered");
    assert!(window.recorder.is_on());
}

/// What the settings file has, for a value that's this far in.
fn saved(folder: &Path, place: &str) -> Value {
    let json = fs::read(folder.join("settings.json")).unwrap();
    let json: Value = serde_json::from_slice(&json).unwrap();
    json.pointer(place).unwrap().clone()
}

#[test]
fn a_new_player_has_balanced_with_every_gain_at_100() {
    let window = Window::open_in(&empty_folder("window-new-player"), 1.0);
    assert_eq!(window.preset().as_deref(), Some("Balanced"));
    assert_eq!(window.gains(), ["100%"; 3]);
    assert_eq!(window.settings(), Settings::default());
    // Nothing has been lost, so there's nothing to say.
    assert!(window.harness.query_by_label_contains("read").is_none());
}

#[test]
fn a_chosen_preset_is_used_at_once_and_remembered() {
    let folder = empty_folder("window-preset").join("ACE DualSense Feedback");
    let mut window = Window::open_in(&folder, 1.0);
    window.choose_preset("Light");
    for window in [window, Window::open_in(&folder, 1.0)] {
        assert_eq!(window.preset().as_deref(), Some("Light"));
        assert_eq!(window.remote.preset(), BuiltIn::Light, "in the tray");
        assert_eq!(window.settings().preset, BuiltIn::Light.preset());
    }
}

#[test]
fn a_preset_chosen_in_the_tray_is_used_at_once_and_the_window_follows() {
    let folder = empty_folder("window-tray-preset");
    let mut window = Window::open_in(&folder, 1.0);
    assert!(!window.harness.ctx.has_requested_repaint());
    window.remote.choose_preset(BuiltIn::Light);
    // Before the window draws, because it doesn't while it's hidden.
    assert_eq!(window.settings().preset, BuiltIn::Light.preset());
    assert_eq!(saved(&folder, "/preset"), "Light");
    assert!(window.harness.ctx.has_requested_repaint());
    window.harness.run();
    assert_eq!(window.preset().as_deref(), Some("Light"));
}

#[test]
fn gains_stay_the_same_when_the_preset_changes_and_the_app_reopens() {
    let folder = empty_folder("window-gains");
    let mut window = Window::open_in(&folder, 1.0);
    for (gain, text) in [(BRAKE, "50"), (THROTTLE, "0"), (EFFECTS, "125")] {
        window.type_gain(gain, text);
        window.press_enter();
        window.release_enter();
    }
    window.choose_preset("Light");
    let gains = Gains {
        brake_resistance: 50,
        throttle_resistance: 0,
        trigger_effects: 125,
    };
    for window in [window, Window::open_in(&folder, 1.0)] {
        assert_eq!(window.gains(), ["50%", "0%", "125%"]);
        assert_eq!(window.settings().gains, gains);
    }
}

#[test]
fn a_typed_gain_is_limited_and_used_without_having_to_press_enter() {
    let folder = empty_folder("window-typed");
    let mut window = Window::open_in(&folder, 1.0);
    for (text, expected) in [
        ("80", 80),
        ("120%", 120),
        (" 70 % ", 70),
        ("999", 150),
        ("-5", 0),
        ("49.6", 50),
        ("loud", 50),
        ("NaN", 50),
        ("", 50),
    ] {
        window.type_gain(BRAKE, text);
        // The player may go back to ACE, or close the window, without leaving the number.
        assert_eq!(
            window.settings().gains.brake_resistance,
            expected,
            "{text:?}"
        );
        assert_eq!(saved(&folder, "/gains/brakeResistance"), expected);
        window.press_enter();
        window.release_enter();
        assert_eq!(
            window.settings().gains.brake_resistance,
            expected,
            "{text:?}"
        );
        assert_eq!(window.gains()[0], format!("{expected}%"), "{text:?}");
    }
}

#[test]
fn a_dragged_gain_is_used_at_once_and_saved_when_it_is_let_go() {
    let folder = empty_folder("window-dragged");
    let mut window = Window::open_in(&folder, 1.0);
    let slider = window.gain(Role::Slider, EFFECTS).rect();
    window.harness.drag_at(slider.center());
    window.harness.run();
    window.harness.hover_at(slider.left_center());
    window.harness.run();
    assert_eq!(window.settings().gains.trigger_effects, 0);
    assert!(
        !folder.join("settings.json").exists(),
        "it saves every move"
    );
    window.harness.drop_at(slider.left_center());
    window.harness.run();
    assert_eq!(saved(&folder, "/gains/triggerEffects"), 0);
}

#[test]
fn the_preset_and_the_gains_work_from_the_keyboard() {
    let mut window = Window::open_in(&empty_folder("window-feel-keyboard"), 1.0);
    window.tab_back_to(PRESET);
    window.press_enter();
    window.release_enter();
    window.harness.key_press(Key::Tab);
    window.harness.run();
    window.harness.key_press(Key::Escape);
    window.harness.run();
    let is_open = window.harness.query_by_label("Light").is_some();
    assert!(!is_open, "Escape didn't close the list");
    assert_eq!(window.focused().as_deref(), Some(PRESET), "after Escape");

    window.press_enter();
    window.release_enter();
    for preset in ["Balanced", "Light"] {
        window.harness.key_press(Key::Tab);
        window.harness.run();
        assert_eq!(window.focused().as_deref(), Some(preset));
    }
    window.press_enter();
    window.release_enter();
    assert_eq!(window.preset().as_deref(), Some("Light"));
    let is_open = window.harness.query_by_label("Balanced").is_some();
    assert!(!is_open, "the list is still there");
    assert_eq!(window.focused().as_deref(), Some(PRESET), "it goes back");

    let mut expected = window.settings();
    for (gain, change) in [
        (
            BRAKE,
            (|gains| &mut gains.brake_resistance) as fn(&mut Gains) -> &mut u8,
        ),
        (THROTTLE, |gains| &mut gains.throttle_resistance),
        (EFFECTS, |gains| &mut gains.trigger_effects),
    ] {
        for (up, down) in [
            (Key::ArrowRight, Key::ArrowLeft),
            (Key::ArrowUp, Key::ArrowDown),
        ] {
            window.harness.key_press(Key::Tab);
            window.harness.run();
            assert_eq!(window.focused().as_deref(), Some(gain));
            for (key, by) in [(up, 1), (down, -1), (down, -1)] {
                window.harness.key_press(key);
                window.harness.run();
                let value = change(&mut expected.gains);
                *value = value.checked_add_signed(by).unwrap();
                assert_eq!(window.settings(), expected, "{gain} with {key:?}");
            }
        }
    }
}

#[test]
fn a_damaged_settings_file_gives_balanced_and_says_so_until_it_is_saved_again() {
    let folder = empty_folder("window-lost-all");
    fs::write(folder.join("settings.json"), "{\"preset\": \"Li").unwrap();
    let mut window = Window::open_in(&folder, 1.0);
    assert_eq!(window.settings(), Settings::default());
    let note = "Your settings couldn't be read, so you have Balanced with every gain at 100%, and \
                the app settings are back to how they started.";
    let node = window.harness.get_by_label(note);
    assert_eq!(node.accesskit_node().live(), Live::Polite);
    window.click(SETTINGS);
    assert!(window.harness.query_by_label(note).is_some());

    window.click(RECORD);
    assert!(window.harness.query_by_label(note).is_none());
    let window = Window::open_in(&folder, 1.0);
    assert!(window.harness.query_by_label(note).is_none());
}

#[test]
fn a_setting_that_makes_no_sense_only_loses_itself() {
    let folder = empty_folder("window-lost-some");
    let note = "Some of your settings couldn't be read, so those are back to how they started.";
    let good = json!({
        "preset": "Light",
        "gains": { "brakeResistance": 70, "throttleResistance": 80, "triggerEffects": 90 },
        "recordADrive": true,
        "fromTheFuture": [1, 2],
    });
    let open_with = |place: &str, value: Value| {
        let mut json = good.clone();
        if !place.is_empty() {
            *json.pointer_mut(place).unwrap() = value;
        }
        fs::write(folder.join("settings.json"), json.to_string()).unwrap();
        let window = Window::open_in(&folder, 1.0);
        let lost = window.harness.query_by_label(note).is_some();
        let on = window.recorder.is_on();
        (window.remote.preset(), window.settings().gains, on, lost)
    };
    let gains = |brake_resistance, throttle_resistance, trigger_effects| Gains {
        brake_resistance,
        throttle_resistance,
        trigger_effects,
    };
    let (light, balanced) = (BuiltIn::Light, BuiltIn::Balanced);
    let kept = gains(70, 80, 90);
    for (place, value, expected) in [
        ("", json!(null), (light, kept, true, false)),
        ("/preset", json!("Mine"), (balanced, kept, true, true)),
        (
            "/gains",
            json!(70),
            (light, gains(100, 100, 100), true, true),
        ),
        (
            "/gains/brakeResistance",
            json!("strong"),
            (light, gains(100, 80, 90), true, true),
        ),
        (
            "/gains/throttleResistance",
            json!(151),
            (light, gains(70, 150, 90), true, false),
        ),
        (
            "/gains/triggerEffects",
            json!(-1),
            (light, gains(70, 80, 0), true, false),
        ),
        ("/recordADrive", json!("yes"), (light, kept, false, true)),
    ] {
        assert_eq!(open_with(place, value), expected, "{place:?}");
    }
}

#[test]
fn the_main_window_says_so_too_when_a_choice_cannot_be_remembered() {
    let in_the_way = empty_folder("window-forgets-preset").join("in the way");
    fs::write(&in_the_way, "a file where the folder should be").unwrap();
    let mut window = Window::open_in(&in_the_way, 1.0);
    window.choose_preset("Light");
    window.wait_for_note("won't be remembered");
    assert_eq!(window.settings().preset, BuiltIn::Light.preset());
}

/// Zooming in with Ctrl and + leaves less room, as a smaller window would.
#[test]
fn the_gains_are_never_cut_off_at_the_side() {
    let mut window = Window::open(1.0);
    for width in [440.0, 300.0, 220.0] {
        window.harness.set_size([width, 370.0].into());
        window.harness.run();
        for gain in [BRAKE, THROTTLE, EFFECTS] {
            for role in [Role::Slider, Role::SpinButton] {
                let rect = window.gain(role, gain).rect();
                assert!(rect.right() <= width, "{gain} is at {rect:?} in {width}");
            }
        }
    }
}
