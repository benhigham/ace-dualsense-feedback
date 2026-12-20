//! PROTOTYPE. The app's state with a fake ACE and a fake controller. Shared by the three variants.

use crate::model::*;
use eframe::egui::{Color32, Context};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    NoController,
    Waiting,
    Connected,
    Driving,
    Untested,
    Unrecognised,
}
impl Status {
    pub const ALL: [Status; 6] = [Status::NoController, Status::Waiting, Status::Connected, Status::Driving, Status::Untested, Status::Unrecognised];
    pub fn title(self) -> &'static str {
        match self {
            Status::NoController => "Controller not found",
            Status::Waiting => "Waiting for ACE",
            Status::Connected => "Ready",
            Status::Driving => "Driving",
            Status::Untested => "Driving (new ACE version)",
            Status::Unrecognised => "This version of ACE isn't supported yet",
        }
    }
    pub fn detail(self) -> &'static str {
        match self {
            Status::NoController => "Plug in a DualSense by USB. Bluetooth isn't supported.",
            Status::Waiting => "Start Assetto Corsa EVO and this app will connect by itself.",
            Status::Connected => "ACE is running. You'll feel the car once you're on track.",
            Status::Driving => "You should feel the car through the controller.",
            Status::Untested => "ACE has updated to 0.11.0, which this app hasn't been tested with. Everything is on. If something feels wrong, tell us.",
            Status::Unrecognised => "An ACE update changed how it shares driving data, so the controller effects are off. Check for a new version of this app.",
        }
    }
    pub fn color(self) -> Color32 {
        match self {
            Status::NoController | Status::Unrecognised => RED,
            Status::Waiting => Color32::from_rgb(130, 138, 152),
            Status::Connected => ACCENT,
            Status::Driving => GREEN,
            Status::Untested => AMBER,
        }
    }
    pub fn driving(self) -> bool {
        matches!(self, Status::Driving | Status::Untested)
    }
}

pub const ACCENT: Color32 = Color32::from_rgb(110, 168, 254);
pub const AMBER: Color32 = Color32::from_rgb(240, 180, 60);
pub const GREEN: Color32 = Color32::from_rgb(80, 200, 120);
pub const RED: Color32 = Color32::from_rgb(240, 90, 80);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum What {
    Effect(usize),
    Scenario(usize),
}
pub struct Play {
    pub what: What,
    pub t: f32,
    pub waiting: bool,
    pub looped: bool,
    /// Seconds left to pick the controller up.
    pub count: f32,
    /// Finished: let go, then squeeze to feel it again.
    pub rearm: bool,
    wait_t: f32,
}

pub enum Dialog {
    SaveAs(String),
    Rename(String),
    Delete,
    Imported,
    /// Seconds since the force mode test opened, and whether it has finished.
    ForceTest(f32),
}

pub struct Core {
    pub status: Status,
    pub gains: [f32; 5],
    pub presets: Vec<Preset>,
    pub cur: usize,
    pub play: Option<Play>,
    pub first_run: bool,
    pub dialog: Option<Dialog>,
    pub toast: Option<(String, f32)>,
    // App settings.
    pub haptics: bool,
    pub exclusive: bool,
    pub force: bool,
    pub connected_color: Color32,
    pub recording: bool,
    pub tray_on_close: bool,
    pub with_windows: bool,
    // The fake controller.
    pub held: [f32; 2],
    pub auto_hold: bool,
    pub hold: [bool; 2],
    pub firmware_has_force: bool,
    pub drive_t: f32,
    /// The trigger drawing being pressed with the mouse.
    pub press: [Option<f32>; 2],
    /// The setting being explained, and whether there is room to do it beside the settings.
    pub explain: Option<(usize, usize)>,
    pub wide: bool,
}

impl Core {
    pub fn new() -> Self {
        Core {
            status: Status::Connected,
            gains: [100.0; 5],
            presets: presets(),
            cur: 0,
            play: None,
            first_run: false,
            dialog: None,
            toast: None,
            haptics: true,
            exclusive: true,
            force: true,
            connected_color: Color32::from_rgb(20, 40, 90),
            recording: false,
            tray_on_close: true,
            with_windows: false,
            held: [0.0; 2],
            auto_hold: true,
            hold: [false; 2],
            firmware_has_force: true,
            drive_t: 0.0,
            press: [None; 2],
            explain: None,
            wide: false,
        }
    }
    pub fn preset(&self) -> &Preset {
        &self.presets[self.cur]
    }
    pub fn now(&mut self) -> &mut Comp {
        &mut self.presets[self.cur].now
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), 3.5));
    }
    pub fn reset(&mut self) {
        let p = &mut self.presets[self.cur];
        p.now = p.orig.clone();
    }

    /// Why a test can't run now, if it can't.
    pub fn no_test(&self) -> Option<&'static str> {
        match self.status {
            Status::NoController => Some("Plug in the controller first"),
            s if s.driving() => Some("Tests are off while you're driving"),
            _ => None,
        }
    }
    pub fn playing(&self, w: What) -> bool {
        self.play.as_ref().is_some_and(|p| p.what == w)
    }
    pub fn toggle(&mut self, w: What, looped: bool) {
        self.play = if self.playing(w) || self.no_test().is_some() { None } else { Some(Play { what: w, t: 0.0, waiting: true, looped, count: 0.0, rearm: false, wait_t: 0.0 }) };
        self.held = [0.0; 2];
        // Squeezing a trigger shows the controller is in hand. Without one, count down.
        if self.needs() == [false; 2] && w != What::Effect(LIGHTS) && let Some(p) = &mut self.play {
            p.count = 3.0;
        }
    }
    /// Which triggers the running test needs held.
    pub fn needs(&self) -> [bool; 2] {
        match self.play.as_ref().map(|p| p.what) {
            Some(What::Effect(e)) => [EFFECTS[e].output == Output::Brake, EFFECTS[e].output == Output::Throttle],
            Some(What::Scenario(s)) => SCENARIOS[s].hold,
            None => [false; 2],
        }
    }

    pub fn tick(&mut self, ctx: &Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.drive_t += dt;
        if self.no_test().is_some() {
            self.play = None;
        }
        let needs = self.needs();
        let waited = self.play.as_ref().map_or(0.0, |p| p.wait_t);
        for i in 0..2 {
            if let Some(x) = self.press[i].take() {
                self.held[i] = x;
                continue;
            }
            let down = self.hold[i] || (self.auto_hold && needs[i] && waited > 1.4);
            self.held[i] = (self.held[i] + if down { dt * 5.0 } else { -dt * 6.0 }).clamp(0.0, 1.0);
        }
        let ready = (0..2).all(|i| !needs[i] || self.held[i] > 0.4);
        if let Some(p) = &mut self.play {
            p.count = (p.count - dt).max(0.0);
            p.rearm &= self.held[0].max(self.held[1]) > 0.1;
            let ready = ready && p.count <= 0.0 && !p.rearm;
            p.waiting = !ready;
            p.wait_t += dt;
            if ready {
                p.t += dt;
                if let What::Scenario(s) = p.what
                    && p.t > SCENARIOS[s].secs
                {
                    (p.t, p.wait_t) = (0.0, 0.0);
                    if !p.looped {
                        p.rearm = needs != [false; 2];
                        p.count = if p.rearm { 0.0 } else { 1.5 };
                    }
                }
            }
        }
        if let Some((_, t)) = &mut self.toast {
            *t -= dt;
            if *t < 0.0 {
                self.toast = None;
            }
        }
        if let Some(Dialog::ForceTest(t)) = &mut self.dialog {
            *t += dt;
        }
        if self.play.is_some() || self.status.driving() || self.toast.is_some() || matches!(self.dialog, Some(Dialog::ForceTest(_))) || self.held != [0.0; 2] {
            ctx.request_repaint();
        }
    }

    /// How strongly an effect is playing now, 0 to 1, before its own strength.
    pub fn live(&self, e: usize) -> f32 {
        if !self.preset().now.on[e] || self.gains[EFFECTS[e].gain] <= 0.0 {
            return 0.0;
        }
        if self.status.driving() {
            let total: f32 = SCENARIOS.iter().take(8).map(|s| s.secs).sum();
            let mut t = self.drive_t % total;
            for s in &SCENARIOS {
                if t < s.secs {
                    return at(s, e, t);
                }
                t -= s.secs;
            }
            return 0.0;
        }
        match &self.play {
            Some(p) if !p.waiting => match p.what {
                What::Scenario(s) => at(&SCENARIOS[s], e, p.t),
                What::Effect(x) if x == e => match e {
                    BRAKE_W | THROTTLE_W | ROAD => 1.0,
                    SHIFT | HIT => (1.0 - (p.t % 1.6) / if e == HIT { 0.7 } else { 0.15 }).max(0.0),
                    LIGHTS | ENGINE => ((p.t % 3.5) / 2.5).min(1.0),
                    _ => env(p.t % 2.2, 0.1, 1.6),
                },
                _ => 0.0,
            },
            _ => 0.0,
        }
    }
    pub fn lightbar(&self) -> Color32 {
        if matches!(self.status, Status::NoController | Status::Waiting) && self.play.is_none() {
            return Color32::from_rgb(25, 27, 32);
        }
        let l = self.live(LIGHTS);
        if l <= 0.0 {
            return if self.status == Status::Waiting { Color32::from_rgb(25, 27, 32) } else { self.connected_color };
        }
        self.light_at(60.0 + 40.0 * l)
    }
    /// The light at a share of the redline.
    pub fn light_at(&self, rpm: f32) -> Color32 {
        let c = &self.preset().now;
        let v = &c.vals[LIGHTS];
        let base = if rpm < v[0] { Color32::from_rgb(25, 27, 32) } else if rpm < v[1] { c.colors[0] } else if rpm < v[2] { c.colors[1] } else { c.colors[2] };
        let base = if rpm >= v[3] && (self.drive_t * 8.0).fract() < 0.5 { Color32::from_rgb(25, 27, 32) } else { base };
        base.gamma_multiply((self.gains[4] / 100.0).min(1.0))
    }
    /// Haptics and rumble are the same gain, named for the one in use.
    pub fn gain_name(&self, g: usize) -> &'static str {
        if g == 3 && !self.haptics { "Rumble" } else { GAINS[g].0 }
    }
    /// The style an effect really plays with, when the force mode is off.
    pub fn fallback(&self, e: usize) -> Option<&'static str> {
        (!self.force && self.preset().now.style[e] == Style::Pulse).then(|| if matches!(e, LOCK | SPIN) { "vibration" } else { "bursts" })
    }
}

fn env(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / 0.12).clamp(0.0, 1.0) * ((b - t) / 0.2).clamp(0.0, 1.0)
}
fn at(s: &Scenario, e: usize, t: f32) -> f32 {
    s.events
        .iter()
        .filter(|ev| ev.0 == e)
        .map(|&(_, a, b, l)| if b - a < 0.2 { if t >= a { (1.0 - (t - a) / 0.25).clamp(0.0, 1.0) * l } else { 0.0 } } else if e == ENGINE || e == LIGHTS { if t >= a && t < b { (t - a) / (b - a) * l } else { 0.0 } } else { env(t, a, b) * l })
        .fold(0.0, f32::max)
}
