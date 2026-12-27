//! Take results out of the program: into a spreadsheet, a file or a report.
//!
//! Everything here returns text or bytes. Saving them is the caller's job.
//!
//! To add a kind of file for the table, write its file, then add its `mod` line and its
//! line in [`FORMATS`]. The window and the command offer whatever is in that list. Pictures
//! of a graph have a list of their own, [`PICTURES`], whose files are in `graph`.

mod graph;
mod origin;
mod sheet;
mod text;
mod workbook;

pub use graph::{
    BestFit, FONT_LICENCE, FitValue, Graph, GraphError, NamedLine, PICTURES, Part, Picture,
    PictureFormat, Pixels, Subject, png, svg,
};
pub use origin::Origin;
pub use sheet::{Sheet, SheetColumn};
pub use text::{clipboard, csv};
pub use workbook::{WorkbookError, xlsx};

use crate::fit::Doubt;
use crate::notation;
use crate::table::{CHECK, Cells, Column, Table, Value, with_unit};
use std::path::Path;

/// A kind of file that a table can be saved as.
#[derive(Debug)]
pub struct Format {
    /// What it is, for a line in a menu.
    pub name: &'static str,
    /// The ending of its files, in small letters. No other format may have it.
    pub ending: &'static str,
    /// The contents of the file, or a sentence that says why there can be none. They have
    /// to hold all of [`strips`] and [`remarks`], as nobody may see more than the file.
    /// Text comes from strangers, so no program may take any of it for a formula.
    pub write: fn(&Table, &Origin) -> Result<Vec<u8>, String>,
}

/// Every kind of file that the table can be saved as, the usual one first.
pub static FORMATS: &[Format] = &[
    Format {
        name: "Table for a spreadsheet",
        ending: "csv",
        write: text::file,
    },
    Format {
        name: "Excel workbook",
        ending: "xlsx",
        write: workbook::file,
    },
];

impl Format {
    /// The format that the ending of a file's name stands for, if there is one.
    pub fn of(path: &Path) -> Option<&'static Self> {
        let ending = path.extension()?;
        let mut all = FORMATS.iter();
        all.find(|format| ending.eq_ignore_ascii_case(format.ending))
    }
}

/// No two have the same ending.
impl PartialEq for Format {
    fn eq(&self, other: &Self) -> bool {
        self.ending == other.ending
    }
}

impl Eq for Format {}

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

/// All that a file has to say about a table besides what is in its rows: warnings, then
/// what helps to read the uncertainties.
fn remarks(table: &Table) -> Vec<String> {
    let about = table.about_uncertainties();
    let about = about.filter(|_| !table.coverage().full.is_empty());
    let mut remarks = warnings(table.doubts());
    remarks.extend_from_slice(table.warnings_of_objects());
    remarks.extend(table.about_to_check());
    remarks.extend(about);
    remarks.extend(table.column_notes().into_iter().map(str::to_owned));
    remarks.extend(explanations(table.doubts()));
    remarks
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
    let turn = notation::now().units.turn(&column.unit);
    let number = |value: &Option<Value>, part: fn(Value) -> Option<f64>| {
        let value = value.map(|value| value.turned(&turn));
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
    let heading = with_unit(column.label(), &turn.unit);
    let halves_heading = format!("± {heading}");
    let main = Strip { heading, fields };
    let beside = column.uncertainty_heading().map(|_| Strip {
        heading: halves_heading,
        fields: halves,
    });
    [Some(main), beside].into_iter().flatten().collect()
}
