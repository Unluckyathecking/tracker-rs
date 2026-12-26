//! A table as text that spreadsheets read: tab-separated to paste, CSV to open.

use super::{Field, Strip, explanations, strips, warnings};
use crate::analysis::Analysis;
use crate::table::{Decimal, Table};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// Text to copy and paste into a spreadsheet.
///
/// `decimal` has to match the spreadsheet's own language settings, or `9.81` may
/// be read as text or as a date. Its last column is that of [`csv`].
pub fn clipboard(table: &Table, decimal: Decimal) -> String {
    let notes = notes(table);
    rows(table, &with_notes(table, &notes), decimal, "\t").join("\n") + "\n"
}

/// The contents of a `.csv` file, as UTF-8.
///
/// With decimal commas the columns are separated by semicolons, as spreadsheets
/// set to those languages expect. The mark at the start tells Excel that the
/// file is UTF-8; without it `±` and `²` come out as other characters.
///
/// What makes a curve doubtful, that places are still to be checked, what the
/// uncertainties mean and the notes of columns are in the first rows of a last column, so
/// that every line has as many cells. A table without any of them has no such column.
pub fn csv(table: &Table, decimal: Decimal) -> String {
    let separator = match decimal {
        Decimal::Point => ",",
        Decimal::Comma => ";",
    };
    let notes = notes(table);
    let mut text = String::from("\u{feff}");
    for row in rows(table, &with_notes(table, &notes), decimal, separator) {
        // Readers skip empty lines, which would move the rows below up.
        text += if row.is_empty() { "\"\"" } else { &row };
        text += "\r\n";
    }
    text
}

impl Analysis {
    /// [`Analysis::table`] as the contents of a file that spreadsheets open.
    pub fn csv(&self) -> String {
        csv(&self.table(), Decimal::Point)
    }
}

/// Warnings, then what helps to read the uncertainties. Never more than there are rows.
pub(super) fn notes(table: &Table) -> Vec<String> {
    let about = table.about_uncertainties();
    let about = about.filter(|_| !table.coverage().full.is_empty());
    let mut notes = warnings(table.doubts());
    notes.extend_from_slice(table.warnings_of_objects());
    notes.extend(table.about_to_check());
    notes.extend(about);
    notes.extend(table.column_notes().into_iter().map(str::to_owned));
    notes.extend(explanations(table.doubts()));
    if notes.len() > table.rows() {
        notes = vec![notes.join(" ")];
    }
    notes.truncate(table.rows());
    notes
}

fn with_notes<'a>(table: &'a Table, notes: &'a [String]) -> Vec<Strip<'a>> {
    let mut strips = strips(table);
    if !notes.is_empty() {
        let mut fields: Vec<Field> = notes.iter().map(|note| Field::Text(note)).collect();
        fields.resize(table.rows(), Field::Empty);
        strips.push(Strip {
            heading: "Notes".into(),
            fields,
        });
    }
    strips
}

fn rows(table: &Table, strips: &[Strip], decimal: Decimal, separator: &str) -> Vec<String> {
    // A program that splits at another character sees `-1,5 cm` as one piece. A
    // quote between a number and the text after it keeps them apart. Pasted text
    // is always split at its tabs.
    let quoted = |column: usize| column > 0 && separator != "\t";
    let headings = strips.iter().enumerate();
    let headings: Vec<String> = headings
        .map(|(column, strip)| {
            let first = column == 0 && names_separator(&strip.heading);
            let mark = if first { "'" } else { "" };
            cell(&format!("{mark}{}", strip.heading), quoted(column))
        })
        .collect();
    let row = |row: usize| {
        let fields: Vec<String> = strips
            .iter()
            .enumerate()
            .map(|(column, strip)| match strip.fields[row] {
                Field::Empty => String::new(),
                Field::Number(n, _) => decimal.full(n),
                Field::Text(text) => cell(text, quoted(column)),
            })
            .collect();
        fields.join(separator)
    };
    std::iter::once(headings.join(separator))
        .chain((0..table.rows()).map(row))
        .collect()
}

pub(super) fn one_line(text: &str) -> String {
    let line = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    line.collect::<String>().trim().to_owned()
}

/// Text on one line that a spreadsheet shows and never runs.
fn cell(text: &str, quoted: bool) -> String {
    let safe = defused(&one_line(text));
    if (quoted && !safe.is_empty()) || safe.contains([',', ';', '"']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Spreadsheets run text that starts like a formula. An apostrophe in front
/// stops that. The parts after a comma or semicolon matter too, because a
/// spreadsheet set to another language may split the text there.
fn defused(text: &str) -> String {
    let mut safe = String::new();
    let mut rest = text;
    // What the part before `rest` ended with.
    let mut split_at = None;
    loop {
        let start = rest.trim_start_matches(may_be_dropped);
        // A program that splits here goes on to the next separator of the same
        // kind: with decimal commas, `+1,5` is one piece.
        let piece = split_at
            .and_then(|c| start.split(c).next())
            .unwrap_or(start);
        let spaces = rest.len() - rest.trim_start().len();
        safe += &rest[..spaces];
        if runs(piece) {
            safe.push('\'');
        }
        rest = &rest[spaces..];
        let Some(end) = rest.find([',', ';']) else {
            return safe + rest;
        };
        split_at = rest[end..].chars().next();
        safe += &rest[..=end];
        rest = &rest[end + 1..];
    }
}

/// Quotes and characters that leave no mark. A program may drop them from the
/// start of a cell, so they cannot hide what comes next.
fn may_be_dropped(c: char) -> bool {
    use GeneralCategoryGroup::{Mark, Other, Separator};
    let blank = matches!(c.general_category_group(), Mark | Other | Separator);
    // Four Korean letters are blank too.
    blank || matches!(c, '"' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}')
}

/// Excel takes `sep=|` at the start of a file as an order to split at `|`.
fn names_separator(heading: &str) -> bool {
    let start = heading.trim_start_matches(may_be_dropped).get(..4);
    start.is_some_and(|start| start.eq_ignore_ascii_case("sep="))
}

/// Whether a spreadsheet might work something out from text instead of showing it.
fn runs(text: &str) -> bool {
    match text.chars().next() {
        Some('=' | '@' | '＝' | '＠') => true,
        Some('+' | '-' | '＋' | '－') => !is_number(text.trim_end_matches(may_be_dropped)),
        _ => false,
    }
}

/// Whether text is only a number, such as `-1.5`, `-1,234.5` or `+2E-7`.
fn is_number(text: &str) -> bool {
    fn unsigned(text: &str) -> &str {
        text.strip_prefix(['+', '-']).unwrap_or(text)
    }
    let digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let (size, power) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    digits(&unsigned(size).replace(['.', ','], "")) && digits(unsigned(power))
}
