//! PROTOTYPE for issue #29: what does the app look like? Throwaway.
//!
//! Four variants of the app's window, switchable with the bar at the bottom or the arrow keys:
//! A (Pages), B (Unfold), C (Workbench) and D (B with C's timeline, the pick). ACE and the controller are faked by the same bar.
//! Run: `cargo run`, or `cargo run -- --variant B`.

mod a;
mod b;
mod c;
mod core;
mod d;
mod draw;
mod explain;
mod model;
mod widgets;

use crate::core::*;
use eframe::egui::*;
use widgets::*;

const VARIANTS: [&str; 4] = ["A · Pages", "B · Unfold", "C · Workbench", "D · Unfold, with a bigger view"];

struct App {
    v: usize,
    core: Core,
    a: a::A,
    b: b::B,
    c: c::C,
    d: d::D,
    tray: bool,
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let arg = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1).cloned());
    let app = App::new(match arg("--variant").as_deref() { Some("A") => 0, Some("B") => 1, Some("C") => 2, _ => 3 });
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_inner_size([1000.0, 760.0]).with_app_id("app-window-prototype"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("PROTOTYPE: ACE DualSense Feedback window", options, Box::new(|cc| {
        theme(&cc.egui_ctx);
        Ok(Box::new(app))
    }))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl App {
    fn new(v: usize) -> Self {
        App { v, core: Core::new(), a: Default::default(), b: Default::default(), c: Default::default(), d: Default::default(), tray: false }
    }

    fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.core.tick(&ctx);
        if ctx.memory(|m| m.focused().is_none()) && self.core.dialog.is_none() {
            let d = ctx.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
            self.v = (self.v as i32 + d).rem_euclid(4) as usize;
        }
        self.bar(ui);
        match self.v {
            0 => self.a.ui(ui, &mut self.core),
            1 => self.b.ui(ui, &mut self.core),
            2 => self.c.ui(ui, &mut self.core),
            _ => self.d.ui(ui, &mut self.core),
        }
        dialogs(&ctx, &mut self.core);
        if let Some((t, _)) = &self.core.toast {
            Area::new(Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, [0.0, -60.0]).order(Order::Foreground).show(&ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| ui.label(t));
            });
        }
        if self.tray {
            self.tray(&ctx);
        }
    }

    /// The prototype's own controls. Not part of any design.
    fn bar(&mut self, ui: &mut Ui) {
        Panel::bottom("proto").resizable(false).frame(Frame::new().fill(Color32::from_rgb(245, 225, 80)).inner_margin(6)).show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(Color32::BLACK);
            for w in [&mut ui.visuals_mut().widgets.inactive] {
                w.weak_bg_fill = Color32::from_rgb(225, 200, 50);
                w.bg_fill = Color32::from_rgb(200, 175, 40);
            }
            ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(210, 180, 40);
            ui.visuals_mut().widgets.active.weak_bg_fill = Color32::from_rgb(200, 170, 40);
            ui.visuals_mut().widgets.open.weak_bg_fill = Color32::from_rgb(200, 170, 40);
            ui.horizontal_wrapped(|ui| {
                if ui.button("⏴").clicked() {
                    self.v = (self.v + 3) % 4;
                }
                ui.label(RichText::new(VARIANTS[self.v]).size(16.0).color(Color32::BLACK));
                if ui.button("⏵").clicked() {
                    self.v = (self.v + 1) % 4;
                }
                ui.separator();
                ui.label("Pretend:");
                ui.menu_button(self.core.status.title(), |ui| {
                    ui.visuals_mut().override_text_color = None;
                    for s in Status::ALL {
                        ui.selectable_value(&mut self.core.status, s, s.title());
                    }
                });
                ui.checkbox(&mut self.core.first_run, "first run");
                ui.checkbox(&mut self.tray, "tray menu");
                ui.checkbox(&mut self.core.firmware_has_force, "supports pulsed force");
                ui.checkbox(&mut self.core.auto_hold, "triggers press themselves");
                if !self.core.auto_hold {
                    ui.checkbox(&mut self.core.hold[0], "L2");
                    ui.checkbox(&mut self.core.hold[1], "R2");
                }
            });
        });
    }

    /// A drawing of the tray icon and its menu.
    fn tray(&mut self, ctx: &Context) {
        Area::new(Id::unique("tray")).anchor(Align2::RIGHT_BOTTOM, [-16.0, -56.0]).order(Order::Foreground).show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(230.0);
                let s = self.core.status;
                ui.horizontal(|ui| {
                    dot(ui, s.color());
                    ui.label(strong(s.title()));
                });
                ui.separator();
                for i in 0..self.core.presets.len() {
                    let n = self.core.presets[i].name.clone();
                    ui.radio_value(&mut self.core.cur, i, n);
                }
                ui.separator();
                let _ = ui.add(Button::new("Open").frame(false));
                let _ = ui.add(Button::new("Quit").frame(false));
                ui.label(weak("(tray menu: a drawing, not a real one)").size(11.0));
            });
        });
    }
}


#[cfg(test)]
mod shots;
