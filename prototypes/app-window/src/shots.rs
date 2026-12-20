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
