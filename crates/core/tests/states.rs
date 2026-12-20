//! Made-up pages in, status and controller frames out.

use std::time::Duration;

use feedback_core::{Colour, ControllerFrame, Core, Pages, Rumble, Settings, State, Trigger};

/// A graphics page the size ACE publishes, with only the status filled in.
fn graphics(status: i32) -> Vec<u8> {
    let mut page = vec![0; 8192];
    page[4..8].copy_from_slice(&status.to_le_bytes());
    page
}

fn state(pages: Pages) -> State {
    let (status, _) = Core::default().step(Duration::ZERO, &pages, &Settings::default());
    status.state
}

#[test]
fn driving_when_ace_is_running_and_live() {
    let pages = Pages {
        ace_running: true,
        graphics: Some(&graphics(2)),
        ..Pages::default()
    };
    assert_eq!(state(pages), State::Driving);
}

#[test]
fn idle_whenever_ace_is_not_live() {
    for status in [0, 1, 3] {
        let pages = Pages {
            ace_running: true,
            graphics: Some(&graphics(status)),
            ..Pages::default()
        };
        assert_eq!(state(pages), State::Idle, "status {status}");
    }
}

#[test]
fn idle_when_ace_is_closed_even_if_its_last_status_was_live() {
    let pages = Pages {
        ace_running: false,
        graphics: Some(&graphics(2)),
        ..Pages::default()
    };
    assert_eq!(state(pages), State::Idle);
}

#[test]
fn idle_without_a_readable_graphics_page() {
    for graphics in [None, Some(&[][..]), Some(&[0, 0, 0, 0, 2, 0][..])] {
        let pages = Pages {
            ace_running: true,
            graphics,
            ..Pages::default()
        };
        assert_eq!(state(pages), State::Idle, "{graphics:?}");
    }
}

#[test]
fn every_output_is_off_while_driving() {
    let pages = Pages {
        ace_running: true,
        graphics: Some(&graphics(2)),
        ..Pages::default()
    };
    let (_, frame) = Core::default().step(Duration::ZERO, &pages, &Settings::default());
    let off = ControllerFrame {
        brake_trigger: Trigger::Off,
        throttle_trigger: Trigger::Off,
        lightbar: Colour {
            red: 0,
            green: 0,
            blue: 0,
        },
        rumble: Rumble { heavy: 0, light: 0 },
    };
    assert_eq!(frame, off);
}
