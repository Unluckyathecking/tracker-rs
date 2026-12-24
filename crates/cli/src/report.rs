//! Results in words.

use crate::output::note;
use tracker_core::analysis::{Analysis, unit};
use tracker_core::export::csv;
use tracker_core::fit::FitError;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::table::{Decimal, Table};

/// A curve that was fitted.
pub struct Curve {
    /// The curve, and a line for each number in it with its 95 % interval.
    pub text: String,
    /// Results, and how far each point lies from the curve.
    pub table: Table,
    /// Why its numbers may mean little, and which places nobody has checked.
    warnings: Vec<String>,
    notes: Vec<String>,
}

pub fn curve(analysis: &Analysis, choice: FitChoice) -> Result<Curve, FitError> {
    let (fit, mut notes) = analysis.fit_with_notes(choice)?;
    notes.push(analysis.about_fit(choice, &fit));
    let doubts = |serious: bool| {
        let doubts = fit.doubts.iter();
        let doubts = doubts.filter(|doubt| doubt.is_worth_saying(&fit.doubts));
        let of_kind = doubts.filter(move |doubt| doubt.is_warning() == serious);
        of_kind.map(|doubt| doubt.to_string())
    };
    notes.extend(doubts(false));
    let axis = match choice.axis {
        Axis::X => "x",
        Axis::Y => "y",
    };
    let mut text = format!("{axis} = {}\n", choice.equation());
    for ((name, length, time), value) in choice.parameters().iter().zip(&fit.parameters) {
        let unit = unit(&analysis.unit, *length, *time);
        let value = fit.value(*value).ok_or(FitError::Undetermined)?;
        text += &format!("  {name} = {}\n", value.with_unit(Decimal::Point, &unit));
    }
    Ok(Curve {
        text,
        table: analysis.table_with_fit(choice, &fit),
        warnings: doubts(true).chain(analysis.unchecked(choice)).collect(),
        notes,
    })
}

/// Why there is no curve, and what to do about it in a terminal.
pub fn no_curve(why: &FitError) -> String {
    match why {
        FitError::TooManyPoints(most) => format!(
            "There are too many points to look for a period in. Use `track` with --start and \
             --end, so that there are no more than {most} of them."
        ),
        why => format!("The curve does not fit. {why}"),
    }
}

/// The table for another program. What helps spreadsheets, a mark in front and two
/// characters to end a line, would become part of the first and last cells.
pub fn piped(table: &Table) -> String {
    let text = csv(table, Decimal::Point).replace("\r\n", "\n");
    text.trim_start_matches('\u{feff}').to_owned()
}

impl Curve {
    pub fn print_notes(&self) {
        for text in &self.warnings {
            note(&format!("Warning: {text}"));
        }
        notes(&self.notes);
    }
}

pub fn notes(notes: &[impl std::fmt::Display]) {
    for text in notes {
        note(&format!("Note: {text}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_there_is_no_curve_is_said_once_and_can_be_acted_on() {
        let many = no_curve(&FitError::TooManyPoints(20_000));
        assert!(many.contains("--start and --end") && !many.contains("does not fit"));
        let few = no_curve(&FitError::TooFewPoints(4));
        assert!(few.starts_with("The curve does not fit. ") && few.contains("4 points"));
    }
}
