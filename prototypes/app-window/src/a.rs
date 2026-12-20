//! PROTOTYPE, variant A: **Pages**. Side navigation. Home has everything a plug-and-play player
//! needs; the other pages are for those who go looking.

use crate::core::*;
use crate::model::*;
use crate::widgets::*;
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Feel,
    Try,
    Settings,
}
pub struct A {
    pub page: Page,
    pub sel: usize,
    pub fine: bool,
}
impl Default for A {
    fn default() -> Self {
        A { page: Page::Home, sel: ABS, fine: false }
    }
}

impl A {
    pub fn ui(&mut self, ui: &mut Ui, core: &mut Core) {
        Panel::left("a-nav").exact_size(190.0).resizable(false).frame(Frame::new().fill(PANEL).inner_margin(12)).show(ui, |ui| {
            ui.label(strong("ACE DualSense Feedback"));
            ui.add_space(10.0);
            for (p, n) in [(Page::Home, "Home"), (Page::Feel, "Feel"), (Page::Try, "Try it"), (Page::Settings, "Settings")] {
                let r = ui.add_sized([ui.available_width(), 34.0], Button::selectable(self.page == p, n));
                if r.clicked() {
                    self.page = p;
                }
            }
            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                ui.add(Label::new(weak(core.status.title()).size(12.0)).wrap());
                ui.horizontal(|ui| {
                    dot(ui, core.status.color());
                    ui.label(weak(format!("Preset: {}", core.preset().name)).size(12.0));
                });
            });
        });
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(20)).show(ui, |ui| match self.page {
            Page::Home => self.home(ui, core),
            Page::Feel => self.feel(ui, core),
            Page::Try => self.try_it(ui, core),
            Page::Settings => {
                ui.heading("Settings");
                ui.label(weak("These suit your PC and controller. They stay the same whichever preset you use."));
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| settings(ui, core));
            }
        });
    }

    fn home(&mut self, ui: &mut Ui, core: &mut Core) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let s = core.status;
            Frame::new().fill(CARD).corner_radius(8).inner_margin(14).stroke(Stroke::new(1.0, s.color())).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(s.title()).size(20.0).color(s.color()));
                ui.label(s.detail());
                if matches!(s, Status::Untested | Status::Unrecognised) {
                    ui.hyperlink_to("Report it on GitHub", "https://github.com/benhigham/ace-dualsense-feedback/issues");
                }
            });
            if core.first_run {
                ui.add_space(6.0);
                card(Color32::from_rgb(34, 48, 72)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(strong("Before your first drive"));
                    ui.label("1. In ACE, set both vibration sliders to 0. This app takes over the grips.");
                    ui.label("2. You're on Balanced. If the triggers feel heavy or your hands get tired, try Light.");
                    if ui.button("Got it").clicked() {
                        core.first_run = false;
                    }
                });
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.heading("Preset");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button("…", |ui| preset_menu(ui, core));
                });
            });
            let w = (ui.available_width() - 8.0) / 2.0;
            for row in (0..core.presets.len()).collect::<Vec<_>>().chunks(2) {
                ui.horizontal(|ui| {
                    for &i in row {
                        let p = &core.presets[i];
                        let on = i == core.cur;
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
                        let fill = if on { Color32::from_rgb(38, 58, 92) } else if resp.hovered() { Color32::from_rgb(44, 49, 60) } else { CARD };
                        ui.painter().rect(r, 8.0, fill, Stroke::new(if on { 2.0 } else { 1.0 }, if on { ACCENT } else { LINE }), StrokeKind::Inside);
                        ui.painter().text(r.left_top() + vec2(12.0, 10.0), Align2::LEFT_TOP, &p.name, FontId::proportional(16.0), Color32::WHITE);
                        let g = ui.painter().layout(p.idea.clone(), FontId::proportional(12.5), WEAK, w - 24.0);
                        ui.painter().galley(r.left_top() + vec2(12.0, 31.0), g, WEAK);
                        if p.changed() {
                            ui.painter().text(r.right_top() + vec2(-12.0, 11.0), Align2::RIGHT_TOP, "changed", FontId::proportional(12.0), AMBER);
                        }
                        if resp.clicked() {
                            core.cur = i;
                        }
                    }
                });
            }
            ui.add_space(12.0);
            ui.heading("Your levels");
            ui.label(weak("On top of any preset. 100% is as designed, 0 is off."));
            for (i, (n, says)) in GAINS.iter().enumerate() {
                value(ui, &mut core.gains[i], None, 0.0, 150.0, 1.0, "%", n, 130.0);
                let _ = says;
            }
        });
    }

    fn feel(&mut self, ui: &mut Ui, core: &mut Core) {
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("a-preset").selected_text(core.preset().name.clone()).show_ui(ui, |ui| {
                for i in 0..core.presets.len() {
                    let n = core.presets[i].name.clone();
                    ui.selectable_value(&mut core.cur, i, n);
                }
            });
            let n = core.preset().changes();
            if n > 0 {
                dot(ui, AMBER);
                ui.label(RichText::new(format!("{n} changed")).color(AMBER));
                if ui.button("Reset").clicked() {
                    core.reset();
                }
                if ui.button("Save as…").clicked() {
                    core.dialog = Some(Dialog::SaveAs(format!("My {}", core.preset().name)));
                }
            } else {
                ui.label(weak("Changes apply at once and are remembered."));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("…", |ui| preset_menu(ui, core));
            });
        });
        ui.add_space(6.0);
        Panel::left("a-list").exact_size(220.0).resizable(false).show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (o, on) in OUTPUTS {
                    ui.add_space(4.0);
                    ui.label(weak(on).size(12.0));
                    for e in (0..EFFECTS.len()).filter(|&e| EFFECTS[e].output == o) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = 22.0;
                            let changed = !core.preset().now.same_effect(&core.preset().orig, e);
                            switch(ui, &mut core.now().on[e], EFFECTS[e].name);
                            let mut t = RichText::new(EFFECTS[e].name);
                            if !core.preset().now.on[e] {
                                t = t.color(WEAK);
                            }
                            if ui.selectable_label(self.sel == e, t).clicked() {
                                self.sel = e;
                            }
                            if changed {
                                dot(ui, AMBER);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(8.0);
                                meter(ui, core.live(e), vec2(22.0, 5.0));
                            });
                        });
                    }
                }
            });
        });
        CentralPanel::default().frame(card(CARD).inner_margin(16)).show(ui, |ui| {
            let e = self.sel;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(EFFECTS[e].name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        play_button(ui, core, What::Effect(e), "Feel it", false);
                    });
                });
                ui.label(weak(EFFECTS[e].says));
                if core.playing(What::Effect(e)) {
                    ui.horizontal(|ui| hold_prompt(ui, core));
                }
                ui.add_space(8.0);
                if !EFFECTS[e].styles.is_empty() {
                    ui.label("Style");
                    style_picker(ui, core, e);
                    ui.label(weak(core.preset().now.style[e].says()).size(12.5));
                    ui.add_space(6.0);
                }
                if matches!(e, BRAKE_W | THROTTLE_W) {
                    let w = ui.available_width();
                    curve(ui, core, e, vec2(w, 170.0));
                } else if e == LIGHTS {
                    lights(ui, core, 150.0);
                }
                params(ui, core, e, true, 150.0);
                if has_fine(core, e) {
                    ui.add_space(8.0);
                    if ui.add(Button::new(if self.fine { "⏷ Fine tuning" } else { "⏵ Fine tuning" }).frame(false)).clicked() {
                        self.fine = !self.fine;
                    }
                    if self.fine {
                        params(ui, core, e, false, 170.0);
                    }
                }
            });
        });
    }

    fn try_it(&mut self, ui: &mut Ui, core: &mut Core) {
        ui.heading("Try it without ACE");
        ui.label(weak("A few seconds of real driving, with every effect playing together."));
        ui.horizontal(|ui| {
            ui.label("Preset");
            for i in 0..core.presets.len() {
                let n = core.presets[i].name.clone();
                if ui.selectable_label(core.cur == i, n).clicked() {
                    core.cur = i;
                }
            }
        });
        if let Some(no) = core.no_test() {
            ui.label(RichText::new(no).color(AMBER));
        }
        ui.add_space(8.0);
        let w = (ui.available_width() - 16.0) / 3.0;
        for row in 0..3 {
            ui.horizontal(|ui| {
                for s in row * 3..row * 3 + 3 {
                    let on = core.playing(What::Scenario(s));
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
                    ui.painter().rect(r, 8.0, if on { Color32::from_rgb(34, 66, 48) } else if resp.hovered() { Color32::from_rgb(44, 49, 60) } else { CARD }, Stroke::new(1.0, if on { GREEN } else { LINE }), StrokeKind::Inside);
                    let g = ui.painter().layout(format!("{}  {}", if on { "⏹" } else { "▶" }, SCENARIOS[s].name), FontId::proportional(14.0), TEXT, w - 24.0);
                    ui.painter().galley(r.left_top() + vec2(12.0, 11.0), g, TEXT);
                    let h = match SCENARIOS[s].hold { [true, _] => "hold L2", _ => "hold R2" };
                    ui.painter().text(r.left_bottom() + vec2(12.0, -10.0), Align2::LEFT_BOTTOM, h, FontId::proportional(12.0), WEAK);
                    if let (true, Some(p)) = (on, &core.play) {
                        let mut b = r;
                        b.set_top(r.bottom() - 4.0);
                        b.set_width(r.width() * p.t / SCENARIOS[s].secs);
                        ui.painter().rect_filled(b, 2.0, GREEN);
                    }
                    if resp.clicked() {
                        core.toggle(What::Scenario(s), false);
                    }
                }
            });
        }
        ui.add_space(12.0);
        if core.play.is_some() {
            card(CARD).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| hold_prompt(ui, core));
                ui.horizontal_wrapped(|ui| {
                    for e in 0..EFFECTS.len() {
                        if core.live(e) > 0.02 {
                            let n = if e == THROTTLE_W { "Throttle weight" } else if e == BRAKE_W { "Brake weight" } else { EFFECTS[e].name };
                            if ui.button(n).on_hover_text("Open its settings").clicked() {
                                (self.page, self.sel) = (Page::Feel, e);
                            }
                        }
                    }
                });
            });
        }
    }
}
