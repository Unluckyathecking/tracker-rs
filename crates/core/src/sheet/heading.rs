//! The names of the columns, with their units.

use super::split::Record;
use super::{MOST_COLUMNS, Note, Separator};

/// Such as `Length (m)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    pub name: String,
    /// As it was written. Empty if there is none.
    pub unit: String,
    /// Whether it says that the column holds the ± of another.
    pub is_half: bool,
    /// Whether it says that the numbers are in per cent, or a part of something else.
    pub is_share: bool,
}

/// Words for a ±. A standard deviation is none: it covers two thirds of the errors only.
const HALF: [&str; 9] = [
    "±",
    "+/-",
    "+-",
    "uncertainty",
    "uncertainties",
    "error",
    "errors",
    "unsicherheit",
    "fehler",
];

/// Units that a bare stroke may stand before, as in `t/s`. With other words the stroke may
/// be part of the name.
const UNITS: [&str; 34] = [
    "s", "ms", "min", "h", "m", "cm", "mm", "km", "µm", "nm", "kg", "g", "mg", "N", "mN", "kN",
    "J", "mJ", "kJ", "W", "V", "mV", "A", "mA", "Hz", "kHz", "K", "°C", "C", "Pa", "kPa", "rad",
    "°", "%",
];

impl Heading {
    pub fn read(cell: &str) -> Self {
        let cell = cell.trim().trim_start_matches('\'');
        let (name, unit) = with_unit(cell);
        let lower = name.to_lowercase();
        let mut words = lower.split(|c: char| c.is_whitespace() || "()[],:".contains(c));
        let is_half = words.any(|word| HALF.contains(&word) || word.starts_with('±'));
        let parts = [
            "%",
            "percent",
            "per cent",
            "prozent",
            "relativ",
            "fractional",
        ];
        let whole = cell.to_lowercase();
        let is_share = parts.iter().any(|part| whole.contains(part));
        Self {
            name,
            unit,
            is_half,
            is_share,
        }
    }

    /// With a name of its own if it has none.
    pub fn or_numbered(self, number: usize) -> Self {
        let name = match self.name.is_empty() {
            true => format!("Column {number}"),
            false => self.name,
        };
        Self { name, ..self }
    }
}

/// `Length (m)`, `Length [m]`, `Length / m`, `t/s` and `v / (m/s)`.
fn with_unit(cell: &str) -> (String, String) {
    let tidy = |name: &str, unit: &str| (name.trim().to_owned(), unit.trim().to_owned());
    if let Some((name, unit)) = cell.split_once(" / ") {
        let unit = unit.trim();
        let inside = unit.strip_prefix('(').and_then(|u| u.strip_suffix(')'));
        return tidy(name, inside.unwrap_or(unit));
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(before) = cell.strip_suffix(close)
            && let Some((name, unit)) = before.rsplit_once(open)
        {
            // `v/(m/s)`
            return tidy(name.trim_end().trim_end_matches('/'), unit);
        }
    }
    match cell.split_once('/') {
        Some((name, unit)) if is_unit(unit) && !is_unit(cell) => tidy(name, unit),
        _ => tidy(cell, ""),
    }
}

/// Whether it is made of well-known units only, such as `m/s^2`.
fn is_unit(text: &str) -> bool {
    let pieces = text.split(['/', ' ', '·', '*']);
    let is_known = |piece: &str| {
        let end = piece.find(|c: char| "^-⁻⁰¹²³⁴⁵⁶⁷⁸⁹0123456789".contains(c));
        UNITS.contains(&&piece[..end.unwrap_or(piece.len())])
    };
    !text.trim().is_empty() && pieces.filter(|piece| !piece.is_empty()).all(is_known)
}

/// What stands above the numbers, and how many cells their rows should have.
pub struct Fit {
    /// Empty if there are none that fit.
    pub headings: Vec<Heading>,
    pub width: usize,
}

pub fn of(
    above: &[Record],
    records: &[Record],
    separator: Separator,
    notes: &mut Vec<Note>,
) -> Fit {
    let usual = usual(records.iter().map(|record| record.cells.len()));
    if separator == Separator::Spaces {
        // Every gap makes a row shorter.
        let most = records.iter().filter(|record| record.is_all_numbers());
        let most = most.map(|r| r.cells.len()).max().unwrap_or(usual);
        let names = above
            .last()
            .map(|names| [names.cells.len(), join(&names.cells, 0).len()]);
        let mut fitting = names.into_iter().flatten();
        let width = fitting.find(|names| *names == most || *names == usual);
        let width = width.unwrap_or(most);
        let headings = headings(above, width, separator, notes);
        return Fit { headings, width };
    }
    let headings = headings(above, usual, separator, notes);
    // Programs write as many separators in each row as there are columns.
    let wide = match (above.last(), headings.is_empty()) {
        (Some(names), false) => names.wide,
        _ => self::usual(records.iter().map(|record| record.wide)),
    };
    let fitting = records.iter().map(|record| record.cells.len());
    let width = fitting.filter(|has| *has <= wide).max().unwrap_or(0);
    let width = width.max(headings.len());
    Fit { headings, width }
}

/// The one that comes most often, and the largest of those.
fn usual(all: impl Iterator<Item = usize>) -> usize {
    let mut counts = [0_usize; MOST_COLUMNS + 1];
    all.for_each(|one| counts[one.min(MOST_COLUMNS)] += 1);
    let most = (0..counts.len()).max_by_key(|one| counts[*one]);
    most.unwrap_or(0)
}

/// The names for so many columns.
fn headings(
    above: &[Record],
    width: usize,
    separator: Separator,
    notes: &mut Vec<Note>,
) -> Vec<Heading> {
    let Some((last, before)) = above.split_last() else {
        return Vec::new();
    };
    let joined = |record: &Record| match separator {
        Separator::Spaces => join(&record.cells, width),
        _ => record.cells.clone(),
    };
    let cells = joined(last);
    // Loggers write the units in a row of their own, under the names.
    let units = cells
        .iter()
        .map(|cell| cell.trim_matches(['(', ')', '[', ']']));
    let units: Vec<&str> = units.collect();
    let is_units = units.iter().any(|unit| !unit.is_empty())
        && units.iter().all(|unit| unit.is_empty() || is_unit(unit));
    let (cells, units, before) = match before.split_last() {
        Some((names, before)) if is_units => (joined(names), units, before),
        _ => (cells.clone(), Vec::new(), before),
    };
    let row = above[before.len()].row;
    notes.extend(before.iter().map(|record| Note::Above(record.row)));
    // One name for many columns is a title, and names for more are not of this table.
    let is_title = cells.len() == 1 && width > 1;
    let has = match separator {
        Separator::Spaces => cells.len(),
        // The last name may be missing where there is a place for it.
        _ => above[above.len() - 1].wide,
    };
    let is_other = has < width || has > width && separator == Separator::Spaces;
    if is_title || is_other {
        notes.push(match is_title {
            true => Note::Above(row),
            false => Note::Names {
                row,
                columns: width,
            },
        });
        return Vec::new();
    }
    let with_unit = |(place, cell): (usize, &String)| {
        let heading = Heading::read(cell);
        match units.get(place) {
            Some(unit) if heading.unit.is_empty() => Heading {
                unit: (*unit).to_owned(),
                ..heading
            },
            _ => heading,
        }
    };
    cells.iter().enumerate().map(with_unit).collect()
}

/// Spaces stand in names too: `Length (m)` is one name for one column. Units go to the name
/// before them, and `±` to the one after.
fn join(cells: &[String], width: usize) -> Vec<String> {
    if cells.len() <= width {
        return cells.to_vec();
    }
    let mut all: Vec<String> = Vec::new();
    let mut is_open = false;
    for cell in cells {
        let is_unit = cell.starts_with(['(', '[', '/']);
        match all.last_mut() {
            Some(name) if is_unit || is_open => {
                name.push(' ');
                name.push_str(cell);
            }
            _ => all.push(cell.clone()),
        }
        is_open = matches!(cell.as_str(), "±" | "/" | "+/-")
            || cell.starts_with(['(', '[']) && !cell.ends_with([')', ']']);
    }
    all
}
