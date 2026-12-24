//! Results in words.

use crate::output::note;
use tracker_core::analysis::{Analysis, unit};
use tracker_core::export::csv;
use tracker_core::fit::FitError;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::table::{Decimal, Table};

/// A curve that was fitted.
pub struct Curve {
    /// The curve, a line for each number in it with its 95 % interval, and a warning if
    /// nobody has checked some of the places it uses, which goes wherever the numbers go.
    pub text: String,
    /// Results, and how far each point lies from the curve.
    pub table: Table,
    /// Why its numbers may mean little.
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
    if let Some(warning) = analysis.unchecked(choice) {
        text += &format!("{}: {warning}\n", analysis.reason.label());
    }
    Ok(Curve {
        text,
        table: analysis.table_with_fit(choice, &fit),
        warnings: doubts(true).collect(),
        notes,
    })
}

/// The table for another program. What helps spreadsheets, a mark in front and two
/// characters to end a line, would become part of the first and last cells.
pub fn piped(table: &Table) -> String {
    let text = csv(table, Decimal::Point).replace("\r\n", "\n");
    text.trim_start_matches('\u{feff}').to_owned()
}

impl Curve {
    pub fn print_notes(&self) {
        warnings(&self.warnings);
        notes(&self.notes);
    }
}

/// What makes every number doubtful. [`Curve::print_notes`] says it beside a curve.
pub fn warnings_without_curve(analysis: &Analysis) {
    warnings(&analysis.doubts);
}

fn warnings(warnings: &[impl std::fmt::Display]) {
    for text in warnings {
        note(&format!("Warning: {text}"));
    }
}

pub fn notes(notes: &[impl std::fmt::Display]) {
    for text in notes {
        note(&format!("Note: {text}"));
    }
}
