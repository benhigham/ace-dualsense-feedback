//! A made-up ACE, watched by the core every 4 ms.
//!
//! Its pages hold plausible values for a car driving along at 30 m/s in fourth gear, at the offsets
//! from the telemetry research. Tests change single values to make them fail a check.

use std::collections::BTreeSet;
use std::ops::Range;
use std::time::Duration;

use feedback_core::State::{self, Driving, Idle, Resuming};
use feedback_core::{
    Capabilities, Colour, ControllerFrame, Core, Pages, Resistance, Rumble, Settings, Status,
    Trigger, TriggerPositions,
};

/// Balanced's resistance, on both triggers.
pub const FULL: ControllerFrame = ControllerFrame {
    brake_trigger: Trigger::Resistance(Resistance {
        initial: 35,
        at_wall: 75,
        end: 100,
        wall: 85,
    }),
    throttle_trigger: Trigger::Resistance(Resistance {
        initial: 20,
        at_wall: 45,
        end: 60,
        wall: 90,
    }),
    lightbar: Colour {
        red: 0,
        green: 0,
        blue: 0,
    },
    rumble: Rumble { heavy: 0, light: 0 },
};

/// How long resistance takes to ease in or off.
const EASE: Duration = Duration::from_millis(300);

/// How long each event can be felt for after it stops, with a step to notice that it has and one to
/// spare.
pub const ABS_RELEASE: Duration = Duration::from_millis(108);
pub const WHEEL_LOCK_RELEASE: Duration = Duration::from_millis(143);
/// With the 100 ms that TC holds for.
pub const TC_RELEASE: Duration = Duration::from_millis(168);
pub const WHEELSPIN_RELEASE: Duration = Duration::from_millis(108);
/// With the 150 ms after an engine cut that the limiter stays active for.
pub const LIMITER_RELEASE: Duration = Duration::from_millis(258);

/// The made-up car's redline.
pub const REDLINE: u16 = 7000;

pub const REPLAY: i32 = 1;
pub const LIVE: i32 = 2;
pub const PAUSED: i32 = 3;

/// The sizes of ACE's mappings, which are its structs rounded up to whole memory pages.
const PHYSICS_SIZE: usize = 4096;
const GRAPHICS_SIZE: usize = 8192;
const STATIC_SIZE: usize = 4096;

/// Indexes of the triggers.
const BRAKE: usize = 0;
const THROTTLE: usize = 1;

pub struct Ace {
    core: Core,
    pub settings: Settings,
    /// Where the player's fingers have the triggers.
    pub positions: TriggerPositions,
    /// What the connection can do.
    pub capabilities: Capabilities,
    /// Until when the brake trigger and then the throttle trigger can pulse, because of what the
    /// pages have said so far.
    can_pulse_until: [Duration; 2],
    /// What came out of the last step.
    pub frame: ControllerFrame,
    idle: bool,
    /// When easing last started: the state became Idle or stopped being Idle, or a controller was
    /// connected.
    easing_since: Duration,
    pub now: Duration,
    pub running: bool,
    /// Written to the graphics page at each step.
    pub status: i32,
    /// Written to the physics page at each step.
    pub counter: i32,
    pub physics: Option<Vec<u8>>,
    pub graphics: Option<Vec<u8>>,
    pub static_page: Option<Vec<u8>>,
}

impl Ace {
    /// ACE as the app finds it, with its counter at some value the app hasn't seen before.
    pub fn found(status: i32) -> Self {
        let mut ace = Self {
            core: Core::default(),
            settings: Settings::default(),
            positions: TriggerPositions::default(),
            capabilities: Capabilities::ALL,
            can_pulse_until: [Duration::ZERO; 2],
            frame: ControllerFrame::default(),
            idle: true,
            easing_since: Duration::ZERO,
            now: Duration::ZERO,
            running: true,
            status,
            counter: 1000,
            physics: Some(vec![0; PHYSICS_SIZE]),
            graphics: Some(vec![0; GRAPHICS_SIZE]),
            static_page: Some(vec![0; STATIC_SIZE]),
        };
        ace.set_speeds(30.0, 30.0, 30.0);
        ace.set_physics(4, 0.6_f32); // gas
        ace.set_physics(16, 5); // gear: fourth, after reverse and neutral
        ace.set_rpm(5000);
        ace.set_physics(588, i32::from(REDLINE));
        ace.set_text_in_graphics(3086, b"Made-up GT3");
        ace.set_versions(b"1.0", b"0.10.1");
        ace
    }

    /// ACE after 400 ms of driving, when the counter has only just moved.
    pub fn driving() -> Self {
        let mut ace = Self::found(LIVE);
        assert_eq!(ace.run(400), [Resuming, Driving]);
        ace
    }

    /// The force the brake trigger is told to push back with, out of 255, if it's pulsing.
    pub fn brake_force(&self) -> Option<u8> {
        force(self.frame.brake_trigger)
    }

    /// As for `brake_force`, for the throttle trigger.
    pub fn throttle_force(&self) -> Option<u8> {
        force(self.frame.throttle_trigger)
    }

    pub fn set_physics(&mut self, offset: usize, value: impl Bytes) {
        set(self.physics.as_mut().unwrap(), offset, &value.bytes());
    }

    pub fn set_graphics(&mut self, offset: usize, value: impl Bytes) {
        set(self.graphics.as_mut().unwrap(), offset, &value.bytes());
    }

    /// The speed from `velocity`, `localVelocity` and `speedKmh`, in m/s.
    pub fn set_speeds(&mut self, velocity: f32, local_velocity: f32, speed_kmh: f32) {
        // Spread over the axes, so that only the length of each vector counts.
        let along = |speed: f32| [0.6 * speed, 0.0, -0.8 * speed];
        for (axis, value) in along(velocity).into_iter().enumerate() {
            self.set_physics(32 + 4 * axis, value);
        }
        for (axis, value) in along(local_velocity).into_iter().enumerate() {
            self.set_physics(568 + 4 * axis, value);
        }
        self.set_physics(28, speed_kmh * 3.6);
    }

    /// ACE's own brake value, which isn't the trigger's position, and whether ABS is working.
    pub fn set_braking(&mut self, brake: f32, abs: bool) {
        self.set_physics(8, brake);
        self.set_physics(252, f32::from(u8::from(abs)));
    }

    /// ACE's own throttle value, which isn't the trigger's position, and whether TC is working.
    pub fn set_throttle(&mut self, gas: f32, tc: bool) {
        self.set_physics(4, gas);
        self.set_physics(204, f32::from(u8::from(tc)));
    }

    /// The slip ratio of each wheel.
    pub fn set_slips(&mut self, slips: [f32; 4]) {
        for (wheel, slip) in slips.into_iter().enumerate() {
            self.set_physics(640 + 4 * wheel, slip);
        }
    }

    /// The same speed in all three places, in km/h.
    pub fn set_speed_kmh(&mut self, kmh: f32) {
        self.set_speeds(kmh / 3.6, kmh / 3.6, kmh / 3.6);
    }

    /// Both rpm readings, physics then graphics.
    pub fn set_rpms(&mut self, physics: i32, graphics: u16) {
        self.set_physics(20, physics);
        self.set_graphics(40, graphics);
    }

    pub fn set_rpm(&mut self, rpm: u16) {
        self.set_rpms(rpm.into(), rpm);
    }

    /// Writes zero-terminated text, as ACE does.
    pub fn set_text_in_graphics(&mut self, offset: usize, text: &[u8]) {
        set(
            self.graphics.as_mut().unwrap(),
            offset,
            &[text, &[0]].concat(),
        );
    }

    /// `sm_version` and `ac_evo_version`, which are each 15 bytes.
    pub fn set_versions(&mut self, format: &[u8], game: &[u8]) {
        let page = self.static_page.as_mut().unwrap();
        for (offset, text) in [(0, format), (15, game)] {
            page[offset..offset + 15].fill(0);
            set(page, offset, text);
        }
    }

    /// Connects another controller, whose triggers are loose.
    pub fn connect_controller(&mut self) {
        self.core.controller_connected();
        self.easing_since = self.now;
    }

    /// Steps the core with the pages as they are, then moves the clock on.
    pub fn step(&mut self) -> Status {
        if let Some(physics) = &mut self.physics {
            set(physics, 0, &self.counter.to_le_bytes());
        }
        if let Some(graphics) = &mut self.graphics {
            set(graphics, 4, &self.status.to_le_bytes());
        }
        let (physics, graphics) = (self.physics.take(), self.graphics.take());
        let status = self.step_with(physics.as_deref(), graphics.as_deref());
        (self.physics, self.graphics) = (physics, graphics);
        status
    }

    /// Whatever else a test is about, the resistance should have settled 0.3 s after the state
    /// becomes Idle or stops being Idle, or a controller is connected, so every step checks that
    /// too. An event can change it, and so can a gain.
    pub fn step_with(&mut self, physics: Option<&[u8]>, graphics: Option<&[u8]>) -> Status {
        let pages = Pages {
            ace_running: self.running,
            physics,
            graphics,
            static_page: self.static_page.as_deref(),
        };
        let (status, frame) = (self.core).step(
            self.now,
            &pages,
            self.positions,
            self.capabilities,
            &self.settings,
        );
        self.frame = frame;
        if let Some(page) = physics {
            let set =
                |bytes: Range<usize>| page.get(bytes).is_some_and(|b| b.iter().any(|&b| b != 0));
            let (abs, tc, slip) = (set(252..256), set(204..208), set(640..656));
            let int = |at: usize| Some(i32::from_le_bytes(*page.get(at..)?.first_chunk()?));
            let cut = (int(20).zip(int(588)))
                .is_some_and(|(rpm, redline)| redline > 0 && rpm >= redline - 30);
            for (happening, trigger, release) in [
                (abs, BRAKE, ABS_RELEASE),
                (slip, BRAKE, WHEEL_LOCK_RELEASE),
                (tc, THROTTLE, TC_RELEASE),
                (slip, THROTTLE, WHEELSPIN_RELEASE),
                (cut, THROTTLE, LIMITER_RELEASE),
            ] {
                if happening {
                    let until = &mut self.can_pulse_until[trigger];
                    *until = (*until).max(self.now + release);
                }
            }
        }
        let idle = status.state == Idle;
        if idle != self.idle {
            self.idle = idle;
            self.easing_since = self.now;
        }
        if self.now - self.easing_since >= EASE {
            let mut settled = match idle {
                true => ControllerFrame::default(),
                false => ControllerFrame {
                    brake_trigger: Trigger::Resistance(self.settings.preset.brake_resistance),
                    throttle_trigger: Trigger::Resistance(self.settings.preset.throttle_resistance),
                    ..ControllerFrame::default()
                },
            };
            let gains = self.settings.gains;
            if self.now <= self.can_pulse_until[BRAKE] || gains.brake_resistance != 100 {
                settled.brake_trigger = frame.brake_trigger;
            }
            if self.now <= self.can_pulse_until[THROTTLE] || gains.throttle_resistance != 100 {
                settled.throttle_trigger = frame.throttle_trigger;
            }
            assert_eq!(frame, settled, "at {:?}", self.now);
        }
        self.now += Duration::from_millis(4);
        status
    }

    /// Steps for `ms` with the counter moving every time. Returns each state it went through.
    pub fn run(&mut self, ms: u32) -> Vec<State> {
        self.steps(ms, 1)
    }

    /// Steps for `ms` with the counter still. Returns each state it went through.
    pub fn stall(&mut self, ms: u32) -> Vec<State> {
        self.steps(ms, 0)
    }

    fn steps(&mut self, ms: u32, counter_change: i32) -> Vec<State> {
        let mut states: Vec<_> = (0..ms / 4)
            .map(|_| {
                self.counter += counter_change;
                self.step().state
            })
            .collect();
        states.dedup();
        states
    }
}

/// Counts the beats over the next 10 s of an event, and the steps out of 2500 that push back with
/// `pushing_back`. Start partway through a beat, so that none is cut in two.
pub fn count_beats(
    ace: &mut Ace,
    force: impl Fn(&Ace) -> Option<u8>,
    pushing_back: u8,
) -> (usize, usize) {
    let steps: Vec<_> = (0..2500)
        .map(|_| {
            ace.run(4);
            force(ace) == Some(pushing_back)
        })
        .collect();
    let beats = steps.windows(2).filter(|pair| !pair[0] && pair[1]).count();
    (beats, steps.into_iter().filter(|&pushing| pushing).count())
}

/// Each force over a second of an event that has settled, or `None` for held resistance.
pub fn settled_forces(ace: &mut Ace, force: impl Fn(&Ace) -> Option<u8>) -> BTreeSet<Option<u8>> {
    ace.run(200);
    (0..250)
        .map(|_| {
            ace.run(4);
            force(ace)
        })
        .collect()
}

fn force(trigger: Trigger) -> Option<u8> {
    match trigger {
        Trigger::Force(force) => Some(force),
        Trigger::Off | Trigger::Resistance(_) | Trigger::Vibration { .. } => None,
    }
}

fn set(page: &mut [u8], offset: usize, bytes: &[u8]) {
    page[offset..offset + bytes.len()].copy_from_slice(bytes);
}

/// A value as ACE stores it.
pub trait Bytes {
    fn bytes(&self) -> Vec<u8>;
}

impl Bytes for i32 {
    fn bytes(&self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

impl Bytes for u16 {
    fn bytes(&self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

impl Bytes for f32 {
    fn bytes(&self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}
