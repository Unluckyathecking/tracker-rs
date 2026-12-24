//! Take results out of the program: into a spreadsheet, a file or a report.
//!
//! Everything here returns text or bytes. Saving them is the caller's job.

mod text;

pub use text::{clipboard, csv};

use crate::table::{CHECK, Cells, Column, Table};

/// One cell of a spreadsheet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field<'a> {
    Empty,
    Number(f64),
    Text(&'a str),
}

/// One column of a spreadsheet.
struct Strip<'a> {
    heading: String,
    fields: Vec<Field<'a>>,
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
    let number = |n: Option<f64>| n.map_or(Field::Empty, Field::Number);
    let (fields, halves) = match &column.cells {
        Cells::Text(notes) => (notes.iter().map(|n| Field::Text(n)).collect(), Vec::new()),
        Cells::Numbers(values) => (
            values
                .iter()
                .map(|v| number(v.map(|v| v.value())))
                .collect(),
            values
                .iter()
                .map(|v| number(v.and_then(|v| v.half())))
                .collect(),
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
