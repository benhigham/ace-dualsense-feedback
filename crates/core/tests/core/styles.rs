//! Each event in the styles it offers, with and without the force mode, from made-up pages.

use std::collections::BTreeSet;
use std::time::Duration;

use feedback_core::{
    AidStyle, Capabilities, ControllerFrame, LimiterStyle, Resistance, Settings, SlipStyle, Trigger,
};

use crate::ace::{Ace, FULL, REDLINE};

/// Every event that has its own frequency.
const STEADY: [Event; 4] = [Event::Abs, Event::WheelLock, Event::Tc, Event::Wheelspin];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Abs,
    WheelLock,
    Tc,
    Wheelspin,
}

impl Event {
    /// In Hz, as in the spec.
    fn frequency(self) -> u8 {
        match self {
            Self::Abs => 16,
            Self::WheelLock => 8,
            Self::Tc => 25,
            Self::Wheelspin => 20,
        }
    }

    /// Makes it happen as strongly as it can.
    fn start(self, ace: &mut Ace) {
        match self {
            Self::Abs => ace.set_braking(1.0, true),
            Self::WheelLock => self.slip(ace, 1.0),
            Self::Tc => ace.set_throttle(1.0, true),
            Self::Wheelspin => self.slip(ace, 1.0),
        }
    }

    /// Has a wheel lock or spin by this much.
    fn slip(self, ace: &mut Ace, slip: f32) {
        let slip = match self {
            Self::WheelLock => -slip,
            _ => slip,
        };
        match self {
            Self::WheelLock => ace.set_braking(1.0, false),
            _ => ace.set_throttle(1.0, false),
        }
        ace.set_slips([slip, 0.0, 0.0, 0.0]);
    }

    /// Its trigger in a frame.
    fn trigger(self, frame: &ControllerFrame) -> Trigger {
        match self {
            Self::Abs | Self::WheelLock => frame.brake_trigger,
            Self::Tc | Self::Wheelspin => frame.throttle_trigger,
        }
    }

    /// Its trigger at each step for `ms`.
    fn run(self, ace: &mut Ace, ms: u32) -> Vec<Trigger> {
        (0..ms / 4)
            .map(|_| {
                ace.run(4);
                self.trigger(&ace.frame)
            })
            .collect()
    }

    /// The trigger's held curve.
    fn held(self) -> Trigger {
        self.trigger(&FULL)
    }
}

/// Driving with both triggers 60% pressed, where the resistance is 161 and 93 out of 255.
fn driving(change: impl FnOnce(&mut Settings)) -> Ace {
    let mut ace = Ace::driving();
    ace.positions.brake = 0.6;
    ace.positions.throttle = 0.6;
    change(&mut ace.settings);
    ace
}

fn all_burst(settings: &mut Settings) {
    settings.preset.abs.style = AidStyle::Burst;
    settings.preset.wheel_lock.style = SlipStyle::Burst;
    settings.preset.tc.style = AidStyle::Burst;
    settings.preset.wheelspin.style = SlipStyle::Burst;
    settings.preset.limiter.style = LimiterStyle::Burst;
}

fn all_vibration(settings: &mut Settings) {
    settings.preset.abs.style = AidStyle::Vibration;
    settings.preset.wheel_lock.style = SlipStyle::Vibration;
    settings.preset.tc.style = AidStyle::Vibration;
    settings.preset.wheelspin.style = SlipStyle::Vibration;
}

fn all_drop(settings: &mut Settings) {
    settings.preset.wheel_lock.style = SlipStyle::ResistanceDrop;
    settings.preset.wheelspin.style = SlipStyle::ResistanceDrop;
}

/// The same trigger for how many steps in a row, for each time it changes.
fn runs(triggers: &[Trigger]) -> Vec<(Trigger, usize)> {
    (triggers.chunk_by(|a, b| a == b))
        .map(|run| (run[0], run.len()))
        .collect()
}

const FULL_BURST: Trigger = Trigger::Vibration {
    amplitude: 8,
    frequency: 60,
};

/// Checks that an event bursts for 20 ms in each beat and has the held curve in between.
fn check_bursts(event: Event, ace: &mut Ace) {
    event.start(ace);
    ace.run(200);
    let triggers = event.run(ace, 10_000);
    let runs = runs(&triggers);
    let bursts = (runs.iter())
        .filter(|(trigger, _)| *trigger == FULL_BURST)
        .count();
    let expected = 10 * usize::from(event.frequency());
    assert!(bursts.abs_diff(expected) <= 1, "{event:?}: {bursts} bursts");
    // The first and last can be cut short.
    for (trigger, steps) in &runs[1..runs.len() - 1] {
        match *trigger {
            FULL_BURST => assert!((5..=6).contains(steps), "{event:?}: {steps} steps"),
            other => assert_eq!(other, event.held(), "{event:?}"),
        }
    }
}

#[test]
fn a_burst_lasts_20_ms_in_each_beat_with_the_held_curve_in_between() {
    for event in STEADY {
        check_bursts(event, &mut driving(all_burst));
    }
}

#[test]
fn a_burst_starts_with_the_event_and_grows_as_it_fades_in() {
    let mut ace = driving(all_burst);
    Event::Abs.start(&mut ace);
    let vibration = |amplitude| Trigger::Vibration {
        amplitude,
        frequency: 60,
    };
    // ABS fades in over 30 ms, so by 4 ms it's at 13% of 8.
    let first = Event::Abs.run(&mut ace, 24);
    assert_eq!(
        first,
        [
            Event::Abs.held(),
            vibration(1),
            vibration(2),
            vibration(3),
            vibration(4),
            Event::Abs.held(),
        ]
    );
}

#[test]
fn a_burst_follows_its_own_settings() {
    let mut ace = driving(|settings| {
        all_burst(settings);
        let burst = &mut settings.preset.abs.steady.burst;
        burst.amplitude = 50;
        burst.duration = Duration::from_millis(32);
        burst.frequency = 90;
    });
    Event::Abs.start(&mut ace);
    ace.run(200);
    let runs = runs(&Event::Abs.run(&mut ace, 1000));
    for (trigger, steps) in &runs[1..runs.len() - 1] {
        if *trigger != Event::Abs.held() {
            let expected = Trigger::Vibration {
                amplitude: 4,
                frequency: 90,
            };
            assert_eq!(*trigger, expected);
            assert!((8..=9).contains(steps), "{steps} steps");
        }
    }
}

#[test]
fn vibration_is_at_the_events_frequency_without_a_break() {
    for event in STEADY {
        let mut ace = driving(all_vibration);
        event.start(&mut ace);
        ace.run(200);
        let expected = Trigger::Vibration {
            // 90% of 8.
            amplitude: 7,
            frequency: event.frequency(),
        };
        assert_eq!(runs(&event.run(&mut ace, 1000)), [(expected, 250)]);
    }
}

#[test]
fn vibration_fades_out_until_the_held_curve_is_back() {
    let mut ace = driving(all_vibration);
    Event::Abs.start(&mut ace);
    ace.run(200);
    ace.set_braking(1.0, false);
    let amplitudes: Vec<_> = (Event::Abs.run(&mut ace, 108).iter())
        .map(|trigger| match *trigger {
            Trigger::Vibration { amplitude, .. } => amplitude,
            other => {
                assert_eq!(other, Event::Abs.held());
                0
            }
        })
        .collect();
    assert!(amplitudes.is_sorted_by(|a, b| a >= b), "{amplitudes:?}");
    assert_eq!(BTreeSet::from_iter(amplitudes), BTreeSet::from_iter(0..=7));
}

#[test]
fn an_event_too_weak_for_the_lowest_amplitude_keeps_the_held_curve() {
    // Half a step of 8 is 6.25%, which 90% vibration gets to when the event is at 6.9%.
    for (event, too_weak, enough) in [
        (Event::WheelLock, 0.332, 0.337),
        (Event::Wheelspin, 0.226, 0.23),
    ] {
        for (change, too_weak) in [
            (all_vibration as fn(&mut Settings), too_weak),
            // The bursts' 100% gets there a little earlier.
            (all_burst, too_weak - 0.004),
        ] {
            for (slip, felt) in [(too_weak, false), (enough, true)] {
                let mut ace = driving(change);
                event.slip(&mut ace, slip);
                ace.run(200);
                let triggers = event.run(&mut ace, 1000);
                let vibrates = (triggers.iter()).any(|trigger| *trigger != event.held());
                assert_eq!(vibrates, felt, "{event:?} at {slip}");
                assert!(!triggers.contains(&Trigger::Off), "{event:?} at {slip}");
            }
        }
    }
}

/// The throttle trigger at each step for `ms`, with the rpm this far below the redline.
fn run_below(ace: &mut Ace, below: u16, ms: u32) -> Vec<Trigger> {
    ace.set_rpm(REDLINE - below);
    (0..ms / 4)
        .map(|_| {
            ace.run(4);
            ace.frame.throttle_trigger
        })
        .collect()
}

/// The throttle trigger at each step of 50 cuts, which start 28 ms apart, as in the AMG.
fn run_cuts(ace: &mut Ace, cut_ms: u32) -> Vec<Trigger> {
    (0..50)
        .flat_map(|_| {
            let mut triggers = run_below(ace, 0, cut_ms);
            triggers.extend(run_below(ace, 35, 28 - cut_ms));
            triggers
        })
        .collect()
}

/// Whether each run of vibration in a row lasts this many steps, with the held curve in between.
fn check_limiter_bursts(triggers: &[Trigger], bursts: usize, steps: usize) {
    let is_burst = |trigger: &Trigger| matches!(trigger, Trigger::Vibration { frequency: 60, .. });
    let lengths: Vec<_> = (triggers.chunk_by(|a, b| is_burst(a) == is_burst(b)))
        .filter(|run| {
            assert!(is_burst(&run[0]) || run.iter().all(|t| *t == FULL.throttle_trigger));
            is_burst(&run[0])
        })
        .map(<[_]>::len)
        .collect();
    assert_eq!(lengths, vec![steps; bursts]);
}

#[test]
fn a_limiter_burst_lasts_at_least_15_ms_however_short_the_cut() {
    // The AMG cuts for about 12 ms, 35 times a second. The first burst counts too, even though it
    // takes a step to fade in.
    for cut_ms in [4, 8, 12] {
        let mut ace = driving(all_burst);
        ace.set_throttle(1.0, false);
        let triggers = run_cuts(&mut ace, cut_ms);
        check_limiter_bursts(&triggers, 50, 4);
        assert_eq!(triggers.last(), Some(&FULL.throttle_trigger));
        assert!(triggers.contains(&FULL_BURST));
    }
}

#[test]
fn a_limiter_burst_lasts_at_least_15_ms_from_when_it_is_strong_enough_to_feel() {
    // Between cuts, the limiter fades until it's too weak for the lowest amplitude.
    let mut ace = driving(all_burst);
    ace.set_throttle(1.0, false);
    run_below(&mut ace, 0, 40);
    run_below(&mut ace, 172, 120);
    let mut triggers = run_below(&mut ace, 0, 12);
    triggers.extend(run_below(&mut ace, 35, 40));
    check_limiter_bursts(&triggers, 1, 4);

    // A weak burst takes longer to get there.
    let mut ace = driving(|settings| {
        all_burst(settings);
        settings.preset.limiter.burst.amplitude = 30;
    });
    ace.set_throttle(1.0, false);
    let mut triggers = run_below(&mut ace, 0, 12);
    triggers.extend(run_below(&mut ace, 35, 40));
    check_limiter_bursts(&triggers, 1, 4);
}

#[test]
fn a_limiter_burst_lasts_as_long_as_a_longer_cut() {
    let mut ace = driving(all_burst);
    ace.set_throttle(1.0, false);
    run_below(&mut ace, 0, 40);
    run_below(&mut ace, 35, 40);
    let mut triggers = run_below(&mut ace, 0, 40);
    triggers.extend(run_below(&mut ace, 35, 40));
    check_limiter_bursts(&triggers, 1, 10);
}

#[test]
fn a_resistance_drop_follows_slip_up_to_its_set_share() {
    // The resistance is 161 on the brake and 93 on the throttle.
    for (event, slip, depth, expected) in [
        (Event::WheelLock, 0.55, 100, 81),
        (Event::WheelLock, 0.8, 100, 0),
        (Event::WheelLock, 1.0, 50, 81),
        (Event::Wheelspin, 0.4, 100, 47),
        (Event::Wheelspin, 0.6, 100, 0),
        (Event::Wheelspin, 5.0, 50, 47),
    ] {
        let mut ace = driving(|settings| {
            all_drop(settings);
            settings.preset.wheel_lock.drop_depth = depth;
            settings.preset.wheelspin.drop_depth = depth;
        });
        event.slip(&mut ace, slip);
        ace.run(200);
        // It never beats.
        assert_eq!(
            runs(&event.run(&mut ace, 1000)),
            [(Trigger::Force(expected), 250)],
            "{event:?} at {slip}"
        );
    }
}

#[test]
fn resistance_fades_back_in_as_grip_returns() {
    // Wheel lock takes 135 ms, and wheelspin 100. The step that notices the grip makes one more.
    for (event, steps) in [(Event::WheelLock, 34), (Event::Wheelspin, 25)] {
        let [switched_off, _] = without_force_mode(all_drop);
        for mut ace in [driving(all_drop), switched_off] {
            event.start(&mut ace);
            ace.run(200);
            event.slip(&mut ace, 0.0);
            let triggers = event.run(&mut ace, 144);
            let forces: Vec<_> = triggers.iter().map(|t| t.force_at(0.6)).collect();
            assert!(forces.is_sorted(), "{event:?}: {forces:?}");
            assert_eq!(forces[0], 0.0, "{event:?}");
            let fading = triggers.iter().filter(|t| **t != event.held()).count();
            assert!(fading.abs_diff(steps) <= 1, "{event:?}: {fading} steps");
        }
    }
}

/// Both ways to be without the force mode.
fn without_force_mode(change: impl Fn(&mut Settings)) -> [Ace; 2] {
    let switched_off = driving(|settings| {
        change(settings);
        settings.force_mode = false;
    });
    let mut not_there = driving(&change);
    not_there.capabilities = Capabilities { force_mode: false };
    [switched_off, not_there]
}

#[test]
fn without_the_force_mode_a_resistance_drop_changes_the_held_curve() {
    for mut ace in without_force_mode(all_drop) {
        Event::WheelLock.slip(&mut ace, 0.55);
        ace.run(200);
        // Half of Balanced's.
        let expected = Trigger::Resistance(Resistance {
            initial: 18,
            at_wall: 38,
            end: 50,
            wall: 85,
        });
        assert_eq!(
            runs(&Event::WheelLock.run(&mut ace, 1000)),
            [(expected, 250)]
        );
    }
}

#[test]
fn without_the_force_mode_abs_and_tc_pulses_play_as_bursts() {
    for event in [Event::Abs, Event::Tc] {
        for mut ace in without_force_mode(|_| {}) {
            check_bursts(event, &mut ace);
        }
    }
}

#[test]
fn without_the_force_mode_wheel_lock_and_wheelspin_pulses_play_as_vibration() {
    for event in [Event::WheelLock, Event::Wheelspin] {
        for mut ace in without_force_mode(|_| {}) {
            event.start(&mut ace);
            ace.run(200);
            let expected = Trigger::Vibration {
                amplitude: 7,
                frequency: event.frequency(),
            };
            assert_eq!(runs(&event.run(&mut ace, 1000)), [(expected, 250)]);
        }
    }
}

#[test]
fn without_the_force_mode_the_limiters_pulses_play_as_bursts() {
    for mut ace in without_force_mode(|_| {}) {
        ace.set_throttle(1.0, false);
        let triggers = run_cuts(&mut ace, 12);
        check_limiter_bursts(&triggers, 50, 4);
        assert!(triggers.contains(&FULL_BURST));
    }
}

#[test]
fn a_fallback_ignores_the_settings_of_the_style_it_borrows() {
    for mut ace in without_force_mode(|settings| settings.preset.abs.steady.burst.amplitude = 10) {
        check_bursts(Event::Abs, &mut ace);
    }
}

#[test]
fn pulses_come_back_with_the_force_mode_without_a_jump_in_the_beat() {
    for event in STEADY {
        let mut switched = driving(|settings| settings.force_mode = false);
        let mut always = driving(|_| {});
        for ace in [&mut switched, &mut always] {
            event.start(ace);
            ace.run(210);
        }
        assert!(!matches!(event.trigger(&switched.frame), Trigger::Force(_)));
        switched.settings.force_mode = true;
        let triggers = event.run(&mut switched, 400);
        assert_eq!(triggers, event.run(&mut always, 400), "{event:?}");
        assert!(triggers.iter().all(|t| matches!(t, Trigger::Force(_))));
    }
}

#[test]
fn the_limiters_pulses_come_back_with_the_force_mode() {
    let mut switched = driving(|settings| settings.force_mode = false);
    let mut always = driving(|_| {});
    for ace in [&mut switched, &mut always] {
        ace.set_throttle(1.0, false);
        run_cuts(ace, 12);
    }
    switched.settings.force_mode = true;
    let triggers = run_cuts(&mut switched, 12);
    assert_eq!(triggers, run_cuts(&mut always, 12));
    assert!(triggers.iter().all(|t| matches!(t, Trigger::Force(_))));
}

#[test]
fn without_the_force_mode_nothing_ever_uses_it() {
    for change in [|_: &mut Settings| {}, all_burst, all_vibration, all_drop] {
        for mut ace in without_force_mode(change) {
            for event in STEADY {
                event.start(&mut ace);
                for below in [0, 35].repeat(20) {
                    run_below(&mut ace, below, 12);
                    assert_eq!([ace.brake_force(), ace.throttle_force()], [None, None]);
                }
            }
        }
    }
}
