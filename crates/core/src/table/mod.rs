//! Columns of results: what to show, in what order, and which rows to use.
//!
//! A table does not care where its numbers came from. Changing one gives a new
//! table, so the original can always be gone back to.

mod blank;
mod objects;
mod value;

pub use crate::notation::{Decimal, unit_text};
pub use value::Value;

pub(crate) use crate::notation::superscript;
pub(crate) use value::{alone, scaled};

use crate::fit::Doubt;
use crate::notation::Units;
use crate::project::Reason;
use std::cmp::Ordering;
use thiserror::Error;

/// What a column holds, one entry for each row.
#[derive(Clone, Debug, PartialEq)]
pub enum Cells {
    /// `None` is a missing value.
    Numbers(Vec<Option<Value>>),
    Text(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// In words, such as `Distance fallen`.
    pub name: String,
    /// As in an equation, such as `y`. Empty for text.
    pub symbol: String,
    /// Such as `m` or `m/s^2`. Empty if there is none.
    pub unit: String,
    pub cells: Cells,
    /// What to know before using its numbers. Exports print it, once if columns share it.
    pub note: String,
    /// Whether its numbers were worked out for moments at which nothing was measured.
    /// Whatever is drawn from it says so.
    pub is_estimate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    columns: Vec<Column>,
    left_out: Vec<bool>,
    to_check: Vec<bool>,
    reason: Reason,
    coverage: Coverage,
    doubts: Vec<Doubt>,
    /// Warnings with the names of the objects they are about.
    of_objects: Vec<String>,
}

/// Which errors the uncertainties in a table include, and which they do not. Empty if
/// there is nothing to say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coverage {
    pub tilt: Tilt,
    pub full: String,
    /// One line, for where there is little room.
    pub brief: String,
}

/// Whether the scale corrects the picture of a camera that was tilted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tilt {
    #[default]
    NotCorrected,
    /// By the corners of a rectangle.
    Corrected,
    /// By marks on a ruler, which do not show a tilt to its side.
    AlongRuler,
    /// The motion of the camera was taken out with fixed points. A rectangle may have
    /// corrected its tilt too.
    Steadied { is_level: bool },
}

/// What ± stands for, wherever it is explained.
pub(crate) fn about_spread(tilt: Tilt) -> String {
    let rest = beyond_spread(tilt);
    format!("± allows for small errors in placing the object and your marks. {rest}")
}

/// What ± does not allow for, and what to do about it.
pub(crate) fn beyond_spread(tilt: Tilt) -> String {
    let camera = match tilt {
        Tilt::NotCorrected => "moved or was tilted",
        Tilt::Corrected => "moved",
        Tilt::AlongRuler => "moved or was turned to one side",
        Tilt::Steadied { is_level: false } => "was carried along or was tilted",
        Tilt::Steadied { is_level: true } => "was carried along",
    };
    format!(
        "It does not cover an object followed to the wrong place, a wrong length, or a camera \
         that {camera}. Repeat the experiment. If the results spread by more than ±, use the \
         spread."
    )
}

/// The heading of the column that exports add for [`Table::is_to_check`].
pub const CHECK: &str = "Check this place";

/// What to say beside a table with rows to check.
pub(crate) fn about_to_check(reason: Reason) -> String {
    let wrong = match reason.of_run() {
        Some(words) => format!("{words} In a saved table, places that have not been checked"),
        None => "Some places near where the object was lost may be wrong. In a saved table they"
            .to_owned(),
    };
    format!("{wrong} say yes under \"{CHECK}\". The uncertainty does not allow for that.")
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum TableError {
    #[error("Choose at least one column.")]
    NoColumns,
    #[error(
        "The column \"{name}\" is not as long as the first one: {found} against {expected} rows."
    )]
    Uneven {
        name: String,
        found: usize,
        expected: usize,
    },
    #[error("There is no column {}.", .0 + 1)]
    NoSuchColumn(usize),
    #[error("There is no row {}.", .0 + 1)]
    NoSuchRow(usize),
}

impl Column {
    pub fn numbers(
        name: &str,
        symbol: &str,
        unit: &str,
        values: impl IntoIterator<Item = Option<Value>>,
    ) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            unit: unit.into(),
            cells: Cells::Numbers(values.into_iter().collect()),
            note: String::new(),
            is_estimate: false,
        }
    }

    pub fn text<T: Into<String>>(name: &str, notes: impl IntoIterator<Item = T>) -> Self {
        Self {
            name: name.into(),
            symbol: String::new(),
            unit: String::new(),
            cells: Cells::Text(notes.into_iter().map(Into::into).collect()),
            note: String::new(),
            is_estimate: false,
        }
    }

    pub fn with_note(self, note: &str) -> Self {
        Self {
            note: note.into(),
            ..self
        }
    }

    /// Say that its numbers are estimates and not measurements.
    pub fn of_estimates(self) -> Self {
        Self {
            is_estimate: true,
            ..self
        }
    }

    pub fn len(&self) -> usize {
        match &self.cells {
            Cells::Numbers(values) => values.len(),
            Cells::Text(notes) => notes.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn has_numbers(&self) -> bool {
        matches!(self.cells, Cells::Numbers(_))
    }

    /// The number in a row. `None` if it is missing or the column holds text.
    pub fn value(&self, row: usize) -> Option<Value> {
        match &self.cells {
            Cells::Numbers(values) => values.get(row).copied().flatten(),
            Cells::Text(_) => None,
        }
    }

    /// The symbol, or the name of a column that has none.
    pub fn label(&self) -> &str {
        match self.symbol.trim() {
            "" => self.name.trim(),
            symbol => symbol,
        }
    }

    /// Symbol and unit, as in `v / m s⁻¹`: dividing by the unit leaves the plain
    /// number that is in the column.
    pub fn heading(&self) -> String {
        with_unit(self.label(), &self.unit)
    }

    /// Heading for the uncertainties, if any value has one or needs to say that it is not
    /// known.
    pub fn uncertainty_heading(&self) -> Option<String> {
        let mut values = (0..self.len()).filter_map(|row| self.value(row));
        let any = values.any(|v| v.half().is_some() || v.is_not_known());
        any.then(|| format!("± {}", self.heading()))
    }

    /// The same in the units that were chosen for showing.
    pub fn in_units(self, units: Units) -> Self {
        let turn = units.turn(&self.unit);
        if turn.is_none() {
            return self;
        }
        let cells = match self.cells {
            Cells::Numbers(values) => {
                let values = values.into_iter();
                Cells::Numbers(values.map(|v| v.map(|v| v.turned(&turn))).collect())
            }
            words => words,
        };
        // Some have it in their name too, to tell them apart in a formula.
        let (from, to) = match turn.unit.contains("rad") {
            true => (" in degrees", " in radians"),
            false => (" in radians", " in degrees"),
        };
        let name = self
            .name
            .strip_suffix(from)
            .map(|name| format!("{name}{to}"));
        Self {
            name: name.unwrap_or(self.name),
            unit: turn.unit,
            cells,
            ..self
        }
    }

    fn picked(&self, rows: &[usize]) -> Self {
        let cells = match &self.cells {
            Cells::Numbers(values) => Cells::Numbers(rows.iter().map(|&r| values[r]).collect()),
            Cells::Text(notes) => Cells::Text(rows.iter().map(|&r| notes[r].clone()).collect()),
        };
        Self {
            cells,
            ..self.clone()
        }
    }

    /// Missing entries go last whichever way the rest are sorted.
    fn compare(&self, a: usize, b: usize, direction: Direction) -> Ordering {
        let turned = |order: Ordering| match direction {
            Direction::Up => order,
            Direction::Down => order.reverse(),
        };
        match &self.cells {
            Cells::Numbers(values) => match (values[a], values[b]) {
                (Some(a), Some(b)) => turned(a.value().total_cmp(&b.value())),
                (a, b) => a.is_none().cmp(&b.is_none()),
            },
            Cells::Text(notes) => match (notes[a].trim(), notes[b].trim()) {
                ("", b) => (!b.is_empty()).cmp(&false),
                (_, "") => Ordering::Less,
                (a, b) => turned(a.to_lowercase().cmp(&b.to_lowercase())),
            },
        }
    }
}

/// `symbol / unit`, with brackets where a second `/` would be unclear.
pub(crate) fn with_unit(symbol: &str, unit: &str) -> String {
    let unit = unit_text(unit);
    if unit.is_empty() {
        symbol.to_owned()
    } else if unit.contains('/') {
        format!("{symbol} / ({unit})")
    } else {
        format!("{symbol} / {unit}")
    }
}

/// The notes of the columns that hold any number, each once.
pub(crate) fn notes_of<'a>(columns: impl IntoIterator<Item = &'a Column>) -> Vec<&'a str> {
    let mut notes = Vec::new();
    for column in columns {
        let is_used = (0..column.len()).any(|row| column.value(row).is_some());
        let note = column.note.as_str();
        if is_used && !note.is_empty() && !notes.contains(&note) {
            notes.push(note);
        }
    }
    notes
}

impl Table {
    pub fn new(columns: Vec<Column>) -> Result<Self, TableError> {
        let expected = columns.first().ok_or(TableError::NoColumns)?.len();
        if let Some(uneven) = columns.iter().find(|c| c.len() != expected) {
            return Err(TableError::Uneven {
                name: uneven.name.clone(),
                found: uneven.len(),
                expected,
            });
        }
        Ok(Self {
            columns,
            left_out: vec![false; expected],
            to_check: vec![false; expected],
            reason: Reason::default(),
            coverage: Coverage::default(),
            doubts: Vec::new(),
            of_objects: Vec::new(),
        })
    }

    /// The same in the units that were chosen for showing, for whatever is read by people.
    pub fn in_units(mut self, units: Units) -> Self {
        let columns = self.columns.into_iter();
        self.columns = columns.map(|column| column.in_units(units)).collect();
        self
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    pub fn column(&self, index: usize) -> Result<&Column, TableError> {
        self.columns
            .get(index)
            .ok_or(TableError::NoSuchColumn(index))
    }

    pub fn rows(&self) -> usize {
        self.left_out.len()
    }

    /// Whether a row is shown but not used.
    pub fn is_left_out(&self, row: usize) -> bool {
        self.left_out.get(row).copied().unwrap_or(false)
    }

    pub fn any_left_out(&self) -> bool {
        self.left_out.contains(&true)
    }

    /// Leave a row out of graphs and fits, or bring it back.
    pub fn with_left_out(mut self, row: usize, left_out: bool) -> Result<Self, TableError> {
        *self
            .left_out
            .get_mut(row)
            .ok_or(TableError::NoSuchRow(row))? = left_out;
        Ok(self)
    }

    pub fn coverage(&self) -> &Coverage {
        &self.coverage
    }

    /// What its columns of uncertainties mean, if it has any.
    pub(crate) fn about_uncertainties(&self) -> Option<String> {
        let mut columns = self.columns.iter();
        columns.any(|c| c.uncertainty_heading().is_some()).then(|| {
            let Coverage { tilt, full, .. } = &self.coverage;
            let start = about_spread(*tilt);
            format!("{start} {full}").trim_end().to_owned()
        })
    }

    /// What to say beside the table about its columns.
    pub fn column_notes(&self) -> Vec<&str> {
        notes_of(&self.columns)
    }

    /// Say what the uncertainties cover. Whatever is made from the table prints it.
    pub fn with_coverage(self, coverage: Coverage) -> Self {
        Self { coverage, ..self }
    }

    /// What makes its numbers doubtful, or the curve that some of them are from.
    pub fn doubts(&self) -> &[Doubt] {
        &self.doubts
    }

    /// Say why a curve or the whole table is doubtful. Whatever is made from the table prints it.
    pub fn with_doubts(self, doubts: Vec<Doubt>) -> Self {
        Self { doubts, ..self }
    }

    /// One more column, after the others.
    pub fn with_column(mut self, column: Column) -> Result<Self, TableError> {
        if column.len() != self.rows() {
            return Err(TableError::Uneven {
                name: column.name.clone(),
                found: column.len(),
                expected: self.rows(),
            });
        }
        self.columns.push(column);
        Ok(self)
    }

    /// Whether following may have got a row wrong and nobody has looked. Rows left out
    /// need no checking.
    pub fn is_to_check(&self, row: usize) -> bool {
        self.to_check.get(row).copied().unwrap_or(false) && !self.is_left_out(row)
    }

    pub fn any_to_check(&self) -> bool {
        (0..self.rows()).any(|row| self.is_to_check(row))
    }

    pub fn with_to_check(mut self, row: usize, to_check: bool) -> Result<Self, TableError> {
        *self
            .to_check
            .get_mut(row)
            .ok_or(TableError::NoSuchRow(row))? = to_check;
        Ok(self)
    }

    /// Say why rows are to check.
    pub(crate) fn with_reason(self, reason: Reason) -> Self {
        Self { reason, ..self }
    }

    pub(crate) fn reason(&self) -> Reason {
        self.reason
    }

    /// Only these columns, in this order.
    pub fn choose(&self, columns: &[usize]) -> Result<Self, TableError> {
        if columns.is_empty() {
            return Err(TableError::NoColumns);
        }
        let chosen: Result<Vec<Column>, TableError> =
            columns.iter().map(|&i| self.column(i).cloned()).collect();
        Ok(Self {
            columns: chosen?,
            left_out: self.left_out.clone(),
            to_check: self.to_check.clone(),
            reason: self.reason,
            coverage: self.coverage.clone(),
            doubts: self.doubts.clone(),
            of_objects: self.of_objects.clone(),
        })
    }

    /// The rows in order of one column. Equal entries keep their order and
    /// missing ones go last.
    pub fn order_by(&self, column: usize, direction: Direction) -> Result<Vec<usize>, TableError> {
        let column = self.column(column)?;
        let mut rows: Vec<usize> = (0..self.rows()).collect();
        rows.sort_by(|&a, &b| column.compare(a, b, direction));
        Ok(rows)
    }

    /// The whole table in order of one column.
    pub fn sorted_by(&self, column: usize, direction: Direction) -> Result<Self, TableError> {
        self.pick(&self.order_by(column, direction)?)
    }

    /// Only these rows, in this order. Marks for rows left out or to check move with their
    /// rows.
    pub fn pick(&self, rows: &[usize]) -> Result<Self, TableError> {
        if let Some(row) = rows.iter().find(|row| **row >= self.rows()) {
            return Err(TableError::NoSuchRow(*row));
        }
        Ok(Self {
            columns: self.columns.iter().map(|c| c.picked(rows)).collect(),
            left_out: rows.iter().map(|&r| self.left_out[r]).collect(),
            to_check: rows.iter().map(|&r| self.to_check[r]).collect(),
            reason: self.reason,
            coverage: self.coverage.clone(),
            doubts: self.doubts.clone(),
            of_objects: self.of_objects.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
