//! What the tray shows for each status. The real tray is checked by hand on Windows.

use ace_dualsense_feedback::tray::{ICON_SIZE, Look};

use crate::made_up::MadeUp;
use crate::window::{drive, every_status, status};

#[test]
fn the_words_are_the_windows_headline() {
    for (status, headline) in every_status("tray-words") {
        let look = Look::from(status);
        assert_eq!(look.words(), headline);
        assert_eq!(
            look.tooltip(),
            format!("ACE DualSense Feedback: {headline}")
        );
    }
}

/// The window explains it under the headline, but the tray only has the headline.
#[test]
fn a_new_version_is_in_the_words_even_while_paused() {
    let paused = drive("0.11").status(100, 3);
    let look = Look::from(status(paused, "tray-new-paused"));
    assert_eq!(look.words(), "Ready (new ACE version)");
}

#[test]
fn a_tooltip_fits_in_what_windows_allows() {
    for (status, _) in every_status("tray-length") {
        let tooltip = Look::from(status).tooltip();
        assert!(tooltip.encode_utf16().count() < 128, "{tooltip:?}");
    }
}

/// The icon's symbol without its colours: which pixels are much lighter than the badge behind it.
fn shape(look: &Look) -> Vec<bool> {
    let pixels = look.icon();
    assert_eq!(pixels.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    let (pixels, _) = pixels.as_chunks::<4>();
    let light = |[r, g, b, a]: &[u8; 4]| {
        let grey = 0.2126 * f32::from(*r) + 0.7152 * f32::from(*g) + 0.0722 * f32::from(*b);
        *a > 127 && grey > 70.0
    };
    pixels.iter().map(light).collect()
}

#[test]
fn every_icon_has_its_own_shape_and_not_only_its_own_colour() {
    let shapes =
        every_status("tray-shapes").map(|(status, name)| (shape(&Look::from(status)), name));
    for (i, (shape, name)) in shapes.iter().enumerate() {
        for (other, other_name) in &shapes[..i] {
            let different = shape.iter().zip(other).filter(|(a, b)| a != b).count();
            assert!(
                different >= shape.len() / 20,
                "only {different} pixels differ between {name:?} and {other_name:?}"
            );
        }
    }
}

#[test]
fn a_new_version_has_the_same_icon_whether_or_not_the_player_is_driving() {
    let driving = Look::from(status(drive("0.11"), "tray-new-driving"));
    let paused = Look::from(status(drive("0.11").status(100, 3), "tray-new-ready"));
    assert_eq!(driving.icon(), paused.icon());

    let exited = MadeUp::new().event(9, "game process exited");
    let waiting = Look::from(status(exited, "tray-exited"));
    assert_ne!(driving.icon(), waiting.icon());
}
