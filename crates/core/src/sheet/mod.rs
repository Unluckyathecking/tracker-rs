//! Read a table that somebody pasted, typed or saved from a spreadsheet.
//!
//! What parts the cells and what the decimal sign is are told from the whole table, never
//! from one cell: `1,5` in one row and `1.5` in the next would else both look fine, and one
//! of them may be fifteen. Where the table leaves it open, [`Sheet::notes`] says how it was
//! read, and [`read`] can be told the sign.
//!
//! Nothing is dropped without a word. A cell that is empty or holds words has a [`Problem`]
//! with the number of its row, counted from the first line of the text as a spreadsheet does.

mod heading;
mod number;
mod split;
#[cfg(test)]
mod tests;

use crate::table::Decimal;
pub use heading::Heading;
use number::number;
pub use number::typed_number;
use split::{Record, separate};
use thiserror::Error;

/// Bytes in a text or a file.
pub const MOST_BYTES: usize = 1 << 20;

/// Rows with something in them.
pub const MOST_ROWS: usize = 10_000;

pub const MOST_COLUMNS: usize = 20;

/// What parts one cell from the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separator {
    Tab,
    Semicolon,
    Comma,
    /// One or more of them.
    Spaces,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub heading: Heading,
    /// One for each of [`Sheet::rows`].
    pub values: Vec<Option<f64>>,
}

/// Why a cell gives no number.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Fault {
    #[error("the cell is empty")]
    Empty,
    #[error("{} is not a number", quoted(.0))]
    Words(String),
    /// Told apart from words, as the student may not see what is wrong with it.
    #[error("{} has another decimal sign than the rest of the table", quoted(.0))]
    OtherSign(String),
    #[error("{} is too large or too small a number", quoted(.0))]
    Size(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Counted from 1.
    pub row: usize,
    /// Its place in [`Sheet::columns`].
    pub column: usize,
    pub fault: Fault,
}

/// How the table was read, where that could have been otherwise.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Note {
    #[error(
        "{} could be a decimal number or a number of thousands. It was read as a decimal number.",
        quoted(.0)
    )]
    Thousands(String),
    #[error(
        "The comma was taken to stand between two columns. If it is your decimal sign, say so."
    )]
    CommaBetween,
    #[error("Some numbers have a decimal point and some a decimal comma. Use one of them.")]
    BothSigns,
    #[error("The names in row {row} do not fit the {columns} columns, so they are not used.")]
    Names { row: usize, columns: usize },
    #[error("Row {0} is above the names of the columns and is not used.")]
    Above(usize),
    #[error("The column {} has no numbers in it.", quoted(.0))]
    NoNumbers(String),
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SheetError {
    #[error("There is nothing in it.")]
    Empty,
    #[error("There are no numbers in it.")]
    NoNumbers,
    #[error(
        "That is too much: at most {} kB can be read. Take only the columns and rows that you need.",
        MOST_BYTES / 1024
    )]
    TooLong,
    #[error("That is more than {max} rows. Take fewer, such as every tenth one.", max = MOST_ROWS)]
    TooManyRows,
    #[error("Row {0} has more than {max} columns. Take only those that you need.", max = MOST_COLUMNS)]
    TooManyColumns(usize),
    #[error(
        "This is a file of a spreadsheet program. Save the table there as .csv, and open that."
    )]
    Workbook,
    #[error("This file holds no text. Save the table as .csv, and open that.")]
    NotText,
}

/// A table with a number or nothing in each cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub separator: Separator,
    pub decimal: Decimal,
    pub columns: Vec<Column>,
    /// Which row of the text each entry of the columns is from, counted from 1.
    pub rows: Vec<usize>,
    /// Row by row.
    pub problems: Vec<Problem>,
    pub notes: Vec<Note>,
}

/// Cut short, as it may be a whole page.
fn quoted(text: &str) -> String {
    const MOST: usize = 24;
    let mut short: String = text.chars().take(MOST).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    format!("“{short}”")
}

/// The text in a file, however the spreadsheet wrote it.
pub fn decode(bytes: &[u8]) -> Result<String, SheetError> {
    if bytes.len() > MOST_BYTES {
        return Err(SheetError::TooLong);
    }
    let wide = |bytes: &[u8], of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|b| of([b[0], b[1]])).collect();
        String::from_utf16(&units).map_err(|_| SheetError::NotText)
    };
    let text = match bytes {
        // Those of today are zip files, and older ones begin like this.
        [b'P', b'K', 3 | 5, ..] | [0xD0, 0xCF, 0x11, 0xE0, ..] => return Err(SheetError::Workbook),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes)?,
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes)?,
        // Older programs on Windows write one byte for each letter. All that matters here,
        // such as ±, ° and ², has the same place in Unicode.
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
        },
    };
    let is_odd = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\u{80}'..='\u{9f}');
    if text.contains(is_odd) {
        return Err(SheetError::NotText);
    }
    Ok(text)
}

/// Read a table. `decimal` is the decimal sign if somebody has said it.
pub fn read(text: &str, decimal: Option<Decimal>) -> Result<Sheet, SheetError> {
    if text.len() > MOST_BYTES {
        return Err(SheetError::TooLong);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(SheetError::Empty);
    }
    let mut cut = separate(text, decimal)?;
    let mut notes = std::mem::take(&mut cut.notes);
    let decimal = cut.decimal;
    let first = cut.first_with_numbers().ok_or(SheetError::NoNumbers)?;
    let (above, records) = cut.records.split_at(first);
    let width = records.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let headings = heading::of(above, width, cut.separator, &mut notes);
    let width = width.max(headings.len());

    let values = |place: usize| {
        let cells = records.iter().map(|record| record.cell(place));
        cells.map(|cell| cut.value(cell).ok()).collect::<Vec<_>>()
    };
    let mut kept = Vec::new();
    let mut columns = Vec::new();
    for place in 0..width {
        let heading = headings.get(place).cloned().unwrap_or_default();
        let is_blank = |record: &Record| record.cell(place).is_empty();
        // Spreadsheets save the empty columns beside a table too.
        if heading == Heading::default() && records.iter().all(is_blank) {
            continue;
        }
        let heading = heading.or_numbered(columns.len() + 1);
        let values = values(place);
        if values.iter().all(Option::is_none) {
            notes.push(Note::NoNumbers(heading.name.clone()));
        }
        kept.push(place);
        columns.push(Column { heading, values });
    }
    let mut problems = Vec::new();
    for record in records {
        for (column, place) in kept.iter().enumerate() {
            if let Err(fault) = cut.value(record.cell(*place)) {
                problems.push(Problem {
                    row: record.row,
                    column,
                    fault,
                });
            }
        }
    }
    Ok(Sheet {
        separator: cut.separator,
        decimal,
        columns,
        rows: records.iter().map(|record| record.row).collect(),
        problems,
        notes,
    })
}

impl Sheet {
    /// What is wrong in these columns, in words, such as `Row 4, Period: the cell is empty.`
    pub fn told(&self, problem: &Problem) -> String {
        let name = &self.columns[problem.column].heading.name;
        format!("Row {}, {name}: {}.", problem.row, problem.fault)
    }
}
