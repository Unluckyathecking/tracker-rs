//! What stands beside the video while the collision tool is in use.

use super::model::{Edge, Sides};
use super::reading::{FOLLOWED, PHYSICS, Reading};
use crate::model::{Listed, Session, told};
use crate::ui::theme::palette;
use eframe::egui::{Button, CollapsingHeader, ComboBox, Response, RichText, Role, Ui, WidgetInfo};
use tracker_core::bodies::{Collision, Moving};
use tracker_core::geom::Measured;
use tracker_core::table::{Decimal, Value};

const MOMENTUM: &str = "kg m s⁻¹";
const SPEED: &str = "m s⁻¹";
const ENERGY: &str = "J";

/// Writes a value with its unit, and its uncertainty if that is known.
type Told = fn(Measured, &str) -> String;

/// As [`told`], for a value whose uncertainty would be too small. [`FOLLOWED`] has said why,
/// so here it is short enough to stay on one line.
fn told_without(value: Measured, unit: &str) -> String {
    let value = Value::measured(value).map(Value::not_known);
    let text = value.map(|value| value.with_unit(Decimal::Point, unit));
    let text = text.unwrap_or_else(|| "not known".into());
    let text = text.replace(", uncertainty not known", " (±\u{a0}unknown)");
    // A true minus sign, as in all other numbers here.
    match text.strip_prefix('-') {
        Some(rest) => format!("−{rest}"),
        None => text.replacen("(-", "(−", 1),
    }
}

/// Which two objects it is about, if there are more. Returns the lasting numbers of two
/// others once they are chosen.
pub fn objects(ui: &mut Ui, session: &Session, reading: &Reading) -> Option<[u32; 2]> {
    let all = session.objects().iter().filter(|object| object.has_marks);
    let all: Vec<&Listed> = all.collect();
    if all.len() < 3 {
        return None;
    }
    let now = [0, 1].map(|k| reading.objects[k].number);
    let mut chosen = now;
    for (k, name) in ["One object", "The other object"].into_iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            let menu = ComboBox::from_id_salt(name).selected_text(reading.objects[k].name.as_str());
            let menu = menu.show_ui(ui, |ui| {
                for object in &all {
                    ui.selectable_value(&mut chosen[k], object.number, object.name.as_str());
                }
            });
            menu.response.accessible_name(name);
        });
        // One cannot meet itself, so they change places.
        if chosen[k] == now[1 - k] {
            chosen[1 - k] = now[k];
        }
    }
    (chosen != now).then_some(chosen)
}

/// The result, or why there is none.
pub fn result(ui: &mut Ui, reading: &Reading) {
    let alert = palette(ui).on_alert;
    ui.add_space(6.0);
    let collision = match (&reading.sides, &reading.collision) {
        (Err(why), _) | (_, Some(Err(why))) => {
            ui.label(RichText::new(why).color(alert));
            return;
        }
        (_, None) => {
            ui.label("Type the mass of each object, with its unit. Add ± if you know it.");
            return;
        }
        (_, Some(Ok(collision))) => collision,
    };
    for why in &reading.warnings {
        ui.label(RichText::new(why).color(alert));
    }
    let told: Told = if reading.is_followed {
        ui.label(RichText::new(FOLLOWED).strong());
        told_without
    } else {
        ui.label(RichText::new(collision.momentum.sentence("Momentum")).strong());
        ui.label(RichText::new(collision.energy.sentence("Kinetic energy")).strong());
        told
    };
    totals(ui, collision, told);
    ui.add_space(4.0);
    ui.label(&reading.about);
    CollapsingHeader::new("Each object").show(ui, |ui| each(ui, reading, collision, told));
}

fn totals(ui: &mut Ui, collision: &Collision, told: Told) {
    let (before, after) = (&collision.before.total, &collision.after.total);
    let change = &collision.momentum_change;
    let along = [
        ("x", before.momentum.x, after.momentum.x, change.x),
        ("y", before.momentum.y, after.momentum.y, change.y),
    ];
    for (axis, before, after, change) in along {
        quantity(ui, &format!("Total momentum along {axis}"));
        ui.label(format!("Before: {}", told(before, MOMENTUM)));
        ui.label(format!("After: {}", told(after, MOMENTUM)));
        ui.label(format!("Change: {}", told(change, MOMENTUM)));
    }
    quantity(ui, "Total kinetic energy");
    let energy = |moving: &Moving| told(moving.kinetic_energy, ENERGY);
    ui.label(format!("Before: {}", energy(before)));
    ui.label(format!("After: {}", energy(after)));
    let change = &collision.kinetic_energy;
    let percent = change.percent.map(|percent| told(percent, "%"));
    let percent = percent.map_or_else(String::new, |percent| format!(", which is {percent}"));
    ui.label(format!("Change: {}{percent}", told(change.change, ENERGY)));
    if let Some(bounce) = &collision.restitution {
        quantity(ui, "Coefficient of restitution");
        let value = told(bounce.coefficient, "");
        let what = "How fast they part, divided by how fast they came together";
        ui.label(format!("{what}: {}", value.trim()));
    }
}

fn quantity(ui: &mut Ui, name: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(name).underline());
}

fn each(ui: &mut Ui, reading: &Reading, collision: &Collision, told: Told) {
    let sides = collision
        .before
        .objects
        .iter()
        .zip(&collision.after.objects);
    for (object, (before, after)) in reading.objects.iter().zip(sides) {
        quantity(ui, &object.name);
        let line = |what: &str, before: Measured, after: Measured, unit: &str| {
            let (before, after) = (told(before, unit), told(after, unit));
            format!("{what}: {before} before, {after} after")
        };
        let (v, w) = (before.velocity, after.velocity);
        ui.label(line("Velocity along x", v.x, w.x, SPEED));
        ui.label(line("Velocity along y", v.y, w.y, SPEED));
        let (p, q) = (before.momentum, after.momentum);
        ui.label(line("Momentum along x", p.x, q.x, MOMENTUM));
        ui.label(line("Momentum along y", p.y, q.y, MOMENTUM));
        let (e, f) = (before.kinetic_energy, after.kinetic_energy);
        ui.label(line("Kinetic energy", e, f, ENERGY));
    }
}

/// The frames used, and ways to change them. Returns the new ones, or nothing in their
/// place to find them from the points again.
pub fn frames(ui: &mut Ui, session: &mut Session, reading: &Reading) -> Option<Option<Sides>> {
    let mut changed = None;
    let sides = reading.sides.as_ref().ok().copied();
    ui.add_space(6.0);
    if let Some(sides) = &sides {
        ui.label(RichText::new("Frames used").strong());
        for (side, frames) in [("Before", sides.before), ("After", sides.after)] {
            let inside = reading
                .shared
                .iter()
                .filter(|frame| frames.contain(**frame));
            let (from, to) = (session.clock(frames.from), session.clock(frames.to));
            ui.label(format!("{side}: {from} to {to}, {} frames", inside.count()));
        }
        let apart = sides.further_apart(&reading.shared);
        let button = Button::new("Leave out one more frame on each side");
        let button = ui.add_enabled(apart.is_some(), button);
        let hint = "If the result changes much, they were still touching in one of those.";
        if button.on_hover_text(hint).clicked() {
            changed = Some(apart);
        }
    }
    let touching = Sides::around(session.frame(), &reading.shared);
    let button = Button::new("They touch in the frame on show");
    let button = ui.add_enabled(touching.is_some(), button);
    let hint = "Use what comes before and after this frame, without the frames right beside it.";
    let button = button.on_hover_text(hint).on_disabled_hover_text(
        "Move along the video to a frame with several points of both objects before and after it.",
    );
    if button.clicked() {
        changed = Some(touching);
    }
    if !reading.is_suggested && ui.button("Find the frames again").clicked() {
        changed = Some(None);
    }
    if let Some(sides) = sides {
        let header = CollapsingHeader::new("Change each end");
        let shown = header.show(ui, |ui| ends(ui, session, sides, &reading.shared));
        changed = shown.body_returned.flatten().map(Some).or(changed);
    }
    changed
}

/// Each end of the frames used, with buttons to move it.
fn ends(ui: &mut Ui, session: &mut Session, sides: Sides, shared: &[usize]) -> Option<Sides> {
    let mut changed = None;
    let on_show = session.frame();
    for edge in Edge::ALL {
        let name = edge.name();
        ui.label(name);
        ui.horizontal_wrapped(|ui| {
            let earlier = sides.stepped(edge, false, shared);
            if named(
                ui,
                "Earlier",
                &format!("{name}, earlier"),
                earlier.is_some(),
            )
            .clicked()
            {
                changed = earlier;
            }
            let time = session.clock(sides.at(edge));
            let show = named(ui, &time, &format!("{name}, show {time}"), true);
            if show.on_hover_text("Show this frame.").clicked() {
                session.pause();
                session.show(sides.at(edge));
            }
            let later = sides.stepped(edge, true, shared);
            if named(ui, "Later", &format!("{name}, later"), later.is_some()).clicked() {
                changed = later;
            }
            let here = sides.with(edge, on_show);
            let here = here.filter(|_| shared.binary_search(&on_show).is_ok());
            let words = "Take the frame on show";
            if named(
                ui,
                words,
                &format!("{name}, take the frame on show"),
                here.is_some(),
            )
            .clicked()
            {
                changed = here;
            }
        });
    }
    changed
}

/// A button that says more to a screen reader, as others beside it have the same words.
fn named(ui: &mut Ui, text: &str, name: &str, enabled: bool) -> Response {
    let button = ui.add_enabled(enabled, Button::new(text));
    button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    button
}

/// What to know before using the result.
pub fn words(ui: &mut Ui, reading: &Reading) {
    ui.add_space(6.0);
    ui.label(RichText::new("Keep in mind").strong());
    for note in &reading.notes {
        ui.label(note);
    }
    ui.label(PHYSICS);
}
