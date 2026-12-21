//! The window, driven by egui's test tool. Its statuses come from playing made-up recordings.

use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use ace_dualsense_feedback::window::{self, Remote, StatusWindow};
use eframe::egui::accesskit::{Action, Live, Role};
use eframe::egui::{Key, OutputCommand, Rect, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use feedback_core::Status;

use crate::made_up::MadeUp;
use crate::play_all;

struct Window {
    harness: Harness<'static, StatusWindow>,
    statuses: Option<Sender<Status>>,
    /// What the tray has, to tell the window what to do.
    remote: Remote,
}

impl Window {
    fn open(scale: f32) -> Self {
        let (statuses, receiver) = mpsc::channel();
        let mut remote = None;
        let harness = Harness::builder()
            .with_size(window::SIZE)
            .with_pixels_per_point(scale)
            .build_eframe(|cc| {
                let window = StatusWindow::new(&cc.egui_ctx, receiver);
                remote = Some(window.remote());
                window
            });
        Self {
            harness,
            statuses: Some(statuses),
            remote: remote.unwrap(),
        }
    }

    /// Sends a status, and waits until the window shows this headline.
    fn show(&mut self, status: Status, headline: &str) {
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
                node.data().supports_action(Action::Click)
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
pub fn headline(status: Status) -> String {
    let mut window = Window::open(1.0);
    window.statuses.take().unwrap().send(status).unwrap();
    // It closes only after the last status has reached it.
    window.wait_for("it closing", Window::is_closing);
    (window.nodes().iter())
        .find(|node| node.accesskit_node().live() == Live::Polite)
        .and_then(text)
        .unwrap()
}

const WAITING: &str = "Waiting for ACE";
const READY: &str = "Ready";
const DRIVING: &str = "Driving";
const NEW_VERSION: &str = "Driving (new ACE version)";
const NOT_SUPPORTED: &str = "This version of ACE isn't supported yet";

const REPORT: &str = "Report a problem";
const REPORT_URL: &str = "https://github.com/benhigham/ace-dualsense-feedback/issues/new";

/// The status at the end of a made-up recording.
pub fn status(recording: MadeUp, name: &str) -> Status {
    let (changes, ..) = play_all(&recording.save(name));
    changes.last().unwrap().1
}

pub fn drive(version: &str) -> MadeUp {
    MadeUp::new()
        .versions(0, "1.0", version)
        .status(1, 2)
        .counter_runs(6, 100)
}

/// Every status the window can show, with its headline. `test` keeps the files of tests that run at
/// the same time apart.
pub fn every_status(test: &str) -> [(Status, &'static str); 5] {
    let status = |recording, name| status(recording, &format!("window-{test}-{name}"));
    [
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
    assert_eq!(window.controls(), [Some(REPORT.to_owned())]);
    let note = window
        .harness
        .query_by_label_contains("hasn't been tested with ACE 0.11");
    assert!(note.is_some());

    let exited = drive("0.11").event(100, "game process exited");
    window.show(status(exited, "window-new-exited"), WAITING);
    assert_eq!(window.controls(), []);
}

#[test]
fn every_control_has_a_name_and_works_from_the_keyboard() {
    let mut window = Window::open(1.0);
    for (status, headline) in every_status("keyboard") {
        window.show(status, headline);
        let controls = window.controls();
        let expected = match headline {
            NEW_VERSION | NOT_SUPPORTED => vec![Some(REPORT.to_owned())],
            _ => vec![],
        };
        assert_eq!(controls, expected, "with {headline:?}");

        for control in controls {
            window.harness.key_press(Key::Tab);
            window.harness.run();
            let focused = window.nodes().into_iter().find(Node::is_focused);
            assert_eq!(text(&focused.unwrap()), control);
            window.harness.key_down(Key::Enter);
            window.harness.step();
            assert_eq!(window.opened(), Some(REPORT_URL), "with {headline:?}");
            window.harness.key_up(Key::Enter);
            window.harness.run();
        }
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
        let texts = (window.nodes().into_iter())
            .filter(|node| node.accesskit_node().role() == Role::Label)
            .count();
        assert_eq!(texts, 2, "the headline and what it means");
    }
}

#[test]
fn nothing_is_cut_off_at_any_scale() {
    for scale in [1.0, 1.5, 2.0] {
        let mut window = Window::open(scale);
        let whole = Rect::from_min_size(Default::default(), window::SIZE.into());
        let longest_version = status(drive("0.10.99-preview"), &format!("window-long-{scale}"));
        let statuses = every_status(&format!("scale-{scale}"));
        for (status, headline) in statuses.into_iter().chain([(longest_version, NEW_VERSION)]) {
            window.show(status, headline);
            let nodes = window.nodes();
            let texts: Vec<_> = nodes.iter().filter(|node| text(node).is_some()).collect();
            assert!(texts.len() >= 2, "only found {texts:?}");
            for node in texts {
                let rect = node.rect();
                assert!(
                    whole.contains_rect(rect),
                    "{:?} is at {rect:?} at {scale}, outside {whole:?}",
                    text(node)
                );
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

    window.harness.key_press(Key::Tab);
    window.harness.run();
    assert!(bottom(&window) <= 70.0, "it's at {}", bottom(&window));
}

const HIDE: [ViewportCommand; 2] = [
    ViewportCommand::CancelClose,
    ViewportCommand::Visible(false),
];

#[test]
fn closing_hides_the_window_while_there_is_a_tray_icon() {
    let mut window = Window::open(1.0);
    window.remote.set_has_tray_icon(true);
    assert_eq!(window.close(), HIDE);
}

#[test]
fn closing_quits_while_there_is_no_tray_icon() {
    let mut window = Window::open(1.0);
    assert_eq!(window.close(), [], "before there was an icon");
    window.remote.set_has_tray_icon(true);
    window.remote.set_has_tray_icon(false);
    assert_eq!(window.close(), [], "after the icon went");
}

#[test]
fn the_tray_opens_the_window_in_front_with_the_current_status() {
    let mut window = Window::open(1.0);
    window.show(status(drive("0.10.1"), "window-before-hiding"), DRIVING);
    window.remote.set_has_tray_icon(true);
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
fn wait_for_status(remote: &Remote, status: Status) {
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
    window.remote.set_has_tray_icon(true);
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
    window.remote.set_has_tray_icon(true);
    window.close();
    window.statuses = None;
    window.wait_for("it closing", Window::is_closing);
    assert!(!window.close().contains(&ViewportCommand::CancelClose));
}
