//! PROTOTYPE, variant C: **Workbench**. The controller is the menu. A scenario plays on a timeline,
//! looping, while the inspector on the right changes what it feels like.

use crate::core::*;
use crate::model::*;
use crate::widgets::*;
use eframe::egui::*;

#[derive(Default)]
pub struct C {
    pub sel: Option<usize>,
    pub scenario: usize,
    pub settings: bool,
}

impl C {
    pub fn ui(&mut self, ui: &mut Ui, core: &mut Core) {
        let s = core.status;
        Panel::top("c-top").frame(Frame::new().fill(PANEL).inner_margin(10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..core.presets.len() {
                    let p = &core.presets[i];
                    let t = RichText::new(format!("{}{}", p.name, if p.changed() { " *" } else { "" })).size(15.0);
                    let idea = p.idea.clone();
                    if ui.selectable_label(core.cur == i, t).on_hover_text(idea).clicked() {
                        core.cur = i;
                    }
                }
                if core.preset().changed() {
                    if ui.button("Reset").clicked() {
                        core.reset();
                    }
                }
                ui.menu_button("…", |ui| preset_menu(ui, core));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("⚙").clicked() {
                        self.settings = !self.settings;
                        self.sel = None;
                    }
                    ui.label(RichText::new(s.title()).color(s.color())).on_hover_text(s.detail());
                    dot(ui, s.color());
                });
            });
            if matches!(s, Status::NoController | Status::Untested | Status::Unrecognised) {
                ui.label(RichText::new(s.detail()).color(s.color()));
            }
            if core.first_run {
                ui.horizontal(|ui| {
                    ui.label("First time? Set both of ACE's vibration sliders to 0. If the triggers feel heavy, try Light.");
                    if ui.button("Got it").clicked() {
                        core.first_run = false;
                    }
                });
            }
        });
        let open = self.sel.is_some() || self.settings;
        if open {
            Panel::right("c-inspect").exact_size(380.0).resizable(false).frame(Frame::new().fill(PANEL).inner_margin(14)).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if self.settings {
                        ui.heading("App settings");
                        settings(ui, core);
                    } else if let Some(e) = self.sel {
                        self.inspect(ui, core, e);
                    }
                });
            });
        }
        Panel::bottom("c-time").resizable(false).frame(Frame::new().fill(Color32::from_rgb(24, 27, 33)).inner_margin(12)).show(ui, |ui| self.timeline(ui, core));
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| self.pad(ui, core));
    }

    fn pick(&mut self, e: usize) {
        self.settings = false;
        self.sel = if self.sel == Some(e) { None } else { Some(e) };
    }

    fn inspect(&mut self, ui: &mut Ui, core: &mut Core, e: usize) {
        let o = EFFECTS[e].output;
        ui.label(weak(OUTPUTS.iter().find(|x| x.0 == o).unwrap().1).size(12.0));
        ui.horizontal_wrapped(|ui| {
            for x in (0..EFFECTS.len()).filter(|&x| EFFECTS[x].output == o) {
                let dotted = if core.preset().now.same_effect(&core.preset().orig, x) { "" } else { " *" };
                if ui.selectable_label(x == e, format!("{}{dotted}", EFFECTS[x].name)).clicked() {
                    self.sel = Some(x);
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            switch(ui, &mut core.now().on[e], EFFECTS[e].name);
            ui.heading(EFFECTS[e].name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                play_button(ui, core, What::Effect(e), "Only this", false);
            });
        });
        ui.label(weak(EFFECTS[e].says));
        style_picker(ui, core, e);
        if matches!(e, BRAKE_W | THROTTLE_W) {
            let w = ui.available_width();
            curve(ui, core, e, vec2(w, 150.0));
        } else if e == LIGHTS {
            lights(ui, core, 100.0);
        }
        params(ui, core, e, true, 130.0);
        params(ui, core, e, false, 130.0);
        if !core.preset().now.same_effect(&core.preset().orig, e) && ui.button("Reset this effect").clicked() {
            let p = &mut core.presets[core.cur];
            let orig = p.orig.clone();
            p.now.copy_effect(&orig, e);
        }
    }

    /// The controller, with each gain beside the part it changes.
    fn pad(&mut self, ui: &mut Ui, core: &mut Core) {
        let full = ui.available_rect_before_wrap();
        let k = ((full.width() / 2.0 - 172.0) / 178.0).min(full.height() / 330.0).clamp(0.5, 1.3);
        let c = full.center() + vec2(0.0, 14.0 * k);
        let at = |x: f32, y: f32| c + vec2(x, y) * k;
        let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(at(x, y), vec2(w, h) * k);
        let pa = ui.painter().clone();
        let max = |es: &[usize], core: &Core| es.iter().map(|&e| core.live(e)).fold(0.0, f32::max);
        let (bw, tw) = (core.live(BRAKE_W), core.live(THROTTLE_W));
        let (be, te) = (max(&[ABS, LOCK], core), max(&[TC, SPIN, LIMITER], core));
        let gr = max(&[KERBS, OFF, FRONT, REAR, SHIFT, HIT], core).max(core.live(ROAD) * 0.25).max(core.live(ENGINE) * 0.25);
        let body = Color32::from_rgb(58, 64, 76);
        let glow = |base: Color32, col: Color32, l: f32| base.lerp_to_gamma(col, l.clamp(0.0, 1.0));
        let sel_out = self.sel.map(|e| EFFECTS[e].output);
        let edge = |o: Output, hov: bool| if sel_out == Some(o) { Stroke::new(2.5, ACCENT) } else if hov { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, LINE) };
        let hit = |ui: &mut Ui, r: Rect, n: &str| ui.interact(r, ui.scope_id().with(n), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);

        let (l2, r2) = (rect(-120.0, -98.0, 78.0, 44.0), rect(120.0, -98.0, 78.0, 44.0));
        let (gl, gg) = (rect(-128.0, 48.0, 74.0, 150.0), rect(128.0, 48.0, 74.0, 150.0));
        let bar = rect(0.0, -42.0, 138.0, 66.0);
        let (a, b, d1, d2, l) = (hit(ui, l2, "l2"), hit(ui, r2, "r2"), hit(ui, gl, "gl"), hit(ui, gg, "gr"), hit(ui, bar, "bar"));
        let rk = 14.0 * k;
        pa.rect(l2, rk, glow(glow(body, ACCENT, bw * 0.5), AMBER, be), edge(Output::Brake, a.hovered()), StrokeKind::Outside);
        pa.rect(r2, rk, glow(glow(body, ACCENT, tw * 0.5), AMBER, te), edge(Output::Throttle, b.hovered()), StrokeKind::Outside);
        let hov = d1.hovered() || d2.hovered();
        for g in [gl, gg] {
            pa.rect(g, 34.0 * k, glow(body, GREEN, gr), edge(Output::Grips, hov), StrokeKind::Outside);
        }
        pa.rect_filled(rect(0.0, -20.0, 300.0, 110.0), 30.0 * k, body);
        pa.rect(bar, 10.0 * k, Color32::from_rgb(34, 37, 45), Stroke::new(5.0 * k, core.lightbar()), StrokeKind::Outside);
        if sel_out == Some(Output::Lightbar) || l.hovered() {
            pa.rect_stroke(bar.expand(6.0 * k), 14.0 * k, edge(Output::Lightbar, l.hovered()), StrokeKind::Outside);
        }
        for x in [-58.0, 58.0] {
            pa.circle(at(x, 20.0), 20.0 * k, Color32::from_rgb(34, 37, 45), Stroke::new(1.0, LINE));
        }
        let small = FontId::proportional(13.0);
        pa.text(l2.center(), Align2::CENTER_CENTER, "L2", small.clone(), Color32::WHITE);
        pa.text(r2.center(), Align2::CENTER_CENTER, "R2", small, Color32::WHITE);
        for (r, e) in [(&a, ABS), (&b, TC), (&d1, KERBS), (&d2, KERBS), (&l, LIGHTS)] {
            if r.clicked() {
                self.pick(e);
            }
        }
        // Gains, beside what they change.
        let gain = |ui: &mut Ui, core: &mut Core, p: Pos2, g: usize| {
            let r = Rect::from_min_size(p, vec2(150.0, 46.0));
            let mut u = ui.new_child(UiBuilder::new().max_rect(r));
            u.spacing_mut().item_spacing = vec2(4.0, 2.0);
            u.label(RichText::new(GAINS[g].0).size(12.5)).on_hover_text(GAINS[g].1);
            u.horizontal(|ui| {
                ui.spacing_mut().slider_width = 88.0;
                ui.add(Slider::new(&mut core.gains[g], 0.0..=150.0).step_by(1.0).show_value(false));
                ui.add(DragValue::new(&mut core.gains[g]).range(0.0..=150.0).suffix("%").fixed_decimals(0));
            });
        };
        let left = (at(-178.0, 0.0).x - 158.0).max(full.left() + 8.0);
        let right = (at(178.0, 0.0).x + 8.0).min(full.right() - 158.0);
        gain(ui, core, pos2(left, at(0.0, -120.0).y), 0);
        gain(ui, core, pos2(right, at(0.0, -120.0).y), 1);
        gain(ui, core, pos2(left, at(0.0, 20.0).y), 3);
        gain(ui, core, pos2(right, at(0.0, 20.0).y), 2);
        gain(ui, core, pos2(c.x - 75.0, at(0.0, -158.0).y), 4);
        if self.sel.is_none() && !self.settings {
            pa.text(full.center_bottom() - vec2(0.0, 8.0), Align2::CENTER_BOTTOM, "Click a part of the controller to change it", FontId::proportional(13.0), WEAK);
        }
    }

    fn timeline(&mut self, ui: &mut Ui, core: &mut Core) {
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("c-scn").width(200.0).selected_text(SCENARIOS[self.scenario].name).show_ui(ui, |ui| {
                for (i, s) in SCENARIOS.iter().enumerate() {
                    if ui.selectable_value(&mut self.scenario, i, s.name).clicked() {
                        core.play = None;
                    }
                }
            });
            play_button(ui, core, What::Scenario(self.scenario), "Loop it", true);
            if core.play.is_some() {
                hold_prompt(ui, core);
            } else if let Some(no) = core.no_test() {
                ui.label(weak(no));
            } else {
                ui.add(Label::new(weak("Change anything while it loops. Click a lane to open that effect.")).truncate());
            }
        });
        let s = &SCENARIOS[self.scenario];
        let mut lanes: Vec<usize> = vec![];
        for ev in s.events {
            if !lanes.contains(&ev.0) {
                lanes.push(ev.0);
            }
        }
        lanes.sort();
        for &e in &lanes {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                let on = core.preset().now.on[e];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 19.0), Sense::click());
                let pa = ui.painter();
                if self.sel == Some(e) || resp.hovered() {
                    pa.rect_filled(r, 4.0, Color32::from_rgb(44, 49, 60));
                }
                let name = if e == THROTTLE_W { "Throttle weight" } else if e == BRAKE_W { "Brake weight" } else { EFFECTS[e].name };
                pa.text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(13.0), if on { TEXT } else { WEAK });
                let tr = Rect::from_min_max(r.left_top() + vec2(130.0, 3.0), r.right_bottom() - vec2(4.0, 3.0));
                let x = |t: f32| tr.left() + t / s.secs * tr.width();
                for ev in s.events.iter().filter(|ev| ev.0 == e) {
                    let b = Rect::from_x_y_ranges(x(ev.1)..=x(ev.2).max(x(ev.1) + 5.0), tr.y_range());
                    let col = match EFFECTS[e].output { Output::Grips => GREEN, Output::Lightbar => Color32::from_rgb(200, 120, 230), _ if e == BRAKE_W || e == THROTTLE_W => ACCENT, _ => AMBER };
                    pa.rect_filled(b, 3.0, if on { col.gamma_multiply(0.25 + 0.6 * core.live(e).max(0.3 * ev.3)) } else { Color32::from_rgb(52, 57, 68) });
                }
                if let (true, Some(p)) = (core.playing(What::Scenario(self.scenario)), &core.play) {
                    pa.vline(x(p.t), r.y_range(), Stroke::new(1.5, Color32::WHITE));
                }
                if resp.clicked() {
                    self.pick(e);
                }
            });
        }
    }
}
