//! Take results out of the program: into a spreadsheet, a file or a report.
//!
//! Everything here returns text or bytes. Saving them is the caller's job.

mod graph;
mod text;
mod workbook;

pub use graph::{BestFit, FONT_LICENCE, FitValue, Graph, GraphError, png, svg};
pub use text::{clipboard, csv};
pub use workbook::{Origin, WorkbookError, xlsx};

use crate::fit::Doubt;
use crate::table::{Cells, Column, Table, Value};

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

/// Doubts that mean the values of a curve may be worth little.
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
/// so do the marks for left-out rows, if there are any.
fn strips(table: &Table) -> Vec<Strip<'_>> {
    let mut strips: Vec<Strip> = table.columns().iter().flat_map(column_strips).collect();
    if table.any_left_out() {
        let mark = |row| match table.is_left_out(row) {
            true => Field::Text("yes"),
            false => Field::Empty,
        };
        strips.push(Strip {
            heading: "left out".into(),
            fields: (0..table.rows()).map(mark).collect(),
        });
    }
    strips
}

fn column_strips(column: &Column) -> Vec<Strip<'_>> {
    let field = |value: &Option<Value>, part: fn(Value) -> Option<f64>| {
        let number = value.and_then(|v| Some(Field::Number(part(v)?, v.last_place())));
        number.unwrap_or(Field::Empty)
    };
    let (fields, halves) = match &column.cells {
        Cells::Text(notes) => (notes.iter().map(|n| Field::Text(n)).collect(), Vec::new()),
        Cells::Numbers(values) => (
            values
                .iter()
                .map(|v| field(v, |v| Some(v.value())))
                .collect(),
            values.iter().map(|v| field(v, Value::half)).collect(),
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
