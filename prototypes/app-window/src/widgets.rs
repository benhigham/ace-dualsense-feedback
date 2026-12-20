//! PROTOTYPE. Widgets the variants share: rows for one value, the weight curve, dialogs. Layouts are
//! not shared.

use crate::core::*;
use crate::model::*;
use eframe::egui::*;

pub const BG: Color32 = Color32::from_rgb(20, 22, 27);
pub const PANEL: Color32 = Color32::from_rgb(28, 31, 38);
pub const CARD: Color32 = Color32::from_rgb(36, 40, 49);
pub const LINE: Color32 = Color32::from_rgb(56, 62, 74);
pub const WEAK: Color32 = Color32::from_rgb(150, 157, 170);
pub const TEXT: Color32 = Color32::from_rgb(222, 226, 234);

pub fn theme(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(14, 16, 20);
        v.weak_text_color = Some(WEAK);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.selection.bg_fill = Color32::from_rgb(48, 84, 140);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.slider_trailing_fill = true;
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(5);
            w.fg_stroke.color = TEXT;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 53, 65);
        v.widgets.inactive.bg_fill = Color32::from_rgb(58, 64, 78);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(62, 69, 84);
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        for (k, f) in s.text_styles.iter_mut() {
            f.size = match k {
                TextStyle::Heading => 20.0,
                TextStyle::Small => 12.0,
                _ => 14.0,
            };
        }
    });
}

pub fn card(fill: Color32) -> Frame {
    Frame::new().fill(fill).corner_radius(8).inner_margin(12)
}
pub fn weak(s: impl Into<String>) -> RichText {
    RichText::new(s).color(WEAK)
}
pub fn strong(s: impl Into<String>) -> RichText {
    RichText::new(s).color(Color32::WHITE).strong()
}

pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(32.0, 18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.animate_bool(resp.id, *on);
    let fill = if *on { Color32::from_rgb(62, 118, 200) } else { Color32::from_rgb(60, 65, 78) };
    ui.painter().rect_filled(r, 9.0, fill);
    ui.painter().circle_filled(pos2(lerp(r.left() + 9.0..=r.right() - 9.0, t), r.center().y), 6.5, Color32::WHITE);
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 11.0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
    }
    resp.on_hover_text(format!("{name}: {}", if *on { "on" } else { "off" }))
}

/// A small bar that lights while an effect plays.
pub fn meter(ui: &mut Ui, level: f32, size: Vec2) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(46, 51, 62));
    let mut f = r;
    f.set_width(r.width() * level.clamp(0.0, 1.0));
    ui.painter().rect_filled(f, 2.0, GREEN);
}
pub fn dot(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}

/// Slider with a notch at the preset's original value, a number that can be typed, and an undo.
/// With the slider selected, arrow keys move one step.
pub fn value(ui: &mut Ui, v: &mut f32, orig: Option<f32>, min: f32, max: f32, step: f32, unit: &str, label: &str, label_w: f32) -> (bool, Option<Response>) {
    ui.push_id(label, |ui| {
    ui.horizontal(|ui| {
        let mut touched = false;
        let mut about = None;
        let changed = orig.is_some_and(|o| (o - *v).abs() > step * 0.01);
        if label_w > 0.0 {
            let (r, resp) = ui.allocate_exact_size(vec2(label_w, 20.0), if orig.is_some() { Sense::click() } else { Sense::hover() });
            let t = ui.painter().with_clip_rect(r).text(r.left_center(), Align2::LEFT_CENTER, label, FontId::proportional(14.0), TEXT);
            if orig.is_some() {
                let hot = resp.hovered() || resp.has_focus();
                let c = pos2(t.right() + 12.0, r.center().y);
                ui.painter().circle_stroke(c, 6.5, Stroke::new(1.0, if hot { ACCENT } else { LINE }));
                ui.painter().text(c, Align2::CENTER_CENTER, "?", FontId::proportional(10.0), if hot { ACCENT } else { WEAK });
                touched |= resp.clicked();
                about = Some(resp.on_hover_cursor(CursorIcon::PointingHand));
            }
        }
        let undo_w = if orig.is_some() { 24.0 } else { 0.0 };
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0 - undo_w - 16.0).max(60.0);
        let s = ui.add(Slider::new(v, min..=max).step_by(step as f64).show_value(false));
        touched |= s.changed() || s.drag_started();
        if let Some(o) = orig {
            let rad = s.rect.height() / 2.5;
            let x = remap_clamp(o, min..=max, s.rect.left() + rad..=s.rect.right() - rad);
            let c = if changed { AMBER } else { WEAK };
            ui.painter().vline(x, s.rect.center().y - 9.0..=s.rect.center().y - 4.0, Stroke::new(2.0, c));
            ui.painter().vline(x, s.rect.center().y + 4.0..=s.rect.center().y + 9.0, Stroke::new(2.0, c));
        }
        let dec = if step < 0.1 { 2 } else if step < 1.0 { 1 } else { 0 };
        let mut d = DragValue::new(v).range(min..=max).speed(step as f64 * 0.25).fixed_decimals(dec);
        let short = unit.split(' ').next().unwrap_or("");
        d = if unit == "×" { d.prefix("×") } else { d.suffix(format!(" {short}")) };
        let n = ui.add_sized([70.0, 22.0], d).on_hover_text(if unit.contains(' ') { unit } else { "Drag, or click to type" });
        touched |= n.changed() || n.gained_focus();
        if let Some(o) = orig {
            if changed {
                if ui.add_sized([20.0, 20.0], Button::new(RichText::new("⟲").color(AMBER)).frame(false)).on_hover_text("Back to the preset's value").clicked() {
                    *v = o;
                }
            } else {
                ui.add_space(20.0);
            }
        }
        (touched, about)
    }).inner
    }).inner
}

/// The settings of one effect: the main ones, or the fine tuning.
pub fn params(ui: &mut Ui, core: &mut Core, e: usize, main: bool, label_w: f32) {
    let mut abouts = vec![];
    let haptics = core.haptics;
    let pr = &mut core.presets[core.cur];
    let style = pr.now.style[e];
    for (i, p) in EFFECTS[e].params.iter().enumerate() {
        if p.main != main || !p.shown(style, haptics) {
            continue;
        }
        if e == LIGHTS && i == 3 {
            continue; // Drawn with the learned shift point.
        }
        let (touched, about) = value(ui, &mut pr.now.vals[e][i], Some(pr.orig.vals[e][i]), p.min, p.max, p.step, p.unit, p.label, label_w);
        if touched {
            core.explain = Some((e, i));
        }
        abouts.extend(about.map(|r| (r, i)));
        if p.tone {
            tone_hint(ui, pr.now.vals[e][i], label_w);
        }
    }
    // Beside the settings when there is room, otherwise over them.
    if !core.wide {
        for (r, i) in abouts {
            Popup::from_toggle_button_response(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(350.0);
                crate::explain::explain(ui, core, e, i);
            });
        }
    }
}
pub fn has_fine(core: &Core, e: usize) -> bool {
    EFFECTS[e].params.iter().any(|p| !p.main && p.shown(core.preset().now.style[e], core.haptics))
}

/// A tone changes how strongly the grips move.
fn tone_hint(ui: &mut Ui, hz: f32, label_w: f32) {
    ui.horizontal(|ui| {
        ui.add_space(label_w + if label_w > 0.0 { 8.0 } else { 0.0 });
        let w = (ui.available_width() - 106.0).max(60.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        let x = |h: f32| remap_clamp(h, 20.0..=250.0, r.left() + 8.0..=r.right() - 8.0);
        let pts: Vec<Pos2> = (0..=80).map(|i| 20.0 + i as f32 * 230.0 / 80.0).map(|h| pos2(x(h), r.bottom() - response(h) * 20.0)).collect();
        ui.painter().line(pts, Stroke::new(1.5, WEAK));
        ui.painter().circle_filled(pos2(x(hz), r.bottom() - response(hz) * 20.0), 3.5, AMBER);
        ui.label(weak(format!("{}", if response(hz) > 0.6 { "deep, strong" } else if hz < 50.0 { "deep, faint" } else if hz < 100.0 { "medium" } else { "sharp, light" })).size(12.0)).on_hover_text("The controller shakes hardest at around 60 Hz. Higher pitches are lighter but crisper, so raise the strength if one gets lost.");
    });
}

pub fn style_picker(ui: &mut Ui, core: &mut Core, e: usize) {
    if EFFECTS[e].styles.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for &s in EFFECTS[e].styles {
            let on = core.preset().now.style[e] == s;
            let orig = core.preset().orig.style[e] == s;
            let r = ui.selectable_label(on, s.name());
            if orig && !on {
                ui.painter().hline(r.rect.x_range().shrink(6.0), r.rect.bottom(), Stroke::new(2.0, AMBER));
            }
            if r.on_hover_text(if orig && !on { format!("{} The preset's own choice.", s.says()) } else { s.says().into() }).clicked() {
                core.now().style[e] = s;
            }
        }
    });
    if let Some(f) = core.fallback(e) {
        ui.label(RichText::new(format!("You'll feel {f} instead, because the pulsed force mode is off in the settings.")).color(AMBER).size(12.0));
    }
}

/// The held weight over the trigger's travel. Drag the points.
pub fn curve(ui: &mut Ui, core: &mut Core, e: usize, size: Vec2) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let live = if e == BRAKE_W { core.held[0] } else { core.held[1] };
    let gain = core.gains[EFFECTS[e].gain] / 100.0;
    let pr = &mut core.presets[core.cur];
    let r2 = r.shrink2(vec2(10.0, 10.0));
    let at = |x: f32, y: f32| pos2(r2.left() + x / 100.0 * r2.width(), r2.bottom() - y / 100.0 * r2.height());
    let pts = |v: &[f32], g: f32| vec![at(0.0, (v[0] * g).min(100.0)), at(v[2], (v[1] * g).min(100.0)), at(100.0, (v[3] * g).min(100.0))];
    let pa = ui.painter().clone();
    pa.rect_filled(r, 6.0, Color32::from_rgb(17, 19, 24));
    for y in [0.0, 50.0, 100.0] {
        pa.line_segment([at(0.0, y), at(100.0, y)], Stroke::new(1.0, Color32::from_rgb(40, 44, 54)));
    }
    if pr.now.vals[e] != pr.orig.vals[e] {
        pa.line(pts(&pr.orig.vals[e], 1.0), Stroke::new(1.5, AMBER.gamma_multiply(0.7)));
    }
    if (gain - 1.0).abs() > 0.001 {
        pa.line(pts(&pr.now.vals[e], gain), Stroke::new(1.5, GREEN.gamma_multiply(0.8)));
        pa.text(r2.left_top(), Align2::LEFT_TOP, format!("green: what you feel at {:.0}%", gain * 100.0), FontId::proportional(11.0), GREEN);
    }
    pa.line(pts(&pr.now.vals[e], 1.0), Stroke::new(2.5, ACCENT));
    if live > 0.01 {
        pa.vline(at(live * 100.0, 0.0).x, r2.y_range(), Stroke::new(2.0, Color32::WHITE));
    }
    for (n, yi) in [(0usize, 0usize), (1, 1), (2, 3)] {
        let v = &pr.now.vals[e];
        let c = at([0.0, v[2], 100.0][n], v[yi]);
        let resp = ui.interact(Rect::from_center_size(c, vec2(20.0, 20.0)), ui.scope_id().with(("curve", e, n)), Sense::drag());
        pa.circle_filled(c, if resp.hovered() || resp.dragged() { 7.0 } else { 5.0 }, Color32::WHITE);
        if let Some(q) = resp.interact_pointer_pos() {
            let v = &mut pr.now.vals[e];
            v[yi] = ((r2.bottom() - q.y) / r2.height() * 100.0).clamp(0.0, 100.0).round();
            if n == 1 {
                v[2] = ((q.x - r2.left()) / r2.width() * 100.0).clamp(10.0, 95.0).round();
            }
        }
    }
    pa.text(r.left_bottom() + vec2(10.0, -1.0), Align2::LEFT_BOTTOM, "released", FontId::proportional(10.0), WEAK);
    pa.text(r.right_bottom() + vec2(-10.0, -1.0), Align2::RIGHT_BOTTOM, "fully pressed", FontId::proportional(10.0), WEAK);
}

/// Engine speed from 60% to 100% of the redline, with the colours, and the colour choices.
pub fn lights(ui: &mut Ui, core: &mut Core, label_w: f32) {
    let w = ui.available_width().min(460.0);
    let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    let c = &core.preset().now;
    let v = c.vals[LIGHTS].clone();
    let x = |p: f32| remap_clamp(p, 60.0..=100.0, r.left()..=r.right());
    let pa = ui.painter();
    pa.rect_filled(r, 4.0, Color32::from_rgb(17, 19, 24));
    for (a, b, col) in [(v[0], v[1], c.colors[0]), (v[1], v[2], c.colors[1]), (v[2], 100.0, c.colors[2])] {
        pa.rect_filled(Rect::from_x_y_ranges(x(a)..=x(b.max(a)), r.y_range()), 0.0, col);
    }
    pa.vline(x(v[3]), r.y_range().expand(3.0), Stroke::new(2.0, Color32::WHITE));
    if v[0] > 64.0 {
        pa.text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, "off", FontId::proportional(12.0), WEAK);
    }
    ui.label(weak("Low revs to the redline. The white line is where the light flashes.").size(12.0));
    ui.horizontal(|ui| {
        for (i, n) in ["Rising", "High", "Nearly there"].iter().enumerate() {
            ui.color_edit_button_srgba(&mut core.now().colors[i]);
            ui.label(*n);
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Green, yellow, red").clicked() {
            core.now().colors = TRAFFIC;
        }
        if ui.button("Colourblind-friendly").clicked() {
            core.now().colors = CB_SAFE;
        }
    });
    let mut learned = core.preset().now.learned;
    if ui.checkbox(&mut learned, "Flash at the right moment for each car").changed() {
        core.now().learned = learned;
    }
    if learned {
        ui.label(weak("The app works it out as you drive.").size(12.0));
    } else {
        let pr = &mut core.presets[core.cur];
        let p = &EFFECTS[LIGHTS].params[3];
        value(ui, &mut pr.now.vals[LIGHTS][3], Some(pr.orig.vals[LIGHTS][3]), p.min, p.max, p.step, p.unit, p.label, label_w);
    }
}

pub fn play_button(ui: &mut Ui, core: &mut Core, w: What, text: &str, looped: bool) -> Response {
    let on = core.playing(w);
    let no = core.no_test();
    let label = if on { "⏹ Stop".to_string() } else { format!("▶ {text}") };
    let label = if text.is_empty() { if on { "⏹".into() } else { "▶".into() } } else { label };
    let r = ui.add_enabled(no.is_none(), Button::new(label).fill(if on { Color32::from_rgb(40, 100, 64) } else { Color32::from_rgb(48, 53, 65) }));
    if r.clicked() {
        core.toggle(w, looped);
    }
    r.on_hover_text("Feel it on the controller").on_disabled_hover_text(no.unwrap_or(""))
}

/// "Squeeze and hold…", with a bar for how far each trigger is pressed.
pub fn hold_prompt(ui: &mut Ui, core: &Core) {
    let needs = core.needs();
    let Some(p) = &core.play else { return };
    let which = match needs {
        [true, true] => "L2 and R2",
        [true, _] => "L2 (brake)",
        [_, true] => "R2 (throttle)",
        _ => {
            if p.count > 0.0 {
                ui.label(RichText::new(format!("Pick up the controller… {:.0}", p.count.ceil())).color(AMBER).strong());
            } else {
                ui.label("Playing. It repeats until you stop it.");
            }
            return;
        }
    };
    if p.waiting {
        ui.label(RichText::new(format!(
            "{} {which}{}",
            if p.rearm { "Let go of" } else { "Squeeze" },
            if p.rearm { ", then squeeze again to repeat" } else if p.t > 0.0 { " to carry on" } else { " to start" }
        )).color(AMBER).strong());
    } else {
        ui.label(format!("Keep squeezing {which}"));
    }
    for i in 0..2 {
        if needs[i] {
            let (r, _) = ui.allocate_exact_size(vec2(60.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, 3.0, Color32::from_rgb(46, 51, 62));
            let mut f = r;
            f.set_width(r.width() * core.held[i]);
            ui.painter().rect_filled(f, 3.0, if core.held[i] > 0.4 { GREEN } else { AMBER });
        }
    }
}

/// The … menu for the loaded preset.
pub fn preset_menu(ui: &mut Ui, core: &mut Core) {
    if ui.button("Save as…").clicked() {
        core.dialog = Some(Dialog::SaveAs(format!("My {}", core.preset().name)));
        ui.close();
    }
    if ui.add_enabled(core.preset().changed(), Button::new("Reset to original")).clicked() {
        core.reset();
        ui.close();
    }
    ui.separator();
    if !core.preset().builtin {
        if ui.button("Rename…").clicked() {
            core.dialog = Some(Dialog::Rename(core.preset().name.clone()));
            ui.close();
        }
        if ui.button("Delete…").clicked() {
            core.dialog = Some(Dialog::Delete);
            ui.close();
        }
        ui.separator();
    }
    if ui.button("Export to a file…").clicked() {
        let n = core.preset().name.clone();
        core.say(format!("Saved “{n}” as a file you can share."));
        ui.close();
    }
    if ui.button("Import a file…").clicked() {
        let mut now = core.presets[0].orig.clone();
        now.vals[ABS][0] = 100.0;
        now.style[SPIN] = crate::model::Style::Drop;
        core.presets.push(Preset { name: "Wet grip".into(), idea: "Imported".into(), builtin: false, orig: now.clone(), now });
        core.cur = core.presets.len() - 1;
        core.dialog = Some(Dialog::Imported);
        ui.close();
    }
}

pub fn settings(ui: &mut Ui, core: &mut Core) {
    let head = |ui: &mut Ui, t: &str| {
        ui.add_space(10.0);
        ui.label(strong(t));
    };
    head(ui, "Grips");
    ui.horizontal(|ui| {
        ui.selectable_value(&mut core.haptics, true, "Haptics");
        ui.selectable_value(&mut core.haptics, false, "Rumble");
    });
    ui.label(weak("Haptics are detailed enough to tell a kerb from gravel. Rumble is the simpler vibration of older controllers. Try it if you don't feel anything."));
    if core.haptics {
        ui.checkbox(&mut core.exclusive, "Exclusive audio mode");
        ui.label(weak("Haptics travel as sound. This gives the app the controller's sound device to itself, so you feel things sooner. Turn it off to use headphones plugged into the controller."));
    }
    head(ui, "Triggers");
    ui.checkbox(&mut core.force, "Pulsed force mode");
    ui.label(weak("Lets the triggers pulse without going loose. Sony doesn't document it, so an update could remove it. Turn it off if a trigger goes loose when it should pulse."));
    if ui.add_enabled(core.no_test().is_none(), Button::new("Check my controller…")).clicked() {
        core.dialog = Some(Dialog::ForceTest(0.0));
        core.held = [0.0; 2];
    }
    head(ui, "Lightbar");
    ui.horizontal(|ui| {
        ui.color_edit_button_srgba(&mut core.connected_color);
        ui.label("Colour when you're not driving");
    });
    head(ui, "Window");
    ui.checkbox(&mut core.tray_on_close, "Keep running in the tray when I close the window");
    ui.checkbox(&mut core.with_windows, "Start with Windows");
    head(ui, "Reporting a problem");
    ui.horizontal(|ui| {
        let t = if core.recording { "⏹ Stop recording" } else { "⏺ Record a drive" };
        if ui.button(t).clicked() {
            core.recording = !core.recording;
            if !core.recording {
                core.say("Saved drive-2026-12-20.acetrec. Attach it to your report.");
            }
        }
        if ui.button("Open the folder").clicked() {
            core.say("Opens the recordings folder");
        }
        ui.hyperlink_to("Report a problem", "https://github.com/benhigham/ace-dualsense-feedback/issues");
    });
    ui.label(weak("Saves the car's data as you drive, so we can see what went wrong. It stays on your PC until you send it."));
}

pub fn dialogs(ctx: &Context, core: &mut Core) {
    let Some(mut d) = core.dialog.take() else { return };
    let mut keep = true;
    let m = Modal::new(Id::unique("dialog")).show(ctx, |ui| {
        ui.set_width(380.0);
        match &mut d {
            Dialog::SaveAs(n) | Dialog::Rename(n) => {
                ui.heading("Name this preset");
                ui.text_edit_singleline(n);
            }
            Dialog::Delete => {
                ui.heading(format!("Delete “{}”?", core.preset().name));
                ui.label("This can't be undone.");
            }
            Dialog::Imported => {
                ui.heading("Imported “Wet grip”");
                ui.label("• ABS strength was too high to be safe, so it was lowered to 100%.");
                ui.label("• 1 setting came from a different version of the app and was skipped.");
                ui.label("• 3 settings were missing, so they use Balanced's values.");
            }
            Dialog::ForceTest(t) => {
                ui.heading("Check trigger pulses");
                let held = core.held[0] > 0.4;
                if !held && *t < 6.0 {
                    if core.auto_hold && *t > 1.5 {
                        core.held[0] += 0.05;
                    }
                    ui.label("Rest your finger on the brake trigger (L2) and press it about halfway. Hold it lightly and still.");
                } else if *t < 5.0 {
                    core.held[0] = 0.6;
                    ui.label("Keep it there. You should feel it pulsing.");
                    ui.add(ProgressBar::new((*t - 2.0) / 3.0).desired_height(8.0));
                } else if core.firmware_has_force {
                    ui.label(RichText::new("✔ Your controller supports the pulsed force mode.").color(GREEN));
                } else {
                    ui.label(RichText::new("The trigger didn't move.").color(AMBER));
                    ui.label("Try again with a lighter touch. If it still doesn't move, your controller doesn't support this mode.");
                }
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| match &d {
            Dialog::SaveAs(n) => {
                if ui.button("Save").clicked() {
                    let now = core.preset().now.clone();
                    let idea = format!("Made from {}", core.preset().name);
                    core.reset();
                    core.presets.push(Preset { name: n.clone(), idea, builtin: false, orig: now.clone(), now });
                    core.cur = core.presets.len() - 1;
                    keep = false;
                }
                keep &= !ui.button("Cancel").clicked();
            }
            Dialog::Rename(n) => {
                if ui.button("Rename").clicked() {
                    core.presets[core.cur].name = n.clone();
                    keep = false;
                }
                keep &= !ui.button("Cancel").clicked();
            }
            Dialog::Delete => {
                if ui.button("Delete").clicked() {
                    core.presets.remove(core.cur);
                    core.cur = 0;
                    keep = false;
                }
                keep &= !ui.button("Cancel").clicked();
            }
            Dialog::Imported => keep = !ui.button("OK").clicked(),
            Dialog::ForceTest(t) => {
                if *t > 5.0 && !core.firmware_has_force {
                    if ui.button("Turn pulsed force mode off").clicked() {
                        core.force = false;
                        keep = false;
                    }
                    if ui.button("Try again").clicked() {
                        core.held = [0.0; 2];
                        d = Dialog::ForceTest(0.0);
                        return;
                    }
                }
                keep &= !ui.button("Close").clicked();
            }
        });
    });
    if keep && !m.should_close() {
        core.dialog = Some(d);
    }
}
