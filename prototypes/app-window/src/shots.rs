//! Renders each variant off-screen, to check layouts without a window: `cargo test`.
//! Pictures go to `target/shots`.

use super::*;
use crate::model::*;
use egui_kittest::Harness;

fn shot(name: &str, v: usize, secs: f32, set: impl FnOnce(&mut App)) {
    let mut app = App::new(v);
    set(&mut app);
    let mut themed = false;
    let mut h = Harness::builder().with_size(vec2(1000.0, 760.0)).with_pixels_per_point(1.0).with_step_dt(1.0 / 30.0).with_accessibility_check(false).wgpu().build_ui(move |ui| {
        if !themed {
            theme(ui.ctx());
            themed = true;
        }
        app.show(ui);
    });
    h.run_steps((secs * 30.0) as usize + 3);
    std::fs::create_dir_all("target/shots").unwrap();
    h.render().unwrap().save(format!("target/shots/{name}.png")).unwrap();
}
fn open(app: &mut App, e: usize) {
    app.a.page = a::Page::Feel;
    (app.a.sel, app.a.fine) = (e, true);
    (app.b.gain, app.b.effect) = (Some(EFFECTS[e].gain), Some(e));
    app.c.sel = Some(e);
    app.core.now().vals[e][0] *= 0.7;
}
fn play(app: &mut App, s: usize) {
    (app.b.scenario, app.c.scenario) = (s, s);
    app.core.toggle(What::Scenario(s), true);
}

#[test]
fn home() {
    for v in 0..3 {
        shot(&format!("{v}-home"), v, 0.1, |_| ());
    }
}
#[test]
fn first() {
    for v in 0..3 {
        shot(&format!("{v}-first"), v, 0.1, |a| (a.core.first_run, a.tray, a.core.status) = (true, true, Status::Untested));
    }
}
#[test]
fn abs() {
    for v in 0..3 {
        shot(&format!("{v}-abs"), v, 4.0, |a| {
            open(a, ABS);
            a.core.force = false;
            play(a, 0);
        });
    }
}
#[test]
fn weight() {
    for v in 0..3 {
        shot(&format!("{v}-weight"), v, 0.1, |a| {
            open(a, BRAKE_W);
            a.core.gains[0] = 80.0;
        });
    }
}
#[test]
fn rest() {
    shot("0-engine", 0, 0.1, |a| open(a, ENGINE));
    shot("1-front", 1, 0.1, |a| open(a, FRONT));
    shot("2-lights", 2, 0.1, |a| open(a, LIGHTS));
    shot("0-try", 0, 3.0, |a| {
        a.a.page = a::Page::Try;
        play(a, 4);
    });
    shot("0-settings", 0, 0.1, |a| a.a.page = a::Page::Settings);
    shot("2-waiting", 2, 0.5, |a| play(a, 4));
    shot("0-force", 0, 0.1, |a| a.core.dialog = Some(Dialog::ForceTest(5.5)));
}

fn wide(name: &str, e: Option<usize>, s: Option<usize>, secs: f32) {
    shot(name, 3, secs, |a| {
        a.d.wide = true;
        if let Some(e) = e {
            a.d.open(e);
            a.core.explain = Some((e, 4.min(EFFECTS[e].params.len() - 1)));
        }
        if let Some(s) = s {
            a.d.c.scenario = s;
            a.d.test = true;
            a.core.toggle(What::Scenario(s), true);
        }
    });
}
#[test]
fn d_narrow() {
    shot("3-home", 3, 0.1, |a| a.core.first_run = true);
    shot("3-abs", 3, 1.0, |a| a.d.open(ABS));
    shot("3-rear", 3, 1.0, |a| {
        a.d.open(REAR);
        a.core.toggle(What::Effect(REAR), false);
    });
    shot("3-rumble", 3, 1.0, |a| {
        a.core.haptics = false;
        a.d.open(ROAD);
        a.core.now().style[ROAD] = crate::model::Style::Ours;
    });
    shot("3-custom", 3, 1.0, |a| {
        a.d.open(ROAD);
        a.core.now().style[ROAD] = crate::model::Style::Ours;
    });
    shot("3-settings", 3, 0.1, |a| a.d.settings = true);
}
#[test]
fn d_wide() {
    wide("3w-home", None, None, 0.1);
    wide("3w-weight", Some(BRAKE_W), Some(0), 2.6);
    wide("3w-abs", Some(ABS), Some(0), 4.0);
    wide("3w-hit", Some(HIT), Some(8), 5.2);
    wide("3w-lights", Some(LIGHTS), None, 1.0);
    wide("3w-spin", Some(SPIN), None, 1.0);
    wide("3w-brake", Some(BRAKE_W), None, 1.0);
    wide("3w-rear", Some(REAR), None, 1.0);
    wide("3w-kerbs", Some(KERBS), Some(5), 4.4);
}

#[test]
fn d_popover() {
    let mut app = App::new(3);
    app.d.open(ABS);
    let mut themed = false;
    let mut h = Harness::builder().with_size(vec2(1000.0, 760.0)).with_pixels_per_point(1.0).with_step_dt(1.0 / 30.0).with_accessibility_check(false).wgpu().build_ui(move |ui| {
        if !themed {
            theme(ui.ctx());
            themed = true;
        }
        app.show(ui);
    });
    h.run_steps(40);
    let p = pos2(350.0, 538.0); // Duty cycle
    h.hover_at(p);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    h.run_steps(6);
    h.render().unwrap().save("target/shots/3-popover.png").unwrap();
}
