//! The spectrum as a table, to copy or to save.

use super::read::{Seen, Which};
use tracker_core::geom::Measured;
use tracker_core::light::{CAMERA_LIMIT, Channel, Light, MEANING};
use tracker_core::notation::written;
use tracker_core::table::{Column, Table, Value};

/// A row for each point along the line. None only if there is nothing in it.
pub fn table(seen: &Seen, which: &Which) -> Option<Table> {
    let mut columns = Vec::new();
    let points = &seen.profile.points;
    let first = match seen.scaled() {
        Some(scaled) => {
            let at = |distance: f64| {
                let there = scaled.at(Measured::new(distance, 0.0))?;
                let value = Value::measured(there.value)?;
                Some(if there.is_judged {
                    value
                } else {
                    value.not_known()
                })
            };
            let values = points.iter().map(|p| at(p.distance));
            Column::numbers("Wavelength", "", "nm", values).with_note(&about_scale(seen, which))
        }
        None => {
            let values = points.iter().map(|p| Value::new(p.distance, None));
            Column::numbers("Distance along the line", "", "px", values).with_note(
                "Spectrum: there are no wavelengths, as fewer than two known lines were marked or \
                 they do not agree. Distances are in pixels of the video.",
            )
        }
    };
    columns.push(first);
    let names = ["Brightness", "Red", "Green", "Blue"];
    for (channel, name) in Channel::ALL.into_iter().zip(names) {
        let of = |light: Light| Value::new(light.of(channel), None);
        let column = Column::numbers(name, "", "", points.iter().map(|p| of(p.light)));
        columns.push(match channel {
            Channel::Overall => column.with_note(&format!(
                "Spectrum: {MEANING} {CAMERA_LIMIT} Brightness has no ±, as nobody can tell how \
                 the camera made it from the light."
            )),
            _ => column,
        });
    }
    if points.iter().any(|p| p.clipped > 0.0) {
        let said = |clipped: f64| if clipped > 0.0 { "yes" } else { "" };
        let column = Column::text("Overexposed", points.iter().map(|p| said(p.clipped)));
        columns.push(column.with_note(
            "Spectrum: where it is overexposed, the light was brighter than the number says.",
        ));
    }
    Table::new(columns).ok()
}

fn about_scale(seen: &Seen, which: &Which) -> String {
    let known: Vec<String> = which.part.known.iter().map(|known| known.name()).collect();
    let shape = match seen.scaled().and_then(|scaled| scaled.bend()) {
        Some(_) => "slightly bent",
        None => "straight",
    };
    let sure = match known.len() {
        2 => "The uncertainty is not known, as nothing checks a scale through two lines.",
        _ => {
            "The ± is that of the scale. It is not known beyond the outer known lines, where \
             nothing checks the scale."
        }
    };
    let mut note = format!(
        "Spectrum: a {shape} scale through the known lines {}. {sure}",
        known.join(", ")
    );
    if let Some(miss) = seen.scaled().and_then(|scaled| scaled.miss()) {
        note += &written(&format!(
            " The known lines are typically {miss:.2} nm off it."
        ));
    }
    for warning in seen.warnings(which) {
        note += " ";
        note += &warning;
    }
    note
}
