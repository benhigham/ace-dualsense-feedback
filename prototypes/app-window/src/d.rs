//! PROTOTYPE, variant D: **Unfold, with a wider view**. The maintainer's pick: B's column, plus C's
//! looping timeline and a drawing of whatever section is open.

use crate::c::C;
use crate::core::*;
use crate::model::{Style, *};
use crate::widgets::*;
use eframe::egui::*;

pub struct D {
    pub gain: Option<usize>,
    pub effect: Option<usize>,
    pub settings: bool,
    pub wide: bool,
    /// Holds the timeline, and the chosen scenario.
    pub c: C,
    /// Engine speed picked on the shift light drawing, in % of the redline.
    pub rpm: f32,
    /// What was open last frame, and whether to scroll to what has just opened.
    seen: (Option<usize>, Option<usize>),
    jump: bool,
}
impl Default for D {
    fn default() -> Self {
        D { gain: None, effect: None, settings: false, wide: false, c: C::default(), rpm: 88.0, seen: (None, None), jump: false }
    }
}

/// Gains with one effect open straight to it.
fn only(g: usize) -> Option<usize> {
    [Some(BRAKE_W), Some(THROTTLE_W), None, None, Some(LIGHTS)][g]
}

impl D {
    pub fn open(&mut self, e: usize) {
        (self.gain, self.effect, self.settings) = (Some(EFFECTS[e].gain), Some(e), false);
    }

    pub fn ui(&mut self, ui: &mut Ui, core: &mut Core) {
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, Color32::from_rgb(11, 12, 15));
        if self.wide {
            Panel::left("d-col").exact_size(430.0).resizable(false).frame(Frame::new().fill(BG).inner_margin(14)).show(ui, |ui| self.column(ui, core));
            Panel::bottom("d-time").resizable(false).frame(Frame::new().fill(Color32::from_rgb(24, 27, 33)).inner_margin(12)).show(ui, |ui| {
                self.c.sel = self.effect;
                let before = self.c.sel;
                self.c.timeline(ui, core);
                if self.c.sel != before
                    && let Some(e) = self.c.sel
                {
                    self.open(e);
                }
            });
            CentralPanel::default().frame(Frame::new().fill(Color32::from_rgb(16, 18, 22)).inner_margin(16)).show(ui, |ui| self.stage(ui, core));
        } else {
            let r = Rect::from_center_size(full.center(), vec2(440.0f32.min(full.width()), full.height() - 12.0));
            ui.painter().rect(r, 10.0, BG, Stroke::new(1.0, LINE), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(r.shrink(14.0)));
            self.column(&mut ui, core);
        }
    }

    fn column(&mut self, ui: &mut Ui, core: &mut Core) {
        let s = core.status;
        ui.horizontal(|ui| {
            dot(ui, s.color());
            ui.label(strong(s.title()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(if self.settings { "✔ Done" } else { "⚙" }).on_hover_text("Settings").clicked() {
                    self.settings = !self.settings;
                }
                if ui.button(if self.wide { "⏴ Smaller" } else { "Bigger ⏵" }).on_hover_text("See what each effect does, and loop a moment of driving while you change it").clicked() {
                    self.wide = !self.wide;
                }
            });
        });
        let serious = matches!(s, Status::NoController | Status::Untested | Status::Unrecognised);
        ui.label(RichText::new(s.detail()).color(if serious { s.color() } else { WEAK }).size(12.5));
        if matches!(s, Status::Untested | Status::Unrecognised) {
            ui.hyperlink_to("Tell us about a problem", "https://github.com/benhigham/ace-dualsense-feedback/issues");
        }
        ui.separator();
        if self.settings {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| settings(ui, core));
            return;
        }
        if core.first_run {
            card(Color32::from_rgb(34, 48, 72)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(strong("Before your first drive"));
                ui.label("In ACE's settings, turn both vibration sliders down to 0. This app handles vibration now.");
                ui.label("Triggers feel too heavy? Choose Light.");
                ui.horizontal(|ui| {
                    if ui.button("Use Light").clicked() {
                        (core.cur, core.first_run) = (1, false);
                    }
                    if ui.button("Stay on Balanced").clicked() {
                        core.first_run = false;
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("d-preset").width(190.0).selected_text(RichText::new(&core.preset().name).size(17.0)).show_ui(ui, |ui| {
                for i in 0..core.presets.len() {
                    let p = &core.presets[i];
                    let t = format!("{}{}\n{}", p.name, if p.changed() { "  (changed)" } else { "" }, p.idea);
                    ui.selectable_value(&mut core.cur, i, t);
                }
            });
            if core.preset().changed() {
                dot(ui, AMBER);
                ui.label(RichText::new("changed").color(AMBER));
                if ui.button("Undo all").on_hover_text("Put this preset back as it was").clicked() {
                    core.reset();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("…", |ui| preset_menu(ui, core));
            });
        });
        ui.label(weak(core.preset().idea.clone()).size(12.5));
        if !self.wide {
            Panel::bottom("d-try").resizable(false).frame(Frame::new().inner_margin(Margin { top: 8, ..Margin::ZERO })).show(ui, |ui| {
                if core.play.is_some() {
                    ui.horizontal(|ui| hold_prompt(ui, core));
                } else {
                    ui.label(weak("Feel a moment of driving, without starting ACE").size(12.5));
                }
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("d-scn").width(280.0).selected_text(SCENARIOS[self.c.scenario].name).show_ui(ui, |ui| {
                        for (i, s) in SCENARIOS.iter().enumerate() {
                            ui.selectable_value(&mut self.c.scenario, i, s.name);
                        }
                    });
                    play_button(ui, core, What::Scenario(self.c.scenario), "Feel it", false);
                });
            });
        }
        self.jump = self.seen != (self.gain, self.effect);
        self.seen = (self.gain, self.effect);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for g in 0..GAINS.len() {
                let open = self.gain == Some(g);
                Frame::new().fill(if open { PANEL } else { BG }).corner_radius(8).inner_margin(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let live = (0..EFFECTS.len()).filter(|&e| EFFECTS[e].gain == g).map(|e| core.live(e)).fold(0.0, f32::max);
                    let head = ui.horizontal(|ui| {
                        let changed = (0..EFFECTS.len()).any(|e| EFFECTS[e].gain == g && !core.preset().now.same_effect(&core.preset().orig, e));
                        if ui.add(Button::new(RichText::new(format!("{} {}", if open { "⏷" } else { "⏵" }, GAINS[g].0)).size(15.0)).frame(false)).clicked() {
                            self.gain = if open { None } else { Some(g) };
                            self.effect = if open { None } else { only(g) };
                        }
                        if changed {
                            dot(ui, AMBER);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| meter(ui, live, vec2(40.0, 5.0)));
                    });
                    if open && self.jump && (self.effect.is_none() || only(g).is_some()) {
                        head.response.scroll_to_me(Some(Align::TOP));
                    }
                    ui.label(weak(GAINS[g].1).size(12.5));
                    value(ui, &mut core.gains[g], None, 0.0, 150.0, 1.0, "%", GAINS[g].0, 0.0);
                    if open {
                        ui.separator();
                        for e in (0..EFFECTS.len()).filter(|&e| EFFECTS[e].gain == g) {
                            self.effect(ui, core, e);
                        }
                    }
                });
            }
        });
    }

    fn effect(&mut self, ui: &mut Ui, core: &mut Core, e: usize) {
        let single = only(EFFECTS[e].gain).is_some();
        if !single {
            let open = self.effect == Some(e);
            let head = ui.horizontal(|ui| {
                switch(ui, &mut core.now().on[e], EFFECTS[e].name);
                if ui.add(Button::new(format!("{} {}", if open { "⏷" } else { "⏵" }, EFFECTS[e].name)).frame(false)).on_hover_text(EFFECTS[e].says).clicked() {
                    self.effect = if open { None } else { Some(e) };
                }
                if !core.preset().now.same_effect(&core.preset().orig, e) {
                    dot(ui, AMBER);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    play_button(ui, core, What::Effect(e), "", false);
                    meter(ui, core.live(e), vec2(30.0, 5.0));
                });
            });
            if !open {
                return;
            }
            if self.jump {
                head.response.scroll_to_me(Some(Align::TOP));
            }
        }
        ui.indent(("d-ind", e), |ui| {
            if single {
                ui.horizontal(|ui| {
                    switch(ui, &mut core.now().on[e], EFFECTS[e].name);
                    ui.label("On");
                    play_button(ui, core, What::Effect(e), "Feel it", false);
                });
            } else {
                ui.label(weak(EFFECTS[e].says).size(12.5));
            }
            if !EFFECTS[e].styles.is_empty() {
                ui.add_space(2.0);
                style_picker(ui, core, e);
                let says = core.preset().now.style[e].says();
                if !says.is_empty() {
                    ui.label(weak(says).size(12.5));
                }
            }
            if e == LIGHTS {
                lights(ui, core, 110.0);
            } else if !self.wide {
                let w = ui.available_width();
                if matches!(e, BRAKE_W | THROTTLE_W) {
                    curve(ui, core, e, vec2(w, 130.0));
                } else {
                    feel_graph(ui, core, e, vec2(w, 56.0));
                }
            }
            params(ui, core, e, true, 150.0);
            if has_fine(core, e) {
                ui.add_space(4.0);
                ui.label(weak("Finer details").size(12.0));
                params(ui, core, e, false, 150.0);
            }
        });
    }

    /// The drawing for whatever is open.
    fn stage(&mut self, ui: &mut Ui, core: &mut Core) {
        let sel = self.effect;
        ui.label(RichText::new(sel.map_or("Your controller", |e| EFFECTS[e].name)).size(20.0).color(Color32::WHITE));
        ui.label(weak(sel.map_or("Pick a part to change how it feels.", |e| EFFECTS[e].says)));
        ui.add_space(6.0);
        let w = ui.available_width();
        let h = ui.available_height();
        match sel {
            Some(e) if matches!(EFFECTS[e].output, Output::Brake | Output::Throttle) => {
                let th = (h * 0.5).clamp(140.0, 260.0);
                trigger(ui, core, e, vec2(w, th));
                let left = ui.available_height().max(90.0);
                if matches!(e, BRAKE_W | THROTTLE_W) {
                    ui.label(weak("Drag the dots to shape how it pushes back.").size(12.5));
                    curve(ui, core, e, vec2(w, (left - 26.0).min(220.0)));
                } else {
                    ui.label(weak("How hard it pushes back over about a second. Orange is buzzing.").size(12.5));
                    feel_graph(ui, core, e, vec2(w, (left - 26.0).min(150.0)));
                }
            }
            Some(LIGHTS) => {
                let c = core.light_at(self.rpm);
                self.pad(ui, core, vec2(w, (h - 70.0).max(120.0)), Some(c));
                ui.label(weak("Drag to rev the engine and see the light.").size(12.5));
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = w - 110.0;
                    ui.add(Slider::new(&mut self.rpm, 60.0..=100.0).show_value(false));
                    ui.label(format!("{:.0}% revs", self.rpm));
                });
                if self.rpm >= core.preset().now.vals[LIGHTS][3] {
                    ui.ctx().request_repaint();
                }
            }
            Some(e) => {
                self.pad(ui, core, vec2(w, (h - 130.0).max(120.0)), None);
                ui.label(weak("The vibration over about a second.").size(12.5));
                feel_graph(ui, core, e, vec2(w, 90.0));
            }
            None => self.pad(ui, core, vec2(w, h), None),
        }
    }

    /// The controller from above. Parts light up and shake as they play, and open their section.
    fn pad(&mut self, ui: &mut Ui, core: &mut Core, size: Vec2, light: Option<Color32>) {
        let (full, _) = ui.allocate_exact_size(size, Sense::hover());
        let k = (full.width() / 380.0).min(full.height() / 270.0).clamp(0.4, 1.5);
        let c = full.center();
        let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(c + vec2(x, y) * k, vec2(w, h) * k);
        let pa = ui.painter().clone();
        let body = Color32::from_rgb(58, 64, 76);
        let mix = |col: Color32, l: f32| body.lerp_to_gamma(col, l.clamp(0.0, 1.0));
        let most = |es: &[usize]| es.iter().map(|&e| core.live(e)).fold(0.0, f32::max);
        let grip = most(&[KERBS, OFF, FRONT, REAR, SHIFT, HIT]).max(core.live(ROAD) * 0.25).max(core.live(ENGINE) * 0.2);
        let shake = grip * 2.5 * (ui.input(|i| i.time) as f32 * 90.0).sin() * k;
        let parts = [
            (rect(-118.0, -98.0, 78.0, 46.0 - 14.0 * core.held[0]), "L2", most(&[ABS, LOCK]), 2, Output::Brake, 0.0),
            (rect(118.0, -98.0, 78.0, 46.0 - 14.0 * core.held[1]), "R2", most(&[TC, SPIN, LIMITER]), 2, Output::Throttle, 0.0),
            (rect(-128.0, 44.0, 74.0, 150.0), "", grip, 3, Output::Grips, shake),
            (rect(128.0, 44.0, 74.0, 150.0), "", grip, 3, Output::Grips, -shake),
        ];
        let sel = self.effect.map(|e| EFFECTS[e].output);
        for (i, (r, t, l, g, o, dx)) in parts.into_iter().enumerate() {
            let resp = ui.interact(r, ui.scope_id().with(("part", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let resp = resp.on_hover_text(if g == 2 { "Trigger effects" } else { "Vibration" });
            let st = if sel == Some(o) { Stroke::new(2.5, ACCENT) } else if resp.hovered() { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, LINE) };
            let r = r.translate(vec2(dx, 0.0));
            pa.rect(r, if g == 2 { 14.0 } else { 34.0 } * k, mix(if g == 2 { AMBER } else { GREEN }, l), st, StrokeKind::Outside);
            pa.text(r.center(), Align2::CENTER_CENTER, t, FontId::proportional(13.0), Color32::WHITE);
            if resp.clicked() {
                self.gain = Some(g);
                self.effect = None;
            }
        }
        pa.rect_filled(rect(0.0, -22.0, 300.0, 110.0), 30.0 * k, body);
        let bar = rect(0.0, -44.0, 138.0, 62.0);
        let resp = ui.interact(bar.expand(6.0), ui.scope_id().with("light"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Shift lights");
        let lc = light.unwrap_or_else(|| core.lightbar());
        if light.is_some() {
            for i in 1..6 {
                pa.rect_stroke(bar.expand(5.0 * k + i as f32 * 3.0), 12.0 * k, Stroke::new(3.0, lc.gamma_multiply(0.22 / i as f32)), StrokeKind::Outside);
            }
        }
        pa.rect(bar, 10.0 * k, Color32::from_rgb(34, 37, 45), Stroke::new(5.0 * k, lc), StrokeKind::Outside);
        if resp.clicked() {
            self.open(LIGHTS);
        }
        for x in [-58.0, 58.0] {
            pa.circle(c + vec2(x, 18.0) * k, 20.0 * k, Color32::from_rgb(34, 37, 45), Stroke::new(1.0, LINE));
        }
    }
}

/// What an effect is doing `t` seconds after it starts: how hard the trigger pushes back, and how
/// much it buzzes, each 0 to 1. `base` is the resistance it starts from. Follows issue #9's model.
fn event_at(core: &Core, e: usize, t: f32, secs: f32, base: f32) -> (f32, f32) {
    let c = &core.preset().now;
    let v = &c.vals[e];
    let g = core.gains[2] / 100.0;
    let i = if e == LIMITER { 5 } else { 8 };
    let hz = if e == LIMITER { 12.0 } else { v[5] };
    let caught = if e == LIMITER { 0.4 } else { v[6] / 100.0 };
    let env = ((t / (v[i + 2] / 1000.0).max(0.001)).min(1.0)).min(1.0 - (t - secs).max(0.0) / (v[i + 3] / 1000.0).max(0.001)).clamp(0.0, 1.0);
    if env <= 0.0 || !c.on[e] {
        return (base, 0.0);
    }
    let style = match c.style[e] {
        Style::Pulse if !core.force => if matches!(e, LOCK | SPIN) { Style::Vibration } else { Style::Burst },
        s => s,
    };
    let phase = (t * hz).fract();
    match style {
        Style::Pulse if phase < caught => (lerp(base..=base.max((v[0] / 100.0 * g).min(1.0)), env), 0.0),
        Style::Pulse => (base * (1.0 - (v[4] / 100.0 * g).min(1.0) * env), 0.0),
        Style::Burst if phase < v[i] / 1000.0 * hz => (base, (v[1] / 100.0 * g * env).min(1.0)),
        Style::Vibration => (0.0, (v[2] / 100.0 * g * env).min(1.0)),
        Style::Drop => (base * (1.0 - (v[3] / 100.0 * g).min(1.0) * env), 0.0),
        _ => (base, 0.0),
    }
}
fn resistance(core: &Core, throttle: bool, x: f32) -> f32 {
    let e = if throttle { THROTTLE_W } else { BRAKE_W };
    let c = &core.preset().now;
    if !c.on[e] {
        return 0.0;
    }
    let (v, x) = (&c.vals[e], x * 100.0);
    let f = if x < v[2] { lerp(v[0]..=v[1], x / v[2]) } else { lerp(v[1]..=v[3], (x - v[2]) / (100.0 - v[2]).max(0.1)) };
    (f / 100.0 * core.gains[EFFECTS[e].gain] / 100.0).min(1.0)
}

/// A picture of the feel over time, so the settings make sense without trying each one.
fn feel_graph(ui: &mut Ui, core: &Core, e: usize, size: Vec2) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let pa = ui.painter().with_clip_rect(r);
    pa.rect_filled(r, 6.0, Color32::from_rgb(17, 19, 24));
    let q = r.shrink2(vec2(8.0, 7.0));
    let n = q.width() as usize;
    let c = &core.preset().now;
    if EFFECTS[e].output != Output::Grips {
        let throttle = EFFECTS[e].output == Output::Throttle;
        let base = resistance(core, throttle, 0.6);
        let mut pts = vec![];
        for i in 0..n {
            let t = i as f32 / n as f32 * 1.3 - 0.15;
            let (f, b) = if t < 0.0 { (base, 0.0) } else { event_at(core, e, t, 0.8, base) };
            let p = pos2(q.left() + i as f32, q.bottom() - f * q.height());
            if b > 0.0 && i % 3 == 0 {
                let a = b * q.height() * 0.45;
                let mid = p.y.clamp(q.top() + a, q.bottom() - a);
                pa.vline(p.x, mid - a..=mid + a, Stroke::new(1.5, AMBER));
            }
            pts.push(p);
        }
        pa.line(pts, Stroke::new(2.0, ACCENT));
        return;
    }
    // Vibration: how strong it is, beating as it would. The pitch is slowed down so it can be seen.
    let v = &c.vals[e];
    let g = core.gains[3] / 100.0 * if c.on[e] { 1.0 } else { 0.0 };
    let i0 = if core.haptics { if matches!(e, KERBS | ROAD) && c.style[e] == Style::Ours { 1 } else { 0 } } else if matches!(e, KERBS | ROAD) { 2 } else { 1 };
    let a0 = v[i0] / 100.0 * g * if e == ENGINE { 6.0 } else if matches!(e, KERBS | ROAD) { 0.7 } else { 1.0 };
    let hz = match e { KERBS | ROAD => v[3], SHIFT => v[3], _ => v[2] };
    let pts = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let a = match e {
                SHIFT => if t < 0.3 { 0.0 } else { (1.0 - (t - 0.3) / (v[4] / 1000.0 * 1.6)).max(0.0) },
                HIT => if t < 0.15 { 0.0 } else { (1.0 - (t - 0.15) / (v[3] / 1000.0)).max(0.0) },
                KERBS => 1.0 - (t * 14.0).fract(),
                FRONT | REAR => (t * 1.6).min(1.0) * (0.55 + 0.45 * (t * v[3] * std::f32::consts::TAU).sin()),
                OFF => 0.5 + 0.5 * (t * 17.0).sin() * (t * 7.3).cos(),
                ENGINE if c.style[e] == Style::Build => (t * t).min(1.0),
                _ => 0.6 + 0.4 * (t * 41.0).sin() * (t * 23.0).sin(),
            };
            pos2(q.left() + i as f32, q.center().y - (a * a0).min(1.0) * (t * hz * 2.2).sin() * q.height() * 0.5)
        })
        .collect();
    pa.line(pts, Stroke::new(1.5, GREEN));
}

/// The trigger from the side. It follows the real one, and here the mouse can press it.
fn trigger(ui: &mut Ui, core: &mut Core, e: usize, size: Vec2) {
    let (r, resp) = ui.allocate_exact_size(size, Sense::drag());
    let resp = resp.on_hover_cursor(CursorIcon::Grab);
    let throttle = EFFECTS[e].output == Output::Throttle;
    let i = throttle as usize;
    let pa = ui.painter().with_clip_rect(r);
    pa.rect_filled(r, 8.0, Color32::from_rgb(20, 22, 27));
    let k = r.height() / 200.0;
    let pivot = pos2(r.left() + r.width() * 0.36, r.top() + 48.0 * k);
    if let Some(p) = resp.interact_pointer_pos() {
        core.press[i] = Some(((p.y - r.top()) / r.height() * 1.3 - 0.2).clamp(0.0, 1.0));
        ui.ctx().request_repaint();
    }
    let x = core.held[i];
    let base = resistance(core, throttle, x);
    let event = if matches!(e, BRAKE_W | THROTTLE_W) { (0..EFFECTS.len()).filter(|&o| EFFECTS[o].gain == 2 && EFFECTS[o].output == EFFECTS[e].output).max_by(|&a, &b| core.live(a).total_cmp(&core.live(b))).unwrap_or(ABS) } else { e };
    let t = ui.input(|i| i.time) as f32;
    // Slowed to a third, so the beats can be seen.
    let (f, buzz) = if core.live(event) > 0.05 { event_at(core, event, 0.3 + (t / 3.0) % 0.5, 2.0, base) } else { (base, 0.0) };
    let wobble = (f - base) * -0.05 + buzz * 0.025 * (t * 70.0).sin();
    let a = x * 0.42 + wobble;
    let rot = |x: f32, y: f32| pivot + emath::Rot2::from_angle(a) * (vec2(x, y) * k);
    let dark = Color32::from_rgb(44, 49, 59);
    // Body.
    pa.rect_filled(Rect::from_min_size(pivot + vec2(-120.0, 6.0) * k, vec2(112.0, 180.0) * k), 34.0 * k, dark);
    pa.rect_filled(Rect::from_min_size(pivot + vec2(-92.0, -22.0) * k, vec2(96.0, 64.0) * k), 22.0 * k, dark);
    // Lever.
    let col = Color32::from_rgb(84, 92, 108).lerp_to_gamma(if buzz > 0.0 { AMBER } else { ACCENT }, if x > 0.02 { f.max(buzz) } else { 0.0 });
    let pts: Vec<Pos2> = [(0.0, 0.0), (28.0, 0.0), (54.0, 8.0), (74.0, 26.0), (84.0, 50.0), (84.0, 72.0)].iter().map(|&(x, y)| rot(x, y)).collect();
    for p in &pts {
        pa.circle_filled(*p, 13.0 * k, col);
    }
    pa.line(pts.clone(), Stroke::new(26.0 * k, col));
    pa.circle_filled(pivot, 6.0 * k, dark);
    // Pushing back, against the finger.
    if x > 0.02 {
        let from = rot(62.0, -8.0);
        let len = (12.0 + 60.0 * f) * k;
        pa.arrow(from, emath::Rot2::from_angle(a) * vec2(0.62, -0.78) * len, Stroke::new(4.0, if f < 0.05 { WEAK } else { Color32::WHITE }));
    }
    let tx = r.left() + r.width() * 0.66;
    let line = |y: f32, s: String, c: Color32, sz: f32| {
        pa.text(pos2(tx, r.top() + y * k), Align2::LEFT_TOP, s, FontId::proportional(sz), c);
    };
    line(26.0, "Pressed".into(), WEAK, 12.5);
    line(42.0, format!("{:.0}%", x * 100.0), Color32::WHITE, 22.0);
    line(82.0, "Pushing back".into(), WEAK, 12.5);
    line(98.0, if buzz > 0.0 { "buzzing".into() } else { format!("{:.0}%", if x > 0.02 { f * 100.0 } else { 0.0 }) }, if buzz > 0.0 { AMBER } else { Color32::WHITE }, 22.0);
    if x < 0.02 {
        line(150.0, format!("Squeeze {}", if throttle { "R2" } else { "L2" }), AMBER, 14.0);
        line(168.0, "(or drag here)".into(), WEAK, 12.5);
    }
}
