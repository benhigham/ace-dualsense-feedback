//! PROTOTYPE. The controller drawings and the graphs of what an effect feels like. Line art of our
//! own, in the manner of Sony's PlayStation Accessories app: triggers from the side, the rest from
//! the front.

use crate::core::*;
use crate::model::{Style, *};
use crate::widgets::*;
use eframe::egui::*;

/// What an effect is doing `t` seconds after it starts: how hard the trigger pushes back, and how
/// much it buzzes, each 0 to 1. `base` is the resistance it starts from. Follows issue #9's model.
pub fn event_at(core: &Core, c: &Comp, e: usize, t: f32, secs: f32, base: f32) -> (f32, f32) {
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
pub fn resistance(core: &Core, throttle: bool, x: f32) -> f32 {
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
pub fn feel_graph(ui: &mut Ui, core: &Core, c: &Comp, e: usize, size: Vec2) {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let pa = ui.painter().with_clip_rect(r);
    pa.rect_filled(r, 6.0, Color32::from_rgb(17, 19, 24));
    let q = r.shrink2(vec2(8.0, 7.0));
    let n = q.width() as usize;
    if EFFECTS[e].output != Output::Grips {
        let throttle = EFFECTS[e].output == Output::Throttle;
        let base = resistance(core, throttle, 0.6);
        let mut pts = vec![];
        for i in 0..n {
            let t = i as f32 / n as f32 * 1.3 - 0.15;
            let (f, b) = if t < 0.0 { (base, 0.0) } else { event_at(core, c, e, t, 0.8, base) };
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

/// A smooth closed line through the points.
fn smooth(p: &[(f32, f32)], f: impl Fn(f32, f32) -> Pos2) -> Vec<Pos2> {
    let n = p.len();
    let mut out = vec![];
    for i in 0..n {
        let (a, b, c, d) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
        for s in 0..10 {
            let t = s as f32 / 10.0;
            let q = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            out.push(f(q(a.0, b.0, c.0, d.0), q(a.1, b.1, c.1, d.1)));
        }
    }
    out
}

const EDGE: Color32 = Color32::from_rgb(125, 133, 150);

/// The controller from the front. Haptics ripple out of the grips: bigger is stronger, faster is a
/// higher frequency. Returns the gain of a part that was clicked.
pub fn front(ui: &mut Ui, core: &Core, full: Rect, light: Option<Color32>) -> Option<usize> {
    let k = (full.width() / 420.0).min(full.height() / 290.0);
    let c = full.center() - vec2(0.0, 6.0 * k);
    let at = |x: f32, y: f32| c + vec2(x, y) * k;
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(at(x, y), vec2(w, h) * k);
    let pa = ui.painter().with_clip_rect(full);
    let time = ui.input(|i| i.time) as f32;
    // Ripples, behind the outline. A kerb is felt on its own side.
    let c_now = &core.preset().now;
    for e in [ENGINE, ROAD, KERBS, OFF, FRONT, REAR, SHIFT, HIT] {
        let v = &c_now.vals[e];
        let l = core.live(e) * (v[0] / 100.0 * core.gains[3] / 100.0 * if e == ENGINE { 8.0 } else { 1.0 }).min(1.0);
        if l < 0.02 {
            continue;
        }
        let hz = match e { KERBS | ROAD | SHIFT => v[3], _ => v[2] };
        let right_only = e == KERBS && core.play.as_ref().is_some_and(|p| p.what == What::Scenario(5) && p.t < 2.4);
        for (side, x) in [(0, -150.0), (1, 150.0)] {
            if e == KERBS && core.play.is_some() && matches!(core.play.as_ref().unwrap().what, What::Scenario(_)) && right_only != (side == 1) {
                continue;
            }
            for n in 0..4 {
                let t = (time * (hz / 60.0).clamp(0.5, 2.5) + n as f32 / 4.0).fract();
                let col = GREEN.gamma_multiply((1.0 - t) * (0.45 + 0.55 * l));
                pa.circle_stroke(at(x, 62.0), (12.0 + t * (20.0 + 75.0 * l)) * k, Stroke::new((1.0 + 2.5 * l) * k.max(0.6), col));
            }
        }
    }
    let half = [(0.0, -78.0), (60.0, -80.0), (98.0, -90.0), (140.0, -88.0), (166.0, -66.0), (182.0, -18.0), (194.0, 42.0), (198.0, 92.0), (186.0, 122.0), (162.0, 128.0), (140.0, 108.0), (116.0, 66.0), (92.0, 48.0), (46.0, 46.0)];
    let mut pts: Vec<(f32, f32)> = half.to_vec();
    pts.push((0.0, 46.0));
    pts.extend(half.iter().skip(1).rev().map(|&(x, y)| (-x, y)));
    let mut outline = smooth(&pts, at);
    outline.push(outline[0]);
    let line = Stroke::new(1.8, EDGE);
    let mut hit = None;
    let mut part = |r: Rect, n: &str, g: usize| {
        let resp = ui.interact(r.intersect(full), ui.scope_id().with(("front", n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(core.gain_name(g));
        if resp.clicked() {
            hit = Some(g);
        }
        resp.hovered()
    };
    let most = |es: &[usize]| es.iter().map(|&e| core.live(e)).fold(0.0, f32::max);
    for (i, (x, es, n)) in [(-120.0, &[ABS, LOCK][..], "L2"), (120.0, &[TC, SPIN, LIMITER][..], "R2")].into_iter().enumerate() {
        let r = rect(x, -108.0 + 7.0 * core.held[i], 58.0, 24.0);
        let hov = part(r.expand(6.0), n, 2);
        let col = EDGE.lerp_to_gamma(AMBER, most(es));
        pa.rect_stroke(r, 8.0 * k, Stroke::new(if hov { 3.0 } else { 1.8 }, col), StrokeKind::Inside);
        if k > 0.6 {
            pa.text(r.center(), Align2::CENTER_CENTER, n, FontId::proportional(11.0), WEAK);
        }
    }
    let grips = part(rect(-160.0, 60.0, 70.0, 130.0), "gl", 3) | part(rect(160.0, 60.0, 70.0, 130.0), "gr", 3);
    if grips {
        for x in [-160.0, 160.0] {
            pa.circle_filled(at(x, 66.0), 26.0 * k, GREEN.gamma_multiply(0.18));
        }
    }
    pa.line(outline, line);
    let pad = rect(0.0, -40.0, 132.0, 66.0);
    let hov = part(pad, "pad", 4);
    let lc = light.unwrap_or_else(|| core.lightbar());
    for i in (1..6).rev() {
        pa.rect_stroke(pad.expand((1.0 + i as f32 * 2.0) * k), 10.0 * k, Stroke::new(2.5 * k, lc.gamma_multiply(0.3 / i as f32)), StrokeKind::Outside);
    }
    pa.rect(pad, 9.0 * k, Color32::from_rgb(22, 24, 30), Stroke::new(3.0 * k, lc), StrokeKind::Outside);
    if hov {
        pa.rect_stroke(pad.expand(6.0 * k), 12.0 * k, Stroke::new(1.0, Color32::WHITE), StrokeKind::Outside);
    }
    for s in [-1.0, 1.0] {
        pa.circle_stroke(at(54.0 * s, 20.0), 23.0 * k, line);
        pa.circle_stroke(at(54.0 * s, 20.0), 15.0 * k, Stroke::new(1.0, EDGE.gamma_multiply(0.6)));
        for (x, y) in [(0.0, -15.0), (15.0, 0.0), (0.0, 15.0), (-15.0, 0.0)] {
            pa.circle_stroke(at(126.0 * s + x, -36.0 + y), 6.5 * k, Stroke::new(1.0, EDGE.gamma_multiply(0.8)));
        }
    }
    hit
}

/// One trigger from the side, following the real one. The ticks show how hard it pushes back along
/// the press. Here the mouse can press it too.
pub fn side_view(ui: &mut Ui, core: &mut Core, r: Rect, throttle: bool, e: Option<usize>) {
    let i = throttle as usize;
    let resp = ui.interact(r, ui.scope_id().with(("side", i)), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
    if let Some(p) = resp.interact_pointer_pos() {
        core.press[i] = Some(((p.y - r.top()) / r.height() * 1.3 - 0.2).clamp(0.0, 1.0));
        ui.ctx().request_repaint();
    }
    let big = e.is_some();
    let pa = ui.painter().with_clip_rect(r);
    let k = if big { r.height() / 190.0 } else { (r.width() / 285.0).min(r.height() / 190.0) };
    // L2 faces left and R2 faces right, as they sit in the hands.
    let flip = if throttle { 1.0 } else { -1.0 };
    let pivot = if big { pos2(r.left() + r.width() * if throttle { 0.42 } else { 0.28 }, r.top() + 78.0 * k) } else { pos2(r.center().x + 45.0 * k * flip, r.center().y - 10.0 * k) };
    let x = core.held[i];
    let base = resistance(core, throttle, x);
    let evs: &[usize] = if throttle { &[TC, SPIN, LIMITER] } else { &[ABS, LOCK] };
    let ev = e.filter(|e| evs.contains(e)).unwrap_or_else(|| *evs.iter().max_by(|&&a, &&b| core.live(a).total_cmp(&core.live(b))).unwrap());
    let t = ui.input(|i| i.time) as f32;
    // Slowed to a third, so the pulses can be seen.
    let playing = core.live(ev) > 0.05;
    let (f, buzz) = if playing { event_at(core, &core.preset().now, ev, 0.3 + (t / 3.0) % 0.5, 2.0, base) } else { (base, 0.0) };
    let a = x * 0.42 - (f - base) * 0.06 + buzz * 0.03 * (t * 70.0).sin();
    let put = |x: f32, y: f32| pivot + vec2(x * flip, y) * k;
    let turn = |x: f32, y: f32| {
        let q = emath::Rot2::from_angle(a) * vec2(x, y);
        put(q.x, q.y)
    };
    let mut body = smooth(&[(0.0, -42.0), (-40.0, -54.0), (-92.0, -42.0), (-140.0, -4.0), (-170.0, 48.0), (-166.0, 78.0), (-140.0, 82.0), (-100.0, 58.0), (-55.0, 38.0), (-14.0, 30.0), (4.0, 6.0), (8.0, -20.0)], put);
    body.push(body[0]);
    pa.line(body, Stroke::new(1.8, EDGE));
    let col = EDGE.lerp_to_gamma(if buzz > 0.0 { AMBER } else { ACCENT }, if x > 0.02 { (0.3 + 0.7 * f.max(buzz)).min(1.0) } else { 0.0 });
    let mut lever = smooth(&[(0.0, -38.0), (24.0, -36.0), (46.0, -20.0), (58.0, 6.0), (61.0, 34.0), (52.0, 42.0), (42.0, 34.0), (36.0, 12.0), (22.0, -4.0), (4.0, -8.0)], turn);
    lever.push(lever[0]);
    pa.line(lever, Stroke::new(3.0 * k.clamp(0.6, 1.3), col));
    for n in 0..=24 {
        let s = n as f32 / 24.0;
        let an = -0.75 + s * 1.5;
        let res = resistance(core, throttle, s);
        let d = vec2(an.cos(), an.sin());
        let on = s <= x && x > 0.02;
        pa.line_segment([put(d.x * 80.0, d.y * 80.0), put(d.x * (84.0 + 26.0 * res), d.y * (84.0 + 26.0 * res))], Stroke::new(2.0, if on { if buzz > 0.0 { AMBER } else { ACCENT } } else { LINE }));
    }
    if big {
        let tx = r.left() + r.width() * 0.72;
        let line = |y: f32, s: String, c: Color32, sz: f32| {
            pa.text(pos2(tx, r.top() + y * k), Align2::LEFT_TOP, s, FontId::proportional(sz), c);
        };
        line(18.0, "Pressed".into(), WEAK, 12.5);
        line(34.0, format!("{:.0}%", x * 100.0), Color32::WHITE, 22.0);
        line(74.0, "Pushing back".into(), WEAK, 12.5);
        line(90.0, if buzz > 0.0 { "vibrating".into() } else { format!("{:.0}%", if x > 0.02 { f * 100.0 } else { 0.0 }) }, if buzz > 0.0 { AMBER } else { Color32::WHITE }, 22.0);
        if x < 0.02 {
            line(140.0, format!("Squeeze {} to try it", if throttle { "R2" } else { "L2" }), AMBER, 13.0);
        }
    } else {
        let label = if playing { EFFECTS[ev].name } else if x > 0.02 { "Resistance" } else { "" };
        pa.text(put(-82.0, 0.0) - vec2(0.0, 8.0), Align2::CENTER_CENTER, if throttle { "R2" } else { "L2" }, FontId::proportional(13.0), WEAK);
        pa.text(put(-82.0, 0.0) + vec2(0.0, 9.0), Align2::CENTER_CENTER, label, FontId::proportional(12.5), if playing { AMBER } else { ACCENT });
    }
}
