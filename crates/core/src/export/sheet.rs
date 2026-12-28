//! A saved table cell by cell, to show it in the window. It is made from the same columns
//! and notes as the files, so the two cannot say different things.

use super::{Field, column_strips, strips, text};
use crate::notation;
use crate::table::{Table, alone};

/// What [`super::csv`] writes for a table, before it becomes text.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    columns: Vec<SheetColumn>,
    rows: usize,
    notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetColumn {
    pub heading: String,
    /// The column of the table that it is from. An uncertainty stands after its value and
    /// is from the same one. None for the marks that every file adds.
    pub of: Option<usize>,
    /// Whether it holds the uncertainties of the column before it.
    pub is_uncertainty: bool,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Empty,
    /// As [`Field::Number`].
    Number(f64, Option<i32>),
    Text(String),
}

impl Sheet {
    pub fn new(table: &Table) -> Self {
        let from = table.columns().iter().enumerate();
        let from = from.flat_map(|(k, column)| {
            let strips = 0..column_strips(column).len();
            strips.map(move |strip| (Some(k), strip > 0))
        });
        let from = from.chain(std::iter::repeat((None, false)));
        let columns = strips(table).into_iter().zip(from);
        let columns = columns.map(|(strip, (of, is_uncertainty))| SheetColumn {
            heading: text::one_line(&strip.heading),
            of,
            is_uncertainty,
            entries: strip.fields.iter().map(Entry::new).collect(),
        });
        Self {
            columns: columns.collect(),
            rows: table.rows(),
            notes: text::notes(table),
        }
    }

    pub fn columns(&self) -> &[SheetColumn] {
        &self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// What stands under "Notes" in the file, the warnings first.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
}

impl SheetColumn {
    /// For reading: a number up to its last useful digit, as in a workbook. Empty if there
    /// is nothing.
    pub fn shown(&self, row: usize) -> String {
        match &self.entries[row] {
            Entry::Empty => String::new(),
            Entry::Number(number, last) => alone(*number, *last).replace('-', "−"),
            Entry::Text(words) => words.clone(),
        }
    }

    /// With every digit, as in the file.
    pub fn full(&self, row: usize) -> String {
        match &self.entries[row] {
            Entry::Empty => String::new(),
            Entry::Number(number, _) => notation::now().style.decimal.full(*number),
            Entry::Text(words) => words.clone(),
        }
    }
}

impl Entry {
    fn new(field: &Field<'_>) -> Self {
        match field {
            Field::Empty => Self::Empty,
            Field::Number(number, last) => Self::Number(*number, *last),
            Field::Text(words) => Self::Text(text::one_line(words)),
        }
    }
}
