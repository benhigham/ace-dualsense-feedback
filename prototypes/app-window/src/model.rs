//! PROTOTYPE. What there is to show, from issue #16: effects, their settings, presets, gains and
//! scenarios. All values are in memory. Nothing here talks to ACE or a controller.

use eframe::egui::Color32;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Output {
    Brake,
    Throttle,
    Lightbar,
    Grips,
}
pub const OUTPUTS: [(Output, &str); 4] = [
    (Output::Brake, "Brake trigger"),
    (Output::Throttle, "Throttle trigger"),
    (Output::Grips, "Haptics"),
    (Output::Lightbar, "Light"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Pulse,
    Burst,
    Vibration,
    Drop,
    Ace,
    Ours,
    Build,
    Hum,
    One,
}
impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Pulse => "Pulse",
            Style::Burst => "Burst",
            Style::Vibration => "Vibration",
            Style::Drop => "Resistance drop",
            Style::Ace => "ACE",
            Style::Ours => "Custom",
            Style::Build => "Build",
            Style::Hum => "Constant",
            Style::One => "",
        }
    }
    pub fn says(self) -> &'static str {
        match self {
            Style::Pulse => "The trigger pushes back in quick beats.",
            Style::Burst => "Quick buzzes, with the resistance still there between them.",
            Style::Vibration => "One long buzz. The trigger has no resistance while it lasts.",
            Style::Drop => "The trigger loses its resistance, as if the tyre had let go.",
            Style::Ace => "The vibration ACE makes for this surface.",
            Style::Ours => "This app's own version, with a frequency you can change.",
            _ => "",
        }
    }
}

#[derive(Clone, Copy)]
pub enum When {
    Always,
    In(&'static [Style]),
    Haptics,
    HapticsIn(&'static [Style]),
    Rumble,
}

pub struct Param {
    pub label: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    /// Balanced, Light, Tourer, Vivid.
    pub vals: [f32; 4],
    /// Shown before fine tuning is opened.
    pub main: bool,
    /// A grip tone: its frequency changes how strongly the grips move.
    pub tone: bool,
    pub when: When,
}
fn p(label: &'static str, unit: &'static str, min: f32, max: f32, vals: [f32; 4]) -> Param {
    let step = if max - min <= 25.0 { 0.1 } else { 1.0 };
    Param { label, unit, min, max, step, vals, main: false, tone: false, when: When::Always }
}
fn same(v: f32) -> [f32; 4] {
    [v; 4]
}
impl Param {
    fn main(mut self) -> Self {
        self.main = true;
        self
    }
    fn tone(mut self) -> Self {
        self.tone = true;
        self
    }
    fn when(mut self, w: When) -> Self {
        self.when = w;
        self
    }
    fn step(mut self, s: f32) -> Self {
        self.step = s;
        self
    }
    pub fn shown(&self, style: Style, haptics: bool) -> bool {
        match self.when {
            When::Always => true,
            When::In(s) => s.contains(&style),
            When::Haptics => haptics,
            When::HapticsIn(s) => haptics && s.contains(&style),
            When::Rumble => !haptics,
        }
    }
}

pub struct Effect {
    pub name: &'static str,
    pub output: Output,
    pub gain: usize,
    pub says: &'static str,
    pub styles: &'static [Style],
    pub style: [Style; 4],
    pub on: [bool; 4],
    pub params: Vec<Param>,
}

pub const BRAKE_W: usize = 0;
pub const ABS: usize = 1;
pub const LOCK: usize = 2;
pub const THROTTLE_W: usize = 3;
pub const TC: usize = 4;
pub const SPIN: usize = 5;
pub const LIMITER: usize = 6;
pub const KERBS: usize = 7;
pub const ROAD: usize = 8;
pub const OFF: usize = 9;
pub const FRONT: usize = 10;
pub const REAR: usize = 11;
pub const SHIFT: usize = 12;
pub const HIT: usize = 13;
pub const ENGINE: usize = 14;
pub const LIGHTS: usize = 15;

pub const GAINS: [(&str, &str); 5] = [
    ("Brake resistance", "How hard the brake trigger pushes back"),
    ("Throttle resistance", "How hard the throttle trigger pushes back"),
    ("Trigger effects", "Feel ABS, locked wheels, wheelspin and more in the triggers"),
    ("Haptics", "Feel the road, kerbs, slides and collisions in your hands"),
    ("Shift lights", "How bright the controller's light is"),
];

fn event(catch: [f32; 4], letgo: [f32; 4], hz: f32, caught: f32, fade: [f32; 2], slip: Option<[f32; 2]>, vib: [f32; 4]) -> Vec<Param> {
    const P: &[Style] = &[Style::Pulse];
    const B: &[Style] = &[Style::Burst];
    const V: &[Style] = &[Style::Vibration];
    const D: &[Style] = &[Style::Drop];
    const RATE: &[Style] = &[Style::Pulse, Style::Burst];
    let mut v = vec![
        p("Pulse force", "%", 0.0, 100.0, catch).main().when(When::In(P)),
        p("Burst amplitude", "%", 0.0, 100.0, vib).main().when(When::In(B)),
        p("Amplitude", "%", 0.0, 100.0, vib).main().when(When::In(V)),
        p("Drop depth", "%", 0.0, 100.0, same(100.0)).main().when(When::In(D)),
        p("Pulse depth", "%", 0.0, 100.0, letgo).when(When::In(P)),
    ];
    if hz > 0.0 {
        v.push(p("Pulse frequency", "Hz", 2.0, 40.0, same(hz)).when(When::In(RATE)));
        v.push(p("Duty cycle", "%", 10.0, 90.0, same(caught)).when(When::In(P)));
        v.push(p("Frequency", "Hz", 1.0, 100.0, same(40.0)).when(When::In(V)));
    }
    v.push(p("Burst duration", "ms", 5.0, 60.0, same(20.0)).when(When::In(B)));
    v.push(p("Burst frequency", "Hz", 10.0, 200.0, same(60.0)).when(When::In(B)));
    v.push(p("Attack", "ms", 0.0, 300.0, same(fade[0])));
    v.push(p("Release", "ms", 0.0, 500.0, same(fade[1])));
    if let Some([a, b]) = slip {
        v.push(p("Slip threshold", "% tyre slip", 0.0, 100.0, same(a)));
        v.push(p("Full-strength slip", "% tyre slip", 0.0, 150.0, same(b)));
    }
    v
}

fn weight(start: [f32; 4], wall: [f32; 4], at: f32, end: [f32; 4]) -> Vec<Param> {
    vec![
        p("Initial force", "%", 0.0, 100.0, start),
        p("Force at the wall", "%", 0.0, 100.0, wall),
        p("Wall position", "% of travel", 10.0, 95.0, same(at)),
        p("End force", "%", 0.0, 100.0, end),
    ]
}

/// The level for each grip effect: haptics or rumble, whichever is in use.
fn level(h: [f32; 4], r: f32) -> Vec<Param> {
    vec![p("Strength", "%", 0.0, 100.0, h).main().when(When::Haptics), p("Strength", "%", 0.0, 100.0, same(r)).main().when(When::Rumble)]
}

pub static EFFECTS: LazyLock<Vec<Effect>> = LazyLock::new(|| {
    use Style::*;
    let trig: &[Style] = &[Pulse, Burst, Vibration];
    let trig_drop: &[Style] = &[Pulse, Burst, Vibration, Drop];
    let waves: &[Style] = &[Ace, Ours];
    const ACEW: &[Style] = &[Style::Ace];
    const OURW: &[Style] = &[Style::Ours];
    let wave = |ace: [f32; 4], ours: f32, r: f32, hz: f32| {
        vec![
            p("Strength", "%", 0.0, 200.0, ace.map(|v| v * 100.0)).main().when(When::HapticsIn(ACEW)),
            p("Strength", "%", 0.0, 100.0, same(ours)).main().when(When::HapticsIn(OURW)),
            p("Strength", "%", 0.0, 100.0, same(r)).step(0.5).main().when(When::Rumble),
            p("Frequency", "Hz", 20.0, 250.0, same(hz)).tone().when(When::HapticsIn(OURW)),
        ]
    };
    let mut fx = vec![];
    let mut add = |name, output, gain, says, styles: &'static [Style], style, on, params| {
        fx.push(Effect { name, output, gain, says, styles, style, on, params })
    };
    let on = [true; 4];
    add("Brake resistance", Output::Brake, 0, "How hard the brake pushes back as you press.", &[], [One; 4], on,
        weight([35., 20., 30., 35.], [75., 45., 60., 75.], 85., [100., 65., 80., 100.]));
    add("ABS", Output::Brake, 2, "When the car's ABS steps in to stop the wheels locking.", trig, [Pulse; 4], on,
        event([80., 55., 65., 95.], [80., 60., 60., 90.], 16., 40., [30., 100.], None, [80., 55., 65., 95.]));
    add("Wheel lock", Output::Brake, 2, "When you brake too hard and a wheel stops turning.", trig_drop, [Pulse, Pulse, Drop, Vibration], on,
        event([80., 60., 80., 95.], [85., 70., 85., 90.], 8., 40., [50., 135.], Some([30., 80.]), [80., 60., 80., 90.]));
    add("Throttle resistance", Output::Throttle, 1, "How hard the throttle pushes back as you press.", &[], [One; 4], on,
        weight([20., 10., 10., 20.], [45., 30., 30., 45.], 90., [60., 40., 40., 60.]));
    add("Traction control", Output::Throttle, 2, "When the car cuts power to stop the wheels spinning.", trig, [Pulse; 4], [true, true, false, true],
        event([55., 40., 55., 70.], [60., 45., 60., 75.], 25., 50., [10., 60.], None, [55., 40., 55., 70.]));
    add("Wheelspin", Output::Throttle, 2, "When you use too much throttle and the wheels spin.", trig_drop, [Pulse, Pulse, Drop, Vibration], on,
        event([60., 45., 60., 90.], [70., 55., 70., 85.], 20., 40., [18., 100.], Some([20., 60.]), [60., 45., 60., 90.]));
    add("Rev limiter", Output::Throttle, 2, "When the engine can't rev any higher. Time to shift up.", &[Pulse, Burst], [Pulse, Pulse, Pulse, Burst], [true, true, false, true],
        event([78., 55., 78., 90.], [80., 60., 80., 90.], 0., 40., [30., 100.], None, [78., 55., 78., 100.]));
    add("Kerbs", Output::Grips, 3, "When you run over a kerb. You feel it on the side that's touching.", waves, [Ace; 4], on, wave([1.12, 1.12, 1.12, 1.40], 80., 64., 80.));
    add("Road surface", Output::Grips, 3, "Bumps and texture in the road, all the time.", waves, [Ace; 4], on, wave([0.48, 0.48, 0.48, 0.60], 40., 4., 90.));
    let mut v = level([72., 72., 72., 90.], 64.);
    v.push(p("Frequency", "Hz", 20., 250., same(58.)).tone().when(When::Haptics));
    v.push(p("Bump spacing", "m", 0.3, 5.0, same(1.4)).when(When::Haptics));
    add("Off track", Output::Grips, 3, "When your wheels are on grass or gravel.", &[], [One; 4], on, v);
    let mut v = level([36., 36., 36., 45.], 32.);
    v.push(p("Frequency", "Hz", 20., 250., same(170.)).tone().when(When::Haptics));
    v.push(p("Modulation", "Hz", 5., 60., same(32.)).when(When::Haptics));
    v.push(p("Slide threshold", "% of the tyres' grip", 50., 150., same(80.)));
    v.push(p("Full-strength slide", "% of the tyres' grip", 60., 250., same(115.)));
    add("Understeer", Output::Grips, 3, "When the car won't turn as much as you ask, because the front tyres are sliding.", &[], [One; 4], on, v);
    let mut v = level([64., 64., 64., 80.], 48.);
    v.push(p("Frequency", "Hz", 20., 250., same(58.)).tone().when(When::Haptics));
    v.push(p("Modulation", "Hz", 2., 30., same(9.)).when(When::Haptics));
    v.push(p("Slide threshold", "% of the tyres' grip", 50., 150., same(80.)));
    v.push(p("Full-strength slide", "% of the tyres' grip", 60., 250., same(200.)));
    add("Oversteer", Output::Grips, 3, "When the back of the car steps out, because the rear tyres are sliding.", &[], [One; 4], on, v);
    let mut v = level([72., 72., 72., 90.], 64.);
    v.push(p("Downshift ratio", "% of an upshift", 0., 150., same(60.)));
    v.push(p("Frequency", "Hz", 20., 250., same(62.)).tone().when(When::Haptics));
    v.push(p("Duration", "ms", 20., 200., same(70.)).when(When::Haptics));
    v.push(p("Duration", "ms", 20., 200., same(40.)).when(When::Rumble));
    add("Gear shifts", Output::Grips, 3, "A clunk each time you change gear.", &[], [One; 4], on, v);
    let mut v = level([80., 80., 80., 100.], 80.);
    v.push(p("Frequency", "Hz", 20., 250., same(60.)).tone().when(When::Haptics));
    v.push(p("Maximum duration", "ms", 100., 1200., same(700.)).when(When::Haptics));
    v.push(p("Maximum duration", "ms", 100., 1200., same(600.)).when(When::Rumble));
    v.push(p("Full-strength impact", "km/h of impact", 5., 70., same(32.)));
    add("Collisions", Output::Grips, 3, "When you hit something. Harder hits feel stronger.", &[], [One; 4], on, v);
    add("Engine", Output::Grips, 3, "A faint hum that grows as you near the redline.", &[Build, Hum], [Build; 4], on, vec![
        p("Strength", "%", 0.0, 20.0, same(2.4)).main().when(When::Haptics),
        p("Strength", "%", 0.0, 20.0, same(0.0)).main().when(When::Rumble),
        p("Frequency at redline", "Hz", 20., 250., same(115.)).tone().when(When::Haptics),
        p("Rev threshold", "% of redline", 0., 100., same(75.)).when(When::In(&[Style::Build])),
    ]);
    add("Shift lights", Output::Lightbar, 4, "The controller's light changes colour as revs rise, then flashes when it's time to shift.", &[], [One; 4], on, vec![
        p("Green from", "% of redline", 40., 100., same(75.)),
        p("Yellow from", "% of redline", 40., 100., same(85.)),
        p("Red from", "% of redline", 40., 100., same(92.)),
        p("Shift point", "% of redline", 80., 100., same(95.)),
    ]);
    fx
});

pub const TRAFFIC: [Color32; 3] = [Color32::from_rgb(40, 200, 90), Color32::from_rgb(245, 200, 40), Color32::from_rgb(235, 50, 45)];
pub const CB_SAFE: [Color32; 3] = [Color32::from_rgb(50, 120, 255), Color32::from_rgb(245, 200, 40), Color32::from_rgb(235, 50, 45)];

#[derive(Clone, PartialEq)]
pub struct Comp {
    pub on: Vec<bool>,
    pub style: Vec<Style>,
    pub vals: Vec<Vec<f32>>,
    pub colors: [Color32; 3],
    pub learned: bool,
}
impl Comp {
    fn builtin(i: usize) -> Self {
        Comp {
            on: EFFECTS.iter().map(|e| e.on[i]).collect(),
            style: EFFECTS.iter().map(|e| e.style[i]).collect(),
            vals: EFFECTS.iter().map(|e| e.params.iter().map(|p| p.vals[i]).collect()).collect(),
            colors: TRAFFIC,
            learned: true,
        }
    }
    pub fn same_effect(&self, o: &Comp, e: usize) -> bool {
        self.on[e] == o.on[e]
            && self.style[e] == o.style[e]
            && self.vals[e] == o.vals[e]
            && (e != LIGHTS || (self.colors == o.colors && self.learned == o.learned))
    }
    pub fn copy_effect(&mut self, o: &Comp, e: usize) {
        self.on[e] = o.on[e];
        self.style[e] = o.style[e];
        self.vals[e] = o.vals[e].clone();
        if e == LIGHTS {
            (self.colors, self.learned) = (o.colors, o.learned);
        }
    }
}

pub struct Preset {
    pub name: String,
    pub idea: String,
    pub builtin: bool,
    pub now: Comp,
    /// The built-in values, or a player's preset as it was first saved.
    pub orig: Comp,
}
impl Preset {
    pub fn changed(&self) -> bool {
        self.now != self.orig
    }
    pub fn changes(&self) -> usize {
        (0..EFFECTS.len()).filter(|&e| !self.now.same_effect(&self.orig, e)).count()
    }
}

pub fn presets() -> Vec<Preset> {
    [
        ("Balanced", "Feel what the tyres are doing through the triggers"),
        ("Light", "A softer Balanced, easier on your hands"),
        ("Tourer", "Triggers go loose when you lose grip, like Gran Turismo 7"),
        ("Vivid", "Strong, clear and hard to miss"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (n, idea))| Preset { name: n.to_string(), idea: idea.to_string(), builtin: true, now: Comp::builtin(i), orig: Comp::builtin(i) })
    .collect()
}

pub struct Scenario {
    pub name: &'static str,
    pub secs: f32,
    /// Which triggers to hold: brake, throttle.
    pub hold: [bool; 2],
    /// Effect, from, to, level.
    pub events: &'static [(usize, f32, f32, f32)],
}
pub const SCENARIOS: [Scenario; 9] = [
    Scenario { name: "Braking on ABS", secs: 5.0, hold: [true, false], events: &[(BRAKE_W, 0.4, 4.6, 1.0), (ABS, 1.2, 3.8, 1.0), (SHIFT, 2.0, 2.1, 0.6), (SHIFT, 3.1, 3.2, 0.6), (ROAD, 0.0, 5.0, 0.4)] },
    Scenario { name: "Locking a wheel", secs: 5.0, hold: [true, false], events: &[(BRAKE_W, 0.4, 4.2, 1.0), (LOCK, 1.4, 3.2, 1.0), (FRONT, 1.8, 3.4, 0.7), (ROAD, 0.0, 5.0, 0.4)] },
    Scenario { name: "Traction control out of a corner", secs: 5.5, hold: [false, true], events: &[(THROTTLE_W, 0.4, 5.5, 1.0), (TC, 0.9, 2.7, 0.9), (ENGINE, 2.8, 4.6, 0.7), (LIGHTS, 2.8, 4.7, 0.8), (SHIFT, 4.7, 4.8, 1.0), (ROAD, 0.0, 5.5, 0.4)] },
    Scenario { name: "Wheelspin out of a corner", secs: 5.0, hold: [false, true], events: &[(THROTTLE_W, 0.4, 5.0, 1.0), (SPIN, 0.9, 2.6, 1.0), (REAR, 1.2, 2.9, 0.8), (ENGINE, 1.0, 2.4, 0.5), (ROAD, 0.0, 5.0, 0.4)] },
    Scenario { name: "Hitting the rev limiter", secs: 5.0, hold: [false, true], events: &[(THROTTLE_W, 0.0, 5.0, 1.0), (ENGINE, 0.4, 3.6, 1.0), (LIGHTS, 0.4, 3.7, 1.0), (LIMITER, 2.0, 3.6, 1.0), (SHIFT, 3.7, 3.8, 1.0), (ROAD, 0.0, 5.0, 0.4)] },
    Scenario { name: "Over the kerbs", secs: 5.0, hold: [false, false], events: &[(KERBS, 0.8, 1.8, 0.9), (KERBS, 3.0, 4.3, 1.0), (ROAD, 0.0, 5.0, 0.5)] },
    Scenario { name: "Front slide, then rear slide", secs: 5.0, hold: [false, false], events: &[(FRONT, 0.5, 2.2, 0.9), (REAR, 2.7, 4.5, 1.0), (ROAD, 0.0, 5.0, 0.4)] },
    Scenario { name: "Onto the grass", secs: 5.0, hold: [false, false], events: &[(OFF, 1.0, 4.2, 1.0), (REAR, 1.6, 2.6, 0.5), (ROAD, 0.0, 1.0, 0.4)] },
    Scenario { name: "A crash", secs: 4.5, hold: [false, false], events: &[(OFF, 0.6, 2.0, 0.8), (HIT, 2.0, 2.7, 1.0)] },
];

/// How far the grips move at each frequency, in g, measured in issue #17.
const RESPONSE: [(f32, f32); 13] = [
    (25., 0.10), (35., 0.11), (45., 0.36), (50., 0.50), (55., 0.77), (60., 1.04), (65., 0.89),
    (70., 0.72), (80., 0.50), (90., 0.38), (115., 0.25), (170., 0.14), (230., 0.04),
];
/// Movement at `hz` as a share of the strongest tone.
pub fn response(hz: f32) -> f32 {
    let r = &RESPONSE;
    if hz <= r[0].0 {
        return r[0].1 / 1.04;
    }
    for w in r.windows(2) {
        if hz <= w[1].0 {
            let t = (hz - w[0].0) / (w[1].0 - w[0].0);
            return (w[0].1 + (w[1].1 - w[0].1) * t) / 1.04;
        }
    }
    r[12].1 / 1.04
}
