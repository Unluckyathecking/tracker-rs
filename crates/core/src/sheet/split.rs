//! Rows and cells: what parts them, and which decimal sign the numbers have.

use super::number::{Hint, SIZES, has_groups, hint};
use super::{Fault, MOST_COLUMNS, MOST_ROWS, Note, Separator, SheetError, number};
use crate::table::Decimal;

/// A longer piece in quotation marks is a mark that nobody closed.
const LONGEST_QUOTED: usize = 1000;

/// A row with something in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Counted from 1, with the empty ones.
    pub row: usize,
    /// Without empty ones at the end.
    pub cells: Vec<String>,
}

impl Record {
    /// Nothing where the row is short.
    pub fn cell(&self, place: usize) -> &str {
        self.cells.get(place).map_or("", String::as_str)
    }

    fn filled(&self) -> impl Iterator<Item = &str> {
        let cells = self.cells.iter().map(String::as_str);
        cells.filter(|cell| !cell.is_empty())
    }
}

/// The text in cells.
pub struct Cut {
    pub separator: Separator,
    pub decimal: Decimal,
    pub records: Vec<Record>,
    pub notes: Vec<Note>,
    /// Whether numbers with either sign were found, so that a comma in `1,234` can't be
    /// trusted to stand between thousands.
    is_mixed: bool,
}

impl Cut {
    pub fn value(&self, cell: &str) -> Result<f64, Fault> {
        if cell.is_empty() {
            return Err(Fault::Empty);
        }
        let other = match self.decimal {
            Decimal::Point => Decimal::Comma,
            Decimal::Comma => Decimal::Point,
        };
        let found = number(cell, self.decimal);
        let found = found.filter(|_| !(self.is_mixed && has_groups(cell, self.decimal)));
        match found {
            Some(value) if value == 0.0 || SIZES.contains(&value.abs()) => Ok(value),
            Some(_) => Err(Fault::Size(cell.into())),
            None if number(cell, other).is_some() => Err(Fault::OtherSign(cell.into())),
            None => Err(Fault::Words(cell.into())),
        }
    }

    /// The place of the first record that is not a heading.
    pub fn first_with_numbers(&self) -> Option<usize> {
        self.records.iter().position(|record| {
            let count = record.filled().count();
            let numbers = record.filled().filter(|cell| self.value(cell).is_ok());
            let numbers = numbers.count();
            match self.separator {
                // In `Trial 1  Trial 2` each word is a cell at first.
                Separator::Spaces => 2 * numbers > count,
                // One of two may be the name of what was measured.
                _ => numbers > 0 && 2 * numbers >= count,
            }
        })
    }
}

/// Find out what parts the cells and what the decimal sign is, from all of the text.
pub fn separate(text: &str, decimal: Option<Decimal>) -> Result<Cut, SheetError> {
    // Excel writes such a line, and reads it.
    let first = text.lines().next().unwrap_or_default();
    let said = first.strip_prefix("sep=").and_then(|rest| match rest {
        "\t" => Some(Separator::Tab),
        ";" => Some(Separator::Semicolon),
        "," => Some(Separator::Comma),
        _ => None,
    });
    let cut = |separator| cut(text, separator, decimal, said.is_some());
    if let Some(separator) = said {
        return cut(separator);
    }
    let lines = || text.lines().filter(|line| !line.trim().is_empty());
    let count = lines().count();
    // Neither stands in a number or a name, so a table that has them is parted by them.
    for (sign, separator) in [('\t', Separator::Tab), (';', Separator::Semicolon)] {
        if 2 * lines().filter(|line| line.contains(sign)).count() >= count {
            return cut(separator);
        }
    }
    let by_spaces = cut(Separator::Spaces);
    // Quotation marks are there to keep a decimal comma apart from the others.
    if !text.contains(',') || (decimal == Some(Decimal::Comma) && !text.contains('"')) {
        return by_spaces;
    }
    let by_commas = cut(Separator::Comma);
    match (by_commas, by_spaces) {
        (Ok(commas), Ok(spaces)) if sense(&commas) >= sense(&spaces) => {
            Ok(doubted(commas, decimal))
        }
        (Ok(commas), Err(_)) => Ok(commas),
        (_, spaces) => spaces,
    }
}

/// How well the numbers came out: one for each, less two for each cell that is none.
fn sense(cut: &Cut) -> isize {
    let all = cut.records.iter().map(|record| {
        let numbers = record.filled().filter(|cell| cut.value(cell).is_ok());
        let (numbers, count) = (numbers.count() as isize, record.filled().count() as isize);
        // A heading says nothing.
        if numbers == 0 {
            0
        } else {
            3 * numbers - 2 * count
        }
    });
    all.sum()
}

/// `1,2` in every row may be two whole numbers or one with a decimal comma. Names or a
/// decimal point elsewhere settle it.
fn doubted(mut cut: Cut, decimal: Option<Decimal>) -> Cut {
    let is_plain = |record: &Record| {
        record.cells.len().is_multiple_of(2) && record.filled().all(|cell| hint(cell) == Hint::None)
    };
    let first = cut.first_with_numbers();
    let is_named = first.is_some_and(|first| {
        let above = first.checked_sub(1).map(|k| cut.records[k].cells.len());
        above == Some(cut.records[first].cells.len())
    });
    if decimal.is_none() && !is_named && cut.records.iter().all(is_plain) {
        cut.notes.push(Note::CommaBetween);
    }
    cut
}

fn cut(
    text: &str,
    separator: Separator,
    decimal: Option<Decimal>,
    has_first_line: bool,
) -> Result<Cut, SheetError> {
    let mut records = records(text, separator)?;
    if has_first_line {
        records.retain(|record| record.row > 1);
    }
    let mut counts = [0_usize; 2];
    let mut either = None;
    let cells = || records.iter().flat_map(Record::filled);
    for cell in cells() {
        match hint(cell) {
            Hint::Only(Decimal::Point) => counts[0] += 1,
            Hint::Only(Decimal::Comma) => counts[1] += 1,
            Hint::Either(sign) => {
                either.get_or_insert((sign, cell));
            }
            Hint::None => {}
        }
    }
    let mut notes = Vec::new();
    let is_mixed = counts[0] > 0 && counts[1] > 0;
    if is_mixed {
        notes.push(Note::BothSigns);
    }
    let decimal = decimal.unwrap_or_else(|| match (counts, either) {
        // Three digits after each point are usual where a balance or a clock gives them.
        ([0, 0], Some((sign, cell))) => {
            if sign == Decimal::Comma {
                notes.push(Note::Thousands(cell.into()));
            }
            sign
        }
        ([point, comma], _) if comma > point => Decimal::Comma,
        _ => Decimal::Point,
    });
    Ok(Cut {
        separator,
        decimal,
        records,
        notes,
        is_mixed,
    })
}

fn records(text: &str, separator: Separator) -> Result<Vec<Record>, SheetError> {
    let mut all = Vec::new();
    let mut rest = Some(text);
    let mut row = 0;
    while let Some(from) = rest {
        row += 1;
        let mut cells = Vec::new();
        let mut line = from;
        loop {
            let (cell, end, after) = next_cell(line, separator);
            // Only what holds something counts, so that a row of empty cells does no harm.
            if !cell.is_empty() {
                if cells.len() >= MOST_COLUMNS {
                    return Err(SheetError::TooManyColumns(row));
                }
                cells.push(cell);
            } else if cells.len() < MOST_COLUMNS && separator != Separator::Spaces {
                cells.push(cell);
            }
            line = after;
            match end {
                End::Cell => {}
                End::Row => {
                    rest = Some(after);
                    break;
                }
                End::Text => {
                    rest = None;
                    break;
                }
            }
        }
        let filled = cells.iter().rposition(|cell| !cell.is_empty());
        cells.truncate(filled.map_or(0, |last| last + 1));
        if !cells.is_empty() {
            if all.len() == MOST_ROWS {
                return Err(SheetError::TooManyRows);
            }
            all.push(Record { row, cells });
        }
    }
    Ok(all)
}

/// What comes after a cell.
enum End {
    Cell,
    Row,
    Text,
}

/// The first cell of the text without the spaces around it, what ends it, and the rest.
fn next_cell(text: &str, separator: Separator) -> (String, End, &str) {
    let is_space = |c: char| c == ' ' || (separator != Separator::Tab && c == '\t');
    let text = text.trim_start_matches(is_space);
    if let Some((cell, after)) = quoted(text) {
        let after = after.trim_start_matches(is_space);
        if let Some((end, after)) = ended(after, separator) {
            return (cell, end, after);
        }
        if separator == Separator::Spaces {
            return (cell, End::Cell, after);
        }
    }
    let is_end = |c: char| matches!(c, '\n' | '\r') || parts(separator, c);
    let at = text.find(is_end).unwrap_or(text.len());
    let (cell, after) = text.split_at(at);
    let after = match separator {
        Separator::Spaces => after.trim_start_matches(is_space),
        _ => after,
    };
    let (end, after) = ended(after, separator).unwrap_or((End::Cell, after));
    (cell.trim().to_owned(), end, after)
}

fn parts(separator: Separator, c: char) -> bool {
    match separator {
        Separator::Tab => c == '\t',
        Separator::Semicolon => c == ';',
        Separator::Comma => c == ',',
        Separator::Spaces => c == ' ' || c == '\t',
    }
}

/// The end at the start of the text, and what comes after it. None if there is no end.
fn ended(text: &str, separator: Separator) -> Option<(End, &str)> {
    let Some(first) = text.chars().next() else {
        return Some((End::Text, text));
    };
    if let Some(after) = text.strip_prefix("\r\n") {
        return Some((End::Row, after));
    }
    let after = &text[first.len_utf8()..];
    match first {
        '\n' | '\r' => Some((End::Row, after)),
        c if parts(separator, c) => Some((End::Cell, after)),
        _ => None,
    }
}

/// What stands in quotation marks at the start of the text, and what comes after them. Two
/// marks together stand for one.
fn quoted(text: &str) -> Option<(String, &str)> {
    let inside = text.strip_prefix('"')?;
    let mut cell = String::new();
    let mut letters = inside.char_indices().take(LONGEST_QUOTED).peekable();
    while let Some((at, letter)) = letters.next() {
        if letter != '"' {
            cell.push(if letter.is_control() { ' ' } else { letter });
        } else if letters.next_if(|(_, next)| *next == '"').is_some() {
            cell.push('"');
        } else {
            return Some((cell.trim().to_owned(), &inside[at + 1..]));
        }
    }
    None
}
