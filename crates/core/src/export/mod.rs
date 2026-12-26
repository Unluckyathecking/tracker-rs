//! Take results out of the program: into a spreadsheet, a file or a report.
//!
//! Everything here returns text or bytes. Saving them is the caller's job.

mod graph;
mod sheet;
mod text;
mod workbook;

pub use graph::{BestFit, FONT_LICENCE, FitValue, Graph, GraphError, png, svg};
pub use sheet::{Sheet, SheetColumn};
pub use text::{clipboard, csv};
pub use workbook::{Origin, WorkbookError, xlsx};

use crate::fit::Doubt;
use crate::table::{CHECK, Cells, Column, Table, Value};

/// One cell of a spreadsheet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field<'a> {
    Empty,
    /// A number, and the power of ten of its last digit worth showing.
    Number(f64, Option<i32>),
    Text(&'a str),
}

/// One column of a spreadsheet.
struct Strip<'a> {
    heading: String,
    fields: Vec<Field<'a>>,
}

/// Stands where the size of an uncertainty would.
const NOT_KNOWN: &str = "not known";

/// What points are called that were worked out where nothing was measured.
const ESTIMATED: &str = "Estimated, not measured";

/// What to doubt about a graph: its object, whatever is drawn, and its curve if it has one.
fn doubts_about(table: &Table, graph: &Graph) -> Vec<Doubt> {
    let of_curve = graph.best_fit.as_ref().map_or(&[][..], |fit| &fit.doubts);
    let of_object = table
        .doubts()
        .iter()
        .filter(|doubt| doubt.is_about_object());
    let of_object = of_object.filter(|doubt| !of_curve.contains(doubt));
    of_object.chain(of_curve).copied().collect()
}

/// Doubts that mean the values may be worth little.
fn warnings(doubts: &[Doubt]) -> Vec<String> {
    let serious = doubts.iter().filter(|doubt| doubt.is_warning());
    serious.map(|doubt| format!("Warning: {doubt}")).collect()
}

/// The other doubts, which belong with what is said about uncertainties.
fn explanations(doubts: &[Doubt]) -> Vec<String> {
    let others = doubts.iter().filter(|doubt| !doubt.is_warning());
    let others = others.filter(|doubt| doubt.is_worth_saying(doubts));
    others.map(Doubt::to_string).collect()
}

/// Lay a table out as a spreadsheet. Uncertainties get a column of their own, and
/// so do the marks for left-out rows and those to check, if there are any.
fn strips(table: &Table) -> Vec<Strip<'_>> {
    let mut strips: Vec<Strip> = table.columns().iter().flat_map(column_strips).collect();
    let marks = |heading: &str, is_marked: &dyn Fn(usize) -> bool| Strip {
        heading: heading.into(),
        // Empty rather than "no": a place that is not marked may be wrong too.
        fields: (0..table.rows())
            .map(|row| match is_marked(row) {
                true => Field::Text("yes"),
                false => Field::Empty,
            })
            .collect(),
    };
    if table.any_left_out() {
        strips.push(marks("left out", &|row| table.is_left_out(row)));
    }
    if table.any_to_check() {
        strips.push(marks(CHECK, &|row| table.is_to_check(row)));
    }
    strips
}

fn column_strips(column: &Column) -> Vec<Strip<'_>> {
    let number = |value: &Option<Value>, part: fn(Value) -> Option<f64>| {
        let number = value.and_then(|v| Some(Field::Number(part(v)?, v.last_place())));
        number.unwrap_or(Field::Empty)
    };
    let half = |value: &Option<Value>| match value {
        Some(value) if value.is_not_known() => Field::Text(NOT_KNOWN),
        _ => number(value, Value::half),
    };
    let (fields, halves) = match &column.cells {
        Cells::Text(notes) => (notes.iter().map(|n| Field::Text(n)).collect(), Vec::new()),
        Cells::Numbers(values) => (
            values
                .iter()
                .map(|v| number(v, |v| Some(v.value())))
                .collect(),
            values.iter().map(half).collect(),
        ),
    };
    let main = Strip {
        heading: column.heading(),
        fields,
    };
    let beside = column.uncertainty_heading().map(|heading| Strip {
        heading,
        fields: halves,
    });
    [Some(main), beside].into_iter().flatten().collect()
}
