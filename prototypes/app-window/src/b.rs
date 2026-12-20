//! PROTOTYPE, variant B: **Unfold**. One narrow column and no navigation. Each gain opens to the
//! effects it scales, and each effect opens to its fine tuning.

use crate::core::*;
use crate::model::*;
use crate::widgets::*;
use eframe::egui::*;

#[derive(Default)]
pub struct B {
    pub gain: Option<usize>,
    pub effect: Option<usize>,
    pub settings: bool,
    pub scenario: usize,
}

impl B {
    pub fn ui(&mut self, ui: &mut Ui, core: &mut Core) {
        // The real window would be this wide. Here it sits in the middle.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, Color32::from_rgb(11, 12, 15));
        let r = Rect::from_center_size(full.center(), vec2(440.0f32.min(full.width()), full.height() - 12.0));
        ui.painter().rect(r, 10.0, BG, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(r.shrink(14.0)));
        let ui = &mut ui;

        let s = core.status;
        ui.horizontal(|ui| {
            dot(ui, s.color());
            ui.label(strong(s.title())).on_hover_text(s.detail());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(if self.settings { "✔ Done" } else { "⚙" }).clicked() {
                    self.settings = !self.settings;
                }
            });
        });
        if matches!(s, Status::NoController | Status::Untested | Status::Unrecognised) {
            ui.label(RichText::new(s.detail()).color(s.color()).size(12.5));
            if s != Status::NoController {
                ui.hyperlink_to("Report it on GitHub", "https://github.com/benhigham/ace-dualsense-feedback/issues");
            }
        }
        ui.separator();
        if self.settings {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| settings(ui, core));
            return;
        }
        if core.first_run {
            card(Color32::from_rgb(34, 48, 72)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("In ACE, set both vibration sliders to 0. This app takes over the grips.");
                ui.label("Triggers feel heavy? Try the Light preset.");
                ui.horizontal(|ui| {
                    if ui.button("Switch to Light").clicked() {
                        (core.cur, core.first_run) = (1, false);
                    }
                    if ui.button("Keep Balanced").clicked() {
                        core.first_run = false;
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("b-preset").width(190.0).selected_text(RichText::new(&core.preset().name).size(17.0)).show_ui(ui, |ui| {
                for i in 0..core.presets.len() {
                    let p = &core.presets[i];
                    let t = format!("{}{}\n{}", p.name, if p.changed() { "  (changed)" } else { "" }, p.idea);
                    ui.selectable_value(&mut core.cur, i, t);
                }
            });
            if core.preset().changed() {
                dot(ui, AMBER);
                ui.label(RichText::new("changed").color(AMBER));
                if ui.button("Reset").clicked() {
                    core.reset();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("…", |ui| preset_menu(ui, core));
            });
        });
        ui.label(weak(core.preset().idea.clone()).size(12.5));
        ui.add_space(4.0);

        // The scenario strip stays at the bottom, whatever is open.
        Panel::bottom("b-try").resizable(false).frame(Frame::new().inner_margin(Margin { top: 8, ..Margin::ZERO })).show(ui, |ui| {
            if core.play.is_some() {
                ui.horizontal(|ui| hold_prompt(ui, core));
            }
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("b-scn").width(280.0).selected_text(SCENARIOS[self.scenario].name).show_ui(ui, |ui| {
                    for (i, s) in SCENARIOS.iter().enumerate() {
                        ui.selectable_value(&mut self.scenario, i, s.name);
                    }
                });
                play_button(ui, core, What::Scenario(self.scenario), "Feel it", false);
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for g in 0..GAINS.len() {
                let open = self.gain == Some(g);
                Frame::new().fill(if open { PANEL } else { BG }).corner_radius(8).inner_margin(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let live = (0..EFFECTS.len()).filter(|&e| EFFECTS[e].gain == g).map(|e| core.live(e)).fold(0.0, f32::max);
                    ui.horizontal(|ui| {
                        let changed = (0..EFFECTS.len()).any(|e| EFFECTS[e].gain == g && !core.preset().now.same_effect(&core.preset().orig, e));
                        if ui.add(Button::new(RichText::new(format!("{} {}", if open { "⏷" } else { "⏵" }, GAINS[g].0)).size(15.0)).frame(false)).on_hover_text(GAINS[g].1).clicked() {
                            self.gain = if open { None } else { Some(g) };
                            self.effect = None;
                        }
                        if changed {
                            dot(ui, AMBER);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| meter(ui, live, vec2(40.0, 5.0)));
                    });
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
        // A gain with a single effect opens straight to its settings.
        let only = matches!(e, BRAKE_W | THROTTLE_W | LIGHTS);
        if !only {
            let open = self.effect == Some(e);
            ui.horizontal(|ui| {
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
                    ui.label(weak(core.preset().now.style[e].name()).size(12.0));
                });
            });
            if !open {
                return;
            }
        }
        ui.indent(("b-ind", e), |ui| {
            if only {
                ui.horizontal(|ui| {
                    switch(ui, &mut core.now().on[e], EFFECTS[e].name);
                    ui.label(weak(EFFECTS[e].says));
                    play_button(ui, core, What::Effect(e), "", false);
                });
            }
            style_picker(ui, core, e);
            if matches!(e, BRAKE_W | THROTTLE_W) {
                let w = ui.available_width();
                curve(ui, core, e, vec2(w, 130.0));
            } else if e == LIGHTS {
                lights(ui, core, 110.0);
            }
            params(ui, core, e, true, 130.0);
            if has_fine(core, e) {
                ui.label(weak("Fine tuning").size(12.0));
                params(ui, core, e, false, 130.0);
            }
        });
    }
}
