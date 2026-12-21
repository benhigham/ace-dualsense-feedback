//! The checks that stop the app when an ACE update changes its telemetry.

use feedback_core::State::{Driving, Idle, Resuming};
use feedback_core::{Implausible, PageKind, Unrecognised};

use crate::ace::{Ace, LIVE, PAUSED};

fn page(ace: &mut Ace, kind: PageKind) -> &mut Vec<u8> {
    match kind {
        PageKind::Physics => ace.physics.as_mut().unwrap(),
        PageKind::Graphics => ace.graphics.as_mut().unwrap(),
        PageKind::Static => ace.static_page.as_mut().unwrap(),
    }
}

#[test]
fn a_page_smaller_than_the_struct_the_app_reads_is_unrecognised() {
    for (kind, size) in [
        (PageKind::Physics, 800),
        (PageKind::Graphics, 4900),
        (PageKind::Static, 208),
    ] {
        let mut ace = Ace::found(LIVE);
        page(&mut ace, kind).truncate(size);
        assert_eq!(ace.run(400).last(), Some(&Driving), "{kind:?} of {size}");
        assert_eq!(ace.step().unrecognised, None, "{kind:?} of {size}");

        page(&mut ace, kind).truncate(size - 1);
        let status = ace.step();
        assert_eq!(status.state, Idle, "{kind:?} of {}", size - 1);
        assert_eq!(
            status.unrecognised,
            Some(Unrecognised::PageTooSmall(kind)),
            "{kind:?} of {}",
            size - 1
        );
    }
}

#[test]
fn unrecognised_telemetry_stays_idle_until_ace_restarts() {
    let mut ace = Ace::driving();
    let physics = ace.physics.clone();
    ace.physics.as_mut().unwrap().truncate(799);
    assert_eq!(ace.run(400), [Idle]);

    ace.physics = physics;
    assert_eq!(ace.run(10_000), [Idle]);
    assert!(ace.step().unrecognised.is_some());

    ace.running = false;
    let closed = ace.step();
    assert_eq!((closed.state, closed.unrecognised), (Idle, None));
    ace.running = true;
    assert_eq!(ace.run(400), [Resuming, Driving]);
    assert_eq!(ace.step().unrecognised, None);
}

#[test]
fn the_layout_is_checked_by_a_tested_version_or_by_values_that_make_sense() {
    let mut ace = Ace::found(PAUSED);
    ace.set_versions(b"1.0", b"0.10.1");
    assert!(ace.step().layout_checked, "a tested version");
    ace.set_versions(b"", b"");
    assert!(ace.step().layout_checked, "the static page has emptied");
    ace.running = false;
    assert!(!ace.step().layout_checked, "ACE has closed");

    for version in [&b"0.12"[..], b""] {
        let mut ace = Ace::found(PAUSED);
        ace.set_versions(b"1.0", version);
        ace.run(400);
        assert!(!ace.step().layout_checked, "nothing is checked in a pause");
        let mut ace = Ace::driving();
        ace.set_versions(b"1.0", version);
        assert!(ace.step().layout_checked, "driving makes sense");

        let mut ace = Ace::found(LIVE);
        ace.set_versions(b"1.0", version);
        ace.set_text_in_graphics(3086, b"");
        ace.run(900);
        let status = ace.step();
        assert_eq!((status.unrecognised, status.layout_checked), (None, false));
    }

    let mut ace = Ace::driving();
    ace.set_versions(b"2.0", b"0.10.1");
    assert!(!ace.step().layout_checked, "unrecognised");
}

#[test]
fn a_format_version_other_than_1_0_is_unrecognised() {
    for format in [&b"1.0"[..], b""] {
        let mut ace = Ace::found(LIVE);
        ace.set_versions(format, b"0.10.1");
        assert_eq!(ace.run(400), [Resuming, Driving], "{format:?}");
        assert_eq!(ace.step().unrecognised, None, "{format:?}");
    }
    for format in ["1.0.1", "1.1", "2.0", "1.0 "] {
        let mut ace = Ace::driving();
        ace.set_versions(format.as_bytes(), b"0.10.1");
        let status = ace.step();
        assert_eq!(status.state, Idle, "{format}");
        let reason = status.unrecognised.map(|reason| reason.to_string());
        assert_eq!(
            reason.as_deref(),
            Some(&*format!("ACE's telemetry format is {format}, not 1.0")),
        );
    }
}

#[test]
fn an_untested_ace_version_is_reported_and_everything_keeps_running() {
    for game in [&b"0.10.1"[..], b"0.10.2", b""] {
        let mut ace = Ace::found(LIVE);
        ace.set_versions(b"1.0", game);
        assert_eq!(ace.run(400), [Resuming, Driving], "{game:?}");
        assert_eq!(ace.step().untested_version, None, "{game:?}");
    }
    for game in ["0.10.10", "0.10.1.1", "0.11", "0.9.1"] {
        let mut ace = Ace::found(LIVE);
        ace.set_versions(b"1.0", game.as_bytes());
        assert_eq!(ace.run(400), [Resuming, Driving], "{game}");
        let status = ace.step();
        assert_eq!(status.unrecognised, None, "{game}");
        let version = status.untested_version.map(|version| version.to_string());
        assert_eq!(version.as_deref(), Some(game));
    }
}

#[test]
fn the_untested_version_stays_while_ace_runs_and_goes_when_it_closes() {
    let mut ace = Ace::found(LIVE);
    ace.set_versions(b"1.0", b"0.11");
    ace.run(400);
    // The static page empties for a while when a session loads.
    ace.set_versions(b"", b"");
    let version = ace
        .step()
        .untested_version
        .map(|version| version.to_string());
    assert_eq!(version.as_deref(), Some("0.11"));

    ace.running = false;
    assert_eq!(ace.step().untested_version, None);
}

#[test]
fn loading_a_session_without_a_physics_page_or_versions_is_never_unrecognised() {
    let mut ace = Ace::found(0);
    let physics = ace.physics.take();
    ace.set_versions(b"", b"");
    for _ in 0..40_000 / 4 {
        let status = ace.step();
        assert_eq!((status.state, status.unrecognised), (Idle, None));
    }
    ace.physics = physics;
    ace.set_versions(b"1.0", b"0.10.1");
    ace.status = LIVE;
    assert_eq!(ace.run(400), [Resuming, Driving]);
}

#[test]
fn no_physics_page_once_ace_has_been_live_for_5_s_is_unrecognised() {
    let mut ace = Ace::found(LIVE);
    let physics = ace.physics.take();
    assert_eq!(ace.stall(4996), [Idle]);
    assert_eq!(ace.step().unrecognised, None);

    ace.physics = physics.clone();
    assert_eq!(ace.run(400), [Resuming, Driving]);

    let mut ace = Ace::found(LIVE);
    ace.physics = None;
    ace.stall(5000);
    let status = ace.step();
    assert_eq!(status.unrecognised, Some(Unrecognised::NoPhysicsPage));
    ace.physics = physics;
    assert_eq!(ace.run(400), [Idle]);
}

/// The made-up ACE, running with none of its pages open, as if an update had renamed them all.
fn without_pages() -> Ace {
    let mut ace = Ace::found(LIVE);
    close_pages(&mut ace);
    ace
}

fn close_pages(ace: &mut Ace) {
    (ace.physics, ace.graphics, ace.static_page) = (None, None, None);
}

#[test]
fn no_page_for_2_minutes_after_ace_starts_is_unrecognised() {
    let mut ace = without_pages();
    assert_eq!(ace.stall(119_996), [Idle]);
    assert_eq!(ace.step().unrecognised, None);

    let status = ace.step();
    assert_eq!(status.state, Idle);
    assert_eq!(status.unrecognised, Some(Unrecognised::NoPages));
    assert_eq!(
        status.unrecognised.unwrap().to_string(),
        "none of ACE's telemetry pages opened within 2 minutes"
    );
}

#[test]
fn a_page_that_opens_before_2_minutes_ends_the_wait_even_if_it_closes_again() {
    for kind in [PageKind::Physics, PageKind::Graphics, PageKind::Static] {
        let open = Ace::found(LIVE);
        let mut ace = without_pages();
        ace.stall(119_992);
        match kind {
            PageKind::Physics => ace.physics = open.physics,
            PageKind::Graphics => ace.graphics = open.graphics,
            PageKind::Static => ace.static_page = open.static_page,
        }
        ace.step();
        close_pages(&mut ace);
        ace.stall(10_000);
        assert_eq!(ace.step().unrecognised, None, "{kind:?}");
    }
}

#[test]
fn no_pages_stays_unrecognised_until_ace_restarts_and_the_restart_starts_the_wait_again() {
    let open = Ace::found(LIVE);
    let mut ace = without_pages();
    ace.stall(120_004);
    assert_eq!(ace.step().unrecognised, Some(Unrecognised::NoPages));

    (ace.physics, ace.graphics, ace.static_page) = (open.physics, open.graphics, open.static_page);
    assert_eq!(ace.run(10_000), [Idle]);
    assert_eq!(ace.step().unrecognised, Some(Unrecognised::NoPages));

    ace.running = false;
    assert_eq!(ace.step().unrecognised, None);
    ace.running = true;
    close_pages(&mut ace);
    assert_eq!(ace.stall(119_996), [Idle]);
    assert_eq!(ace.step().unrecognised, None);
    assert_eq!(ace.step().unrecognised, Some(Unrecognised::NoPages));
}

/// Offsets in the physics page.
const ABS: usize = 252;

#[test]
fn an_implausible_frame_is_never_used_and_the_last_good_one_stands_in() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    // The counter moves, but only in frames that are skipped, so the telemetry isn't fresh.
    assert_eq!(ace.run(200), [Driving, Resuming]);
    ace.set_physics(ABS, 1.0_f32);
    assert_eq!(ace.run(400), [Driving]);

    // Nor is the first frame after going live.
    let mut ace = Ace::found(LIVE);
    ace.set_physics(ABS, 0.5_f32);
    assert_eq!(ace.run(400), [Resuming]);
}

#[test]
fn implausible_frames_for_just_under_1_s_do_not_stop_the_app() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    for _ in 0..1000 / 4 {
        ace.counter += 1;
        assert_eq!(ace.step().unrecognised, None, "at {:?}", ace.now);
    }
    ace.set_physics(ABS, 0.0_f32);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn implausible_frames_for_1_s_in_a_row_are_unrecognised() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    ace.run(1000);
    ace.counter += 1;
    let status = ace.step();
    assert_eq!(status.state, Idle);
    assert_eq!(
        status.unrecognised,
        Some(Unrecognised::Implausible(Implausible::Aid))
    );
    assert_eq!(
        status.unrecognised.unwrap().to_string(),
        "abs or tc isn't 0 or 1, for 1 s"
    );
}

#[test]
fn a_pause_breaks_a_run_of_implausible_frames() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    ace.run(600);
    ace.status = PAUSED;
    ace.run(100);
    ace.status = LIVE;
    ace.run(600);
    assert_eq!(ace.step().unrecognised, None);
}

/// Changes the made-up ACE's pages.
type Change = fn(&mut Ace);

/// Pairs of changes to plausible pages, one that only just passes and one that fails, with what
/// the failure is.
const VALUE_CHECKS: [(&str, Change, Change, Implausible); 15] = [
    (
        "abs",
        |ace| ace.set_physics(ABS, 1.0_f32),
        |ace| ace.set_physics(ABS, 0.99_f32),
        Implausible::Aid,
    ),
    (
        "tc",
        |ace| ace.set_physics(204, 1.0_f32),
        |ace| ace.set_physics(204, 1.01_f32),
        Implausible::Aid,
    ),
    (
        "velocity",
        |ace| ace.set_speeds(30.99, 30.0, 30.0),
        |ace| ace.set_speeds(31.01, 30.0, 30.0),
        Implausible::Speeds,
    ),
    (
        "localVelocity",
        |ace| ace.set_speeds(30.0, 29.01, 30.0),
        |ace| ace.set_speeds(30.0, 28.99, 30.0),
        Implausible::Speeds,
    ),
    (
        "speedKmh",
        |ace| ace.set_speeds(30.0, 30.0, 30.99),
        |ace| ace.set_speeds(30.0, 30.0, 31.01),
        Implausible::Speeds,
    ),
    (
        "speeds apart",
        |ace| ace.set_speeds(29.5, 30.0, 30.49),
        |ace| ace.set_speeds(29.5, 30.0, 30.51),
        Implausible::Speeds,
    ),
    (
        "gas",
        |ace| ace.set_physics(4, 1.0_f32),
        |ace| ace.set_physics(4, 1.01_f32),
        Implausible::Pedal,
    ),
    (
        "brake",
        |ace| ace.set_physics(8, 0.0_f32),
        |ace| ace.set_physics(8, -0.01_f32),
        Implausible::Pedal,
    ),
    (
        "reverse",
        |ace| ace.set_physics(16, 0),
        |ace| ace.set_physics(16, -1),
        Implausible::Gear,
    ),
    (
        "eleventh gear",
        |ace| ace.set_physics(16, 12),
        |ace| ace.set_physics(16, 13),
        Implausible::Gear,
    ),
    (
        "high rpm",
        |ace| ace.set_rpm(30_000),
        |ace| ace.set_rpm(30_001),
        Implausible::Rpm,
    ),
    (
        "negative rpm",
        |ace| ace.set_rpms(-2000, 0),
        |ace| ace.set_rpms(-2001, 0),
        Implausible::Rpm,
    ),
    (
        "rpm readings",
        |ace| ace.set_rpms(5000, 7000),
        |ace| ace.set_rpms(5000, 7001),
        Implausible::RpmReadings,
    ),
    (
        "long car name",
        |ace| ace.set_text_in_graphics(3086, &[b'W'; 32]),
        |ace| ace.set_text_in_graphics(3086, &[b'W'; 33]),
        Implausible::CarName,
    ),
    (
        "odd car name",
        |ace| ace.set_text_in_graphics(3086, "Citroën C3 ~".as_bytes()),
        |ace| ace.set_text_in_graphics(3086, b""),
        Implausible::CarName,
    ),
];

#[test]
fn each_value_check_skips_frames_that_fail_it() {
    for (name, pass, fail, implausible) in VALUE_CHECKS {
        let mut ace = Ace::found(LIVE);
        pass(&mut ace);
        assert_eq!(ace.run(400), [Resuming, Driving], "{name} only just passes");

        fail(&mut ace);
        assert_eq!(ace.run(996), [Driving, Resuming], "{name} fails");
        assert_eq!(ace.step().unrecognised, None, "{name} fails");
        ace.counter += 1;
        let status = ace.step();
        assert_eq!(
            status.unrecognised,
            Some(Unrecognised::Implausible(implausible)),
            "{name} fails for 1 s"
        );
    }
}

#[test]
fn a_car_name_with_a_control_character_is_not_text() {
    for name in [&b"Made-up\nGT3"[..], b"\x7f", b"\x01"] {
        let mut ace = Ace::found(LIVE);
        ace.set_text_in_graphics(3086, name);
        // The first frame after going live isn't checked.
        assert_eq!(ace.run(1004), [Resuming], "{name:?}");
        ace.counter += 1;
        let status = ace.step();
        assert_eq!(
            status.unrecognised,
            Some(Unrecognised::Implausible(Implausible::CarName)),
            "{name:?}"
        );
    }
}

#[test]
fn a_status_outside_0_to_3_for_1_s_is_unrecognised() {
    for status in [0, 3] {
        let mut ace = Ace::found(status);
        ace.run(2000);
        assert_eq!(ace.step().unrecognised, None, "status {status}");
    }
    for status in [-1, 4] {
        let mut ace = Ace::driving();
        ace.status = status;
        assert_eq!(ace.run(996), [Idle], "status {status}");
        assert_eq!(ace.step().unrecognised, None, "status {status}");
        assert_eq!(
            ace.step().unrecognised,
            Some(Unrecognised::Implausible(Implausible::Status)),
            "status {status}"
        );
    }
}

#[test]
fn a_speed_that_is_not_a_number_disagrees() {
    for speeds in [[f32::NAN, 30.0, 30.0], [30.0, 30.0, f32::INFINITY]] {
        let mut ace = Ace::found(LIVE);
        ace.set_speeds(speeds[0], speeds[1], speeds[2]);
        // The first frame after going live isn't checked.
        ace.run(1004);
        ace.counter += 1;
        let status = ace.step();
        assert_eq!(
            status.unrecognised,
            Some(Unrecognised::Implausible(Implausible::Speeds)),
            "{speeds:?}"
        );
    }
}

#[test]
fn the_last_frame_of_a_pause_is_not_checked_though_ace_resumes_with_it() {
    let mut ace = Ace::driving();
    ace.status = PAUSED;
    ace.run(1000);
    // The values fade during a pause, and the counter's last move can come in the same step as
    // the resume. It then stays still for 2 s while the values fade back in.
    ace.set_physics(ABS, 0.5_f32);
    ace.status = LIVE;
    ace.counter += 1;
    assert_eq!(ace.stall(2000), [Resuming]);
    ace.set_physics(ABS, 0.0_f32);
    assert_eq!(ace.run(400), [Driving]);
}

#[test]
fn a_counter_that_stops_on_an_implausible_frame_is_not_a_run_of_them() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    ace.run(4);
    assert_eq!(ace.stall(2000), [Driving, Resuming]);
    ace.set_physics(ABS, 0.0_f32);
    assert_eq!(ace.run(400), [Driving]);
    assert_eq!(ace.step().unrecognised, None);
}

#[test]
fn a_counter_that_stops_between_implausible_frames_starts_a_new_run() {
    let mut ace = Ace::driving();
    ace.set_physics(ABS, 0.5_f32);
    ace.run(4);
    ace.stall(2000);
    // The counter wasn't Driving while it was still, so this is the start of another run.
    for _ in 0..1000 / 4 {
        ace.counter += 1;
        assert_eq!(ace.step().unrecognised, None, "at {:?}", ace.now);
    }
    ace.counter += 1;
    assert!(ace.step().unrecognised.is_some());
}

#[test]
fn pages_left_behind_when_ace_closes_are_not_checked() {
    // Playback keeps the last pages when ACE closes, as a reader might before it lets go of them.
    let mut ace = Ace::driving();
    ace.set_versions(b"2.0", b"0.11");
    assert!(ace.step().unrecognised.is_some());

    ace.running = false;
    let closed = ace.step();
    assert_eq!(closed.unrecognised, None);
    assert_eq!(closed.untested_version, None);
}
