//! PROTOTYPE, variant D: **Unfold, with a wider view**. The maintainer's pick: B's column, plus C's
//! looping timeline and a drawing of whatever section is open.

use crate::c::C;
use crate::core::*;
use crate::draw::*;
use crate::model::*;
use crate::widgets::*;
use eframe::egui::*;

pub struct D {
    pub gain: Option<usize>,
    pub effect: Option<usize>,
    pub settings: bool,
    pub wide: bool,
    /// The bigger view shows test drives instead of the setting in hand.
    pub test: bool,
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
        D { gain: None, effect: None, settings: false, wide: false, test: false, c: C::default(), rpm: 88.0, seen: (None, None), jump: false }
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
        core.wide = self.wide;
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, Color32::from_rgb(11, 12, 15));
        if self.wide {
            Panel::left("d-col").exact_size(430.0).resizable(false).frame(Frame::new().fill(BG).inner_margin(14)).show(ui, |ui| self.column(ui, core));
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
                    self.test = matches!(core.play.as_ref().map(|p| p.what), Some(What::Scenario(_)));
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
                        if ui.add(Button::new(RichText::new(format!("{} {}", if open { "⏷" } else { "⏵" }, core.gain_name(g))).size(15.0)).frame(false)).clicked() {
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
            if !EFFECTS[e].styles.is_empty() && (core.haptics || EFFECTS[e].output != Output::Grips) {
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
                    feel_graph(ui, core, &core.preset().now, e, vec2(w, 56.0));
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

    /// The bigger view: one section for the setting in hand, one for test drives.
    fn stage(&mut self, ui: &mut Ui, core: &mut Core) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.test, false, RichText::new("Setting").size(15.0));
            ui.selectable_value(&mut self.test, true, RichText::new("Test drive").size(15.0));
        });
        ui.separator();
        if self.test { self.test_drive(ui, core) } else { self.setting(ui, core) }
    }

    /// Every part of the controller at once, over the moment being played.
    fn test_drive(&mut self, ui: &mut Ui, core: &mut Core) {
        Panel::bottom("d-time").resizable(false).frame(Frame::new().inner_margin(Margin { top: 10, ..Margin::ZERO })).show(ui, |ui| {
            self.c.sel = self.effect;
            let before = self.c.sel;
            self.c.timeline(ui, core);
            if self.c.sel != before
                && let Some(e) = self.c.sel
            {
                self.open(e);
            }
        });
        let full = ui.available_rect_before_wrap();
        // Triggers beside the controller when there is width for it, otherwise below.
        let beside = full.width() > full.height() * 2.0;
        let side = vec2(full.width() * if beside { 0.24 } else { 0.5 }, full.height() * if beside { 1.0 } else { 0.4 });
        let mid = if beside { full.shrink2(vec2(side.x, 0.0)) } else { Rect::from_min_max(full.min, full.max - vec2(0.0, side.y)) };
        if let Some(g) = front(ui, core, mid, None) {
            self.pick(g);
        }
        for t in [false, true] {
            let x = if t { full.right() - side.x } else { full.left() };
            side_view(ui, core, Rect::from_min_size(pos2(x, full.bottom() - side.y), side), t, None);
        }
    }

    fn pick(&mut self, g: usize) {
        self.gain = Some(g);
        self.effect = only(g);
    }

    /// The part this setting changes, what it does, and what each value means.
    fn setting(&mut self, ui: &mut Ui, core: &mut Core) {
        let (w, h) = (ui.available_width(), ui.available_height());
        let Some(e) = self.effect else {
            ui.label(RichText::new("Your controller").size(20.0).color(Color32::WHITE));
            ui.label(weak("Pick a part to change how it feels."));
            let (r, _) = ui.allocate_exact_size(vec2(w, h - 70.0), Sense::hover());
            if let Some(g) = front(ui, core, r, None) {
                self.pick(g);
            }
            return;
        };
        ui.label(RichText::new(EFFECTS[e].name).size(20.0).color(Color32::WHITE));
        ui.label(weak(EFFECTS[e].says));
        let pic = (h * 0.32).clamp(130.0, 240.0);
        match EFFECTS[e].output {
            Output::Brake | Output::Throttle => {
                let (r, _) = ui.allocate_exact_size(vec2(w, pic), Sense::hover());
                side_view(ui, core, r, EFFECTS[e].output == Output::Throttle, Some(e));
                if matches!(e, BRAKE_W | THROTTLE_W) {
                    curve(ui, core, e, vec2(w, 112.0));
                } else {
                    feel_graph(ui, core, &core.preset().now, e, vec2(w, 80.0));
                }
            }
            Output::Lightbar => {
                let c = core.light_at(self.rpm);
                let (r, _) = ui.allocate_exact_size(vec2(w, pic + 60.0), Sense::hover());
                front(ui, core, r, Some(c));
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = w - 150.0;
                    ui.label("Revs");
                    ui.add(Slider::new(&mut self.rpm, 60.0..=100.0).show_value(false));
                    ui.label(format!("{:.0}%", self.rpm));
                });
                if self.rpm >= core.preset().now.vals[LIGHTS][3] {
                    ui.ctx().request_repaint();
                }
            }
            Output::Grips => {
                let (r, _) = ui.allocate_exact_size(vec2(w, pic), Sense::hover());
                front(ui, core, r, None);
                feel_graph(ui, core, &core.preset().now, e, vec2(w, 80.0));
            }
        }
        ui.add_space(4.0);
        card(CARD).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| match core.explain {
                Some((x, i)) if x == e && EFFECTS[e].params[i].shown(core.preset().now.style[e], core.haptics) => crate::explain::explain(ui, core, e, i),
                _ => crate::explain::style_note(ui, core, e),
            });
        });
    }
}
