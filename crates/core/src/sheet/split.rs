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
    /// How many there are with those.
    pub wide: usize,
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

    /// Whether a number and its ± stand together, as in `0.20 ± 0.01`.
    pub fn has_both(&self) -> bool {
        let is_half = |cell: &str| cell.contains('±') || cell.contains("+/-");
        self.filled().any(is_half) && self.filled().any(has_digit)
    }

    pub fn is_all_numbers(&self) -> bool {
        self.numbers() == self.cells.len()
    }

    fn numbers(&self) -> usize {
        self.filled().filter(|cell| is_number(cell)).count()
    }

    /// Whether most of it is numbers.
    fn is_numbers(&self, separator: Separator) -> bool {
        let (numbers, count) = (self.numbers(), self.filled().count());
        match separator {
            // In `Trial 1  Trial 2` each word is a cell at first.
            Separator::Spaces => 2 * numbers > count,
            // One of two may be the name of what was measured.
            _ => numbers > 0 && 2 * numbers >= count,
        }
    }
}

/// With either decimal sign.
fn is_number(cell: &str) -> bool {
    [Decimal::Point, Decimal::Comma]
        .iter()
        .any(|sign| number(cell, *sign).is_some())
}

fn has_digit(cell: &str) -> bool {
    cell.contains(|c: char| c.is_ascii_digit())
}

/// As a number does, with whatever comes after it: `0.2 m` is no name of a column.
fn begins_with_digit(cell: &str) -> bool {
    let cell = cell.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '(' && c != '[');
    cell.starts_with(|c: char| c.is_ascii_digit())
}

/// The text in cells.
pub struct Cut {
    pub separator: Separator,
    pub decimal: Decimal,
    pub records: Vec<Record>,
    /// The place of the first record that is neither a heading nor above one. None if there
    /// are no numbers.
    pub start: Option<usize>,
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

    /// Whether nothing shows that a comma between two cells is no decimal sign: neither a
    /// decimal point nor a comma that was kept inside a cell.
    pub fn is_open(&self) -> bool {
        let records = &self.records[self.start.unwrap_or(0)..];
        let mut cells = records.iter().flat_map(Record::filled);
        !cells.any(|cell| hint(cell) == Hint::Only(Decimal::Point) || cell.contains(','))
    }
}

/// Whether a comma in this row could stand between thousands, as in `1,234.5`.
pub fn may_be_thousands(record: &Record) -> bool {
    let is_one = |pair: &[String]| number(&pair.join(","), Decimal::Point).is_some();
    record.cells.windows(2).any(is_one)
}

/// Where the numbers begin. A row with digits where numbers should be is one of them, even if
/// none of its cells can be read: taken for names, it would be gone without a word.
fn start(records: &[Record], separator: Separator) -> Option<usize> {
    let first = records.iter().position(|r| r.is_numbers(separator))?;
    let usual = records[first].cells.len();
    let is_data = |record: &Record| {
        let has = record.filled().any(begins_with_digit);
        let is_first = record.filled().next().is_some_and(begins_with_digit);
        // `Trial 1 Trial 2` are two names, and no four cells.
        has && (separator != Separator::Spaces || is_first || record.cells.len() <= usual)
    };
    let is_name = |c: char| c.is_alphabetic() || matches!(c, '°' | '%' | '±');
    let is_heading =
        |record: &Record| !is_data(record) && record.filled().any(|cell| cell.contains(is_name));
    Some(
        records[..first]
            .iter()
            .rposition(is_heading)
            .map_or(0, |k| k + 1),
    )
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
    // Whatever stands above the table says nothing about it.
    let has_rows = lines().any(is_row);
    let rows = || lines().filter(|line| !has_rows || is_row(line));
    let count = rows().count();
    // Neither stands in a number or a name, so a table that has them is parted by them.
    for (sign, separator) in [('\t', Separator::Tab), (';', Separator::Semicolon)] {
        if 2 * rows().filter(|line| line.contains(sign)).count() >= count {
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
        (Ok(commas), Ok(spaces)) if sense(&commas) >= sense(&spaces) => Ok(commas),
        (Ok(commas), Err(_)) => Ok(commas),
        (_, spaces) => spaces,
    }
}

/// Whether a line is mostly numbers, whatever parts them.
fn is_row(line: &str) -> bool {
    let pieces = line.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
    let pieces = pieces.filter(|piece| !piece.is_empty());
    let numbers = pieces.clone().filter(|piece| begins_with_digit(piece));
    2 * numbers.count() > pieces.count()
}

/// How well the numbers came out: one for each, less two for each cell that is none.
fn sense(cut: &Cut) -> isize {
    let all = cut.records.iter().map(|record| {
        let numbers = record.filled().filter(|cell| cut.value(cell).is_ok());
        let (numbers, count) = (numbers.count() as isize, record.filled().count() as isize);
        // Words above the table say nothing, even with a number among them.
        (3 * numbers - 2 * count).max(0)
    });
    all.sum()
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
    let start = start(&records, separator);
    for cell in records[start.unwrap_or(0)..]
        .iter()
        .flat_map(Record::filled)
    {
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
        // A balance gives three digits after each point, and `1.250` may be over a thousand.
        ([0, 0], Some((sign, cell))) => {
            notes.push(Note::Thousands(cell.into()));
            sign
        }
        ([point, comma], _) if comma > point => Decimal::Comma,
        _ => Decimal::Point,
    });
    Ok(Cut {
        separator,
        decimal,
        records,
        start,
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
        let wide = cells.len();
        let filled = cells.iter().rposition(|cell| !cell.is_empty());
        cells.truncate(filled.map_or(0, |last| last + 1));
        if !cells.is_empty() {
            if all.len() == MOST_ROWS {
                return Err(SheetError::TooManyRows);
            }
            all.push(Record { row, cells, wide });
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
