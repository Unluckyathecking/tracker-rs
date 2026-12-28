//! What stands beside the video while the tool is in use, and its columns of the table.

use super::mass::write_mass;
use super::model::Choice;
use super::work::{Found, Lacking, Place, SHOWN, WayOut, listed};
use crate::model::{Listed, Session, tidy_unit, told};
use crate::ui::theme::palette;
use crate::ui::{is_meant, main_button, unbroken};
use eframe::egui::{RichText, Ui};
use tracker_core::analysis::Quantity;
use tracker_core::notation::seconds;
use tracker_core::table::{Column, Value};

/// What no video can show.
const PHYSICS: &str = "The point of each object has to be where its own mass is centred, so \
                       follow or mark its middle. Anything that is not chosen here is left out.";

const UNCHECKED: &str = "To check: following may have got an object wrong in this frame.";

/// What somebody did in the panel.
pub enum Asked {
    /// Take this object in, or leave it out.
    Include(u32, bool),
    /// Keep to those that are chosen and still there.
    Keep,
    Remove,
}

/// A way to be without it again, with its path, its columns and its line on the graph.
pub fn remove(ui: &mut Ui, choice: &Choice) -> Option<Asked> {
    if *choice == Choice::default() {
        return None;
    }
    ui.add_space(6.0);
    is_meant(&ui.button("Remove centre of mass")).then_some(Asked::Remove)
}

/// Which objects it is of, if there is anything to choose.
pub fn objects(ui: &mut Ui, session: &Session, choice: &Choice) -> Option<Asked> {
    let numbers = choice.numbers(session);
    let is_in = |object: &Listed| numbers.contains(&object.number);
    let all = session.objects().iter();
    let all: Vec<&Listed> = all.filter(|o| o.has_marks || is_in(o)).collect();
    if all.len() < 3 && all.iter().all(|object| is_in(object) && object.has_marks) {
        return None;
    }
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        for object in all {
            let mut is_in = is_in(object);
            let tick = ui.checkbox(&mut is_in, format!("Include {}", object.name));
            if tick.changed() {
                asked = Some(Asked::Include(object.number, is_in));
            }
        }
    });
    asked
}

/// Why there is nothing to see, and a button for what can be done about it.
pub fn lacking(ui: &mut Ui, why: &Lacking) -> Option<Asked> {
    ui.add_space(6.0);
    let name = match why.way_out {
        None => {
            ui.label(&why.words);
            return None;
        }
        Some(WayOut::Without) => {
            ui.label(RichText::new(&why.words).color(palette(ui).on_alert));
            "Go on with the others"
        }
        Some(WayOut::Show) => {
            ui.label(&why.words);
            "Show the centre of mass"
        }
    };
    main_button(ui, name).clicked().then_some(Asked::Keep)
}

/// The numbers in the frame on show, and all there is to know about them.
pub fn result(ui: &mut Ui, session: &Session, found: &Found) {
    let alert = palette(ui).on_alert;
    ui.add_space(6.0);
    match found.at(session.frame()) {
        Some(place) => numbers(ui, found, place),
        None => {
            let why = found.why_none(session, session.frame());
            ui.label(RichText::new(why).color(alert));
        }
    }
    for why in &found.warnings {
        ui.add_space(4.0);
        ui.label(RichText::new(why).color(alert));
    }
    ui.add_space(4.0);
    ui.label(&found.about);
    ui.add_space(6.0);
    ui.label(RichText::new("Keep in mind").strong());
    if let Some(told) = blanks(found) {
        ui.label(told);
    }
    ui.label(PHYSICS);
    if let Some(from) = session.measured_from() {
        ui.label(from);
    }
    if let Some(told) = other_object(session, found) {
        ui.label(told);
    }
    ui.label("Press Escape to see it as a dashed line on the graph.");
}

fn numbers(ui: &mut Ui, found: &Found, place: &Place) {
    ui.label(RichText::new(format!("At {}", seconds(place.state.time, 2))).strong());
    if place.to_check {
        ui.label(RichText::new(UNCHECKED).color(palette(ui).on_alert));
    }
    for quantity in SHOWN {
        let unit = tidy_unit(&quantity.unit(&found.unit));
        let text = match (found.unknown, found.measured(place, quantity)) {
            (_, None) => "not known, as there are too few points around this one".into(),
            (Some(_), Some(value)) => told_without(value.value, &unit),
            (None, Some(value)) => told(value, &unit),
        };
        ui.label(format!("{}: {}", quantity.name(), unbroken(&text)));
    }
}

/// As [`told`], for a value whose uncertainty would be too small. The words further down
/// say why, so here it is short enough to stay on one line.
fn told_without(value: f64, unit: &str) -> String {
    let value = Value::new(value, None).map(Value::not_known);
    let text = value.map(|value| value.told(unit));
    let text = text.unwrap_or_else(|| "not known".into());
    let text = text.replace(", uncertainty not known", " (±\u{a0}unknown)");
    // A true minus sign, as in all other numbers here.
    match text.strip_prefix('-') {
        Some(rest) => format!("−{rest}"),
        None => text.replacen("(-", "(−", 1),
    }
}

fn blanks(found: &Found) -> Option<String> {
    let there = "there is no centre of mass and the path is broken.";
    match found.incomplete {
        0 => None,
        1 => Some(format!(
            "In 1 frame not every object has a point, so {there}"
        )),
        count => Some(format!(
            "In {count} frames not every object has a point, so {there}"
        )),
    }
}

/// The table has rows for the points of the object chosen beside the graph.
fn other_object(session: &Session, found: &Found) -> Option<String> {
    let chosen = session.chosen_object();
    let is_in = found.objects.iter().any(|(o, _)| o.number == chosen.number);
    (!is_in).then(|| {
        let name = &chosen.name;
        format!(
            "{name} is chosen beside the graph and is not part of this. The table then has the \
             centre of mass only in frames where {name} has a point too."
        )
    })
}

fn symbol(quantity: Quantity) -> String {
    format!("{}CM", quantity.symbol())
}

/// With an entry for each row of the object chosen beside the graph.
pub fn columns(session: &Session, found: &Found) -> Vec<Column> {
    let rows = &session.analysis().rows;
    let places: Vec<Option<&Place>> = rows.iter().map(|row| found.at(row.frame)).collect();
    let note = note(session, found);
    let numbers = SHOWN.into_iter().map(|quantity| {
        let values = places.iter().map(|at| found.value((*at)?, quantity));
        let name = quantity.name();
        let name = format!("Centre of mass: {}{}", name[..1].to_lowercase(), &name[1..]);
        let unit = quantity.unit(&found.unit);
        Column::numbers(&name, &symbol(quantity), &unit, values).with_note(&note)
    });
    let mut columns: Vec<Column> = numbers.collect();
    if found.places.iter().any(|place| place.to_check) {
        let is_to_check = |at: &Option<&Place>| at.is_some_and(|at| at.to_check);
        let words = places
            .iter()
            .map(|at| if is_to_check(at) { "yes" } else { "" });
        columns.push(Column::text("Centre of mass to check", words).with_note(&note));
    }
    columns
}

fn note(session: &Session, found: &Found) -> String {
    let objects = found.objects.iter();
    let objects: Vec<String> = objects
        .map(|(object, mass)| format!("{} ({})", object.name, write_mass(*mass)))
        .collect();
    let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut told = vec![
        format!(
            "Centre of mass: of {}, whatever name stands behind the column.",
            listed(&objects)
        ),
        "It is blank where not every one of them has a point.".into(),
    ];
    told.extend(other_object(session, found));
    told.push(found.about.clone());
    told.extend(found.warnings.iter().cloned());
    told.push(PHYSICS.into());
    told.join(" ")
}
