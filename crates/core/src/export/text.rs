//! A table as text that spreadsheets read: tab-separated to paste, CSV to open.

use super::{Field, strips};
use crate::table::{Decimal, Table};

/// Text to copy and paste into a spreadsheet.
///
/// `decimal` has to match the spreadsheet's own language settings, or `9.81` may
/// be read as text or as a date.
pub fn clipboard(table: &Table, decimal: Decimal) -> String {
    rows(table, decimal, "\t").join("\n") + "\n"
}

/// The contents of a `.csv` file, as UTF-8.
///
/// With decimal commas the columns are separated by semicolons, as spreadsheets
/// set to those languages expect. The mark at the start tells Excel that the
/// file is UTF-8; without it `±` and `²` come out as other characters.
pub fn csv(table: &Table, decimal: Decimal) -> String {
    let separator = match decimal {
        Decimal::Point => ",",
        Decimal::Comma => ";",
    };
    let mut text = String::from("\u{feff}");
    for row in rows(table, decimal, separator) {
        // Readers skip empty lines, which would move the rows below up.
        text += if row.is_empty() { "\"\"" } else { &row };
        text += "\r\n";
    }
    text
}

fn rows(table: &Table, decimal: Decimal, separator: &str) -> Vec<String> {
    let strips = strips(table);
    let headings: Vec<String> = strips.iter().map(|s| cell(&s.heading)).collect();
    let row = |row: usize| {
        let fields: Vec<String> = strips
            .iter()
            .map(|strip| match strip.fields[row] {
                Field::Empty => String::new(),
                Field::Number(n) => decimal.full(n),
                Field::Text(text) => cell(text),
            })
            .collect();
        fields.join(separator)
    };
    std::iter::once(headings.join(separator))
        .chain((0..table.rows()).map(row))
        .collect()
}

/// Text on one line that a spreadsheet shows and never runs.
fn cell(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let safe = defused(line.trim());
    if safe.contains([',', ';', '"']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Spreadsheets run text that starts like a formula. An apostrophe in front
/// stops that. The parts after a comma or semicolon matter too, because a
/// spreadsheet set to another language may split the text there.
fn defused(text: &str) -> String {
    if is_number(text) {
        return text.to_owned();
    }
    let mut safe = String::new();
    for (index, part) in text.split_inclusive([',', ';']).enumerate() {
        let start = part.trim_start();
        safe += &part[..part.len() - start.len()];
        let runs = match start.chars().next() {
            Some('=' | '@' | '＝' | '＠') => true,
            // `a, -5` is an ordinary note. Doing harm takes a function or a
            // link to another program, which need one of these.
            Some('+' | '-' | '＋' | '－') => index == 0 || start.contains(['(', '|', '!']),
            _ => false,
        };
        if runs {
            safe.push('\'');
        }
        safe += start;
    }
    safe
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
