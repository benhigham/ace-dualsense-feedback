//! PROTOTYPE. "What does this do?", after Gran Turismo 7's car settings: a technical label, then what
//! it is, what lower and higher do, and what it affects. The pictures come from the feel model
//! itself, with only this setting changed.

use crate::core::*;
use crate::draw::*;
use crate::model::{Style, *};
use crate::widgets::*;
use eframe::egui::*;

/// What it is, lower, higher, and anything worth knowing.
fn words(e: usize, label: &str) -> [&'static str; 4] {
    match label {
        "Initial force" => ["How hard the trigger pushes back as you start to press.", "Light to the touch. Easy to rest a finger on.", "Firm from the start. Harder to press by accident.", ""],
        "Force at the wall" => ["How hard it pushes back just before the wall, the firmer part near the end of the press.", "A light press that firms up suddenly.", "Firms up steadily, so the wall is less of a step.", "The gap between this and End force is how clearly you feel the wall."],
        "Wall position" => ["How far you press before the trigger firms up.", "The wall comes early, after a short press.", "The wall comes late, close to fully pressed.", "On the brake, it helps to put the wall just before the tyres reach their limit."],
        "End force" => ["How hard it pushes back when fully pressed.", "Easy to hold at full. Kinder on long drives.", "Hard work to hold at full.", "If your hands get tired, lower this first."],
        "Pulse force" => ["How hard the trigger pushes back at the top of each pulse.", "Soft taps that blend into the resistance.", "Sharp kicks that push your finger back.", "It only stands out when it's higher than the resistance you're already pressing against."],
        "Pulse depth" => ["How much of the resistance lets go between pulses.", "The trigger stays firm, with a gentle ripple.", "The trigger falls away between pulses, so each one is distinct.", "Works with Pulse force: one sets the peaks, the other the dips."],
        "Pulse frequency" => ["How many pulses you feel each second.", "Slow, separate knocks.", "A fast flutter that blurs into a buzz.", "Real ABS pulses roughly 10 to 20 times a second."],
        "Duty cycle" => ["How much of each pulse is spent pushing back.", "Short taps with long gaps.", "Long pushes with short gaps. Feels heavier.", ""],
        "Burst amplitude" => ["How strong each short burst of vibration is.", "A light tickle.", "A strong buzz.", "The trigger keeps its resistance between bursts."],
        "Burst duration" => ["How long each burst lasts.", "Quick ticks.", "Longer buzzes, with less resistance left between them.", "Raise this and Pulse frequency together and the bursts join up."],
        "Burst frequency" => ["How fast the trigger shakes during a burst.", "A coarse rattle.", "A fine, smooth buzz.", ""],
        "Amplitude" => ["How strongly the trigger vibrates.", "A light buzz.", "A strong shake.", "While it vibrates, a trigger can't push back. That's a limit of the controller."],
        "Drop depth" => ["How much of the resistance disappears.", "The trigger softens a little. Easy to miss.", "The trigger goes completely loose.", "Below about half, most people won't notice it while driving."],
        "Attack" => ["How quickly the effect reaches full strength. The word comes from sound design.", "Snaps on at once.", "Builds up gradually.", ""],
        "Release" => ["How quickly the effect fades once it's over.", "Stops dead.", "Trails off smoothly.", "A longer release hides small gaps when an effect flickers on and off."],
        "Slip threshold" => ["How much the tyre has to slip before you feel anything. 0% is rolling freely, 100% is fully locked or spinning.", "Warns you early, even for small slips.", "Only speaks up when the slip is serious.", "If it's on all the time, raise it."],
        "Full-strength slip" => ["How much slip it takes to reach full strength.", "Goes from nothing to full very quickly.", "Grows gradually, so you can judge how bad it is.", "The gap between this and Slip threshold is your working range."],
        "Slide threshold" => ["How close the tyres get to their limit before you feel it. At 100% they're gripping as hard as they can.", "You feel it building before the car slides.", "You only feel it once the car is sliding.", "The app learns each car's limit as you drive."],
        "Full-strength slide" => ["How far past the limit the tyres go before it's at full strength.", "Reaches full strength quickly.", "Keeps growing as the slide gets bigger.", ""],
        "Strength" if matches!(e, KERBS | ROAD) => ["How strongly you feel the vibration that ACE makes for this surface.", "Subtle.", "Pronounced. Above 100% is stronger than ACE intended.", ""],
        "Strength" => ["How strong the vibration is.", "Subtle. Easy to miss when other effects play.", "Strong. It can cover up quieter effects.", "All the haptics share the same two actuators, so leave room for the ones that matter."],
        "App amplitude" => ["How strong the app's own version of this surface is.", "Subtle.", "Pronounced.", ""],
        "Frequency" | "Frequency at redline" => ["How fast the grips shake. You feel it as a pitch.", "A deep thud or rumble.", "A light, crisp buzz.", "The controller shakes hardest at around 60 Hz. Away from that, you may need more strength."],
        "Modulation" => ["How fast the vibration swells and fades, which gives it a texture.", "Slow, heavy waves.", "A quick flutter.", "Keep understeer fast and oversteer slow, so you can tell them apart without thinking."],
        "Bump spacing" => ["How far apart the bumps are on the ground.", "Close together: rough gravel.", "Far apart: a lumpy field.", "The faster you go, the faster they come."],
        "Downshift ratio" => ["How strong a downshift is next to an upshift.", "Downshifts are barely there.", "Downshifts are as strong as upshifts, or stronger.", ""],
        "Duration" => ["How long the clunk lasts.", "A sharp click.", "A heavier thud.", ""],
        "Maximum duration" => ["How long the hardest hit lasts. Lighter hits are shorter.", "A short, sharp knock.", "A long, rolling crash.", ""],
        "Full-strength impact" => ["How much speed you lose in a hit before it's at full strength.", "Even small taps feel big.", "Only heavy crashes feel big.", ""],
        "Rev threshold" => ["How high the revs go before you start to feel the engine.", "You feel it through most of the rev range.", "You only feel it just before the redline.", ""],
        _ => ["How high the revs go before the light changes to this colour.", "Changes earlier.", "Changes later, closer to the redline.", "Leave a gap between the colours so you have time to react."],
    }
}

pub fn explain(ui: &mut Ui, core: &Core, e: usize, i: usize) {
    let p = &EFFECTS[e].params[i];
    let [what, low, high, tip] = words(e, p.label);
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.label).size(16.0).color(Color32::WHITE));
        ui.label(weak(format!("{} · {}", EFFECTS[e].name, p.unit)).size(12.0));
    });
    ui.add(Label::new(what).wrap());
    ui.add_space(4.0);
    let w = (ui.available_width() - 8.0) / 2.0;
    ui.horizontal_top(|ui| {
        for (title, says, at) in [("Lower", low, 0.12), ("Higher", high, 0.88)] {
            ui.vertical(|ui| {
                ui.set_width(w);
                let mut c = core.preset().now.clone();
                c.vals[e][i] = p.min + (p.max - p.min) * at;
                c.on[e] = true;
                diagram(ui, core, &c, e, i, vec2(w, 64.0));
                ui.label(strong(title).size(12.5));
                ui.add(Label::new(weak(says).size(12.5)).wrap());
            });
        }
    });
    if !tip.is_empty() {
        ui.add_space(2.0);
        ui.add(Label::new(RichText::new(tip).size(12.5)).wrap());
    }
    let o = core.preset().orig.vals[e][i];
    let short = p.unit.split(' ').next().unwrap_or("");
    ui.label(weak(format!("{} uses {}{}{short}", core.preset().name, if p.step < 1.0 { format!("{o:.1}") } else { format!("{o:.0}") }, if short == "%" { "" } else { " " })).size(12.0));
}

/// The picture that shows this setting best.
fn diagram(ui: &mut Ui, core: &Core, c: &Comp, e: usize, i: usize, size: Vec2) {
    let v = &c.vals[e];
    let label = EFFECTS[e].params[i].label;
    if matches!(e, BRAKE_W | THROTTLE_W) || label.contains("threshold") || label.contains("Full-strength") {
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let pa = ui.painter();
        pa.rect_filled(r, 6.0, Color32::from_rgb(17, 19, 24));
        let q = r.shrink(8.0);
        let at = |x: f32, y: f32| pos2(q.left() + x * q.width(), q.bottom() - y * q.height());
        let pts = if matches!(e, BRAKE_W | THROTTLE_W) {
            vec![at(0.0, v[0] / 100.0), at(v[2] / 100.0, v[1] / 100.0), at(1.0, v[3] / 100.0)]
        } else {
            let p = &EFFECTS[e].params;
            let max = p[i].max;
            // The threshold and the full-strength point, whichever is being changed.
            let (a, b) = if label.contains("threshold") {
                (v[i], if e == ENGINE { 100.0 } else { v[i + 1].max(v[i] + max * 0.1) })
            } else if e == HIT {
                (0.0, v[i])
            } else {
                (v[i - 1].min(v[i] - max * 0.05).max(0.0), v[i])
            };
            vec![at(0.0, 0.0), at(a / max, 0.0), at((b / max).min(1.0), 1.0), at(1.0, 1.0)]
        };
        pa.line(pts, Stroke::new(2.0, if EFFECTS[e].output == Output::Grips { GREEN } else { ACCENT }));
    } else if e == LIGHTS {
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let x = |p: f32| remap_clamp(p, 40.0..=100.0, r.left()..=r.right());
        ui.painter().rect_filled(r, 6.0, Color32::from_rgb(17, 19, 24));
        let b = r.shrink2(vec2(0.0, 20.0));
        ui.painter().rect_filled(Rect::from_x_y_ranges(x(v[i])..=r.right(), b.y_range()), 2.0, c.colors[i.min(2)]);
    } else {
        feel_graph(ui, core, c, e, size);
    }
}

/// What the chosen style does, for when no single setting is picked.
pub fn style_note(ui: &mut Ui, core: &Core, e: usize) {
    let s = core.preset().now.style[e];
    if s != Style::One && !s.says().is_empty() {
        ui.label(RichText::new(s.name()).size(16.0).color(Color32::WHITE));
        ui.label(s.says());
    }
    ui.label(weak("Touch any setting to see what it does."));
}
