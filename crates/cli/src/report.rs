//! Results in words.

use crate::output::note;
use tracker_core::analysis::{Analysis, unit};
use tracker_core::fit::FitError;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::table::{Decimal, Value};

/// A curve, and a line for each number in it with its 95 % interval. Then notes on both.
pub fn curve(analysis: &Analysis, choice: FitChoice) -> Result<(String, Vec<String>), FitError> {
    let (fit, mut notes) = analysis.fit_with_notes(choice)?;
    notes.push(analysis.about_fit(choice));
    let axis = match choice.axis {
        Axis::X => "x",
        Axis::Y => "y",
    };
    let mut text = format!("{axis} = {}\n", choice.equation());
    for ((name, length, time), value) in choice.parameters().iter().zip(&fit.parameters) {
        let unit = unit(&analysis.unit, *length, *time);
        let value = Value::measured(*value).ok_or(FitError::Undetermined)?;
        text += &format!("  {name} = {} {unit}\n", value.rounded(Decimal::Point));
    }
    Ok((text, notes))
}

/// The table for another program. What helps spreadsheets, a mark in front and two
/// characters to end a line, would become part of the first and last cells.
pub fn piped(analysis: &Analysis) -> String {
    let text = analysis.csv().replace("\r\n", "\n");
    text.trim_start_matches('\u{feff}').to_owned()
}

pub fn notes(notes: &[String]) {
    for text in notes {
        note(&format!("Note: {text}"));
    }
}
