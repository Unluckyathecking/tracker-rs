//! Columns of results: what to show, in what order, and which rows to use.
//!
//! A table does not care where its numbers came from. Changing one gives a new
//! table, so the original can always be gone back to.

mod unit;
mod value;

pub use unit::unit_text;
pub use value::{Decimal, Value};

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
}

/// The heading of the column that exports add for [`Table::is_to_check`].
pub const CHECK: &str = "Check this place";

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
        }
    }

    pub fn text<T: Into<String>>(name: &str, notes: impl IntoIterator<Item = T>) -> Self {
        Self {
            name: name.into(),
            symbol: String::new(),
            unit: String::new(),
            cells: Cells::Text(notes.into_iter().map(Into::into).collect()),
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

    /// Heading for the uncertainties, if any value has one.
    pub fn uncertainty_heading(&self) -> Option<String> {
        let has_any =
            (0..self.len()).any(|row| self.value(row).is_some_and(|v| v.half().is_some()));
        has_any.then(|| format!("± {} (95 %)", self.heading()))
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
        })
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

    /// The whole table in order of one column. Marks for rows left out or to check move
    /// with their rows.
    pub fn sorted_by(&self, column: usize, direction: Direction) -> Result<Self, TableError> {
        let rows = self.order_by(column, direction)?;
        Ok(Self {
            columns: self.columns.iter().map(|c| c.picked(&rows)).collect(),
            left_out: rows.iter().map(|&r| self.left_out[r]).collect(),
            to_check: rows.iter().map(|&r| self.to_check[r]).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
