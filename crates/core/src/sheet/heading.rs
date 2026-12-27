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

/// Others that are known behind a number. As names of a quantity or above a stroke, as in
/// `x/L`, they would be taken wrongly.
const OTHER_UNITS: [&str; 25] = [
    "Ω", "kΩ", "MΩ", "ohm", "mol", "T", "mT", "L", "l", "ml", "mL", "F", "µF", "nF", "pF", "eV",
    "bar", "mbar", "hPa", "dB", "lx", "cd", "H", "Wb", "MHz",
];

impl Heading {
    pub fn read(cell: &str) -> Self {
        let cell = cell.trim().trim_start_matches('\'');
        let cell = cell.trim_end_matches([',', ';']);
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
    is_made_of(text, |piece| UNITS.contains(&piece))
}

pub fn is_any_unit(text: &str) -> bool {
    is_made_of(text, |piece| {
        UNITS.contains(&piece) || OTHER_UNITS.contains(&piece)
    })
}

fn is_made_of(text: &str, is_known: impl Fn(&str) -> bool) -> bool {
    let pieces = text.split(['/', ' ', '·', '*']);
    let is_known = |piece: &str| {
        let end = piece.find(|c: char| "^-⁻⁰¹²³⁴⁵⁶⁷⁸⁹0123456789".contains(c));
        is_known(&piece[..end.unwrap_or(piece.len())])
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
        let names = above.last().map(|names| join(&names.cells).len());
        let names = names.filter(|names| *names == most || *names == usual);
        let width = names.unwrap_or(most);
        let headings = headings(above, records, width, separator, notes);
        return Fit { headings, width };
    }
    let headings = headings(above, records, usual, separator, notes);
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
    records: &[Record],
    width: usize,
    separator: Separator,
    notes: &mut Vec<Note>,
) -> Vec<Heading> {
    let Some((last, before)) = above.split_last() else {
        return Vec::new();
    };
    let is_spaces = separator == Separator::Spaces;
    let joined = |record: &Record| match is_spaces {
        true => join(&record.cells),
        false => record.cells.clone(),
    };
    // Loggers write the units in a row of their own, under the names.
    let strip = |cell: &String| {
        cell.trim_end_matches(',')
            .trim_matches(['(', ')', '[', ']'])
            .to_owned()
    };
    let is_bracketed = |cell: &str| {
        let inside = cell.trim_end_matches(',').strip_prefix(['(', '[']);
        inside.is_some_and(|inside| {
            inside
                .find([')', ']'])
                .is_some_and(|at| at + 1 == inside.len())
        })
    };
    let filled = || last.cells.iter().filter(|cell| !cell.is_empty());
    let is_sure = filled().all(|cell| is_bracketed(cell));
    // Between spaces the row above could as well be a title, as in `Ohm's law`.
    let is_like_units = is_sure || (!is_spaces && filled().all(|cell| is_unit(cell)));
    let (mut names, mut units, mut before) = (last, Vec::new(), before);
    if let Some((other, others)) = before.split_last().filter(|_| is_like_units) {
        let is_even = match is_spaces {
            true => joined(other).len() == last.cells.len() && last.cells.len() == width,
            false => other.wide == last.wide || (is_sure && other.wide > last.wide),
        };
        if is_even {
            units = last.cells.iter().map(strip).collect();
            // `V` and `A` may be names under a title too.
            if !is_sure {
                notes.push(Note::Units(last.row));
            }
        } else if is_sure {
            notes.push(Note::NoUnits(last.row));
        }
        if is_even || is_sure {
            (names, before) = (other, others);
        }
    }
    let (row, wide, cells) = (names.row, names.wide, joined(names));
    notes.extend(before.iter().map(|record| Note::Above(record.row)));
    let has = if is_spaces { cells.len() } else { wide };
    // One name for many columns is a title, and names for more are not of this table.
    let is_title = has == 1 && width > 1;
    if is_title && !is_spaces {
        notes.push(Note::NotNames(row));
        return Vec::new();
    }
    if has < width || has > width && is_spaces {
        notes.push(Note::Names {
            row,
            columns: width,
        });
        return Vec::new();
    }
    // The other names are missing, or it is a title and no name.
    if cells.len() == 1 && width > 1 {
        notes.push(Note::OneName(row));
    }
    // One of them may have a comma in it that was taken to part two.
    let most = records.iter().map(|record| record.wide).max().unwrap_or(0);
    if cells.len() > most || (separator == Separator::Comma && wide > most) {
        notes.push(Note::MoreNames(row));
    }
    let is_inside = |cell: &String| cell.trim_end_matches([',', ';']).contains([',', ';', '\t']);
    if is_spaces && cells.iter().any(is_inside) {
        notes.push(Note::CommaInName);
    }
    // `Falling ball` over two columns could be a title.
    let is_plain = |cell: &String| Heading::read(cell).unit.is_empty() && cell.chars().count() > 2;
    let ends_so = |cell: &String| cell.ends_with(',');
    let is_loose = records.iter().any(|r| r.cells.iter().any(ends_so));
    if is_spaces && width > 1 && (is_loose || cells.iter().any(is_plain)) {
        notes.push(Note::FromTitle(row));
    }
    let with_unit = |(place, cell): (usize, &String)| {
        let heading = Heading::read(cell);
        match units.get(place) {
            Some(unit) if heading.unit.is_empty() => Heading {
                unit: unit.clone(),
                ..heading
            },
            _ => heading,
        }
    };
    cells.iter().enumerate().map(with_unit).collect()
}

/// Spaces stand in names too: `Length (m)` is one name for one column. Units and numbers go to
/// the name before them, and `±` to the one after.
fn join(cells: &[String]) -> Vec<String> {
    // A row of units has no names that they could go to.
    if cells.iter().all(|cell| cell.starts_with(['(', '['])) {
        return cells.to_vec();
    }
    let mut all: Vec<String> = Vec::new();
    let mut is_open = false;
    for cell in cells {
        let is_number = cell.chars().all(|c| c.is_ascii_digit());
        let is_more = is_number || cell.starts_with(['(', '[', '/']);
        match all.last_mut() {
            Some(name) if is_more || is_open => {
                name.push(' ');
                name.push_str(cell);
            }
            _ => all.push(cell.clone()),
        }
        is_open = matches!(cell.as_str(), "±" | "/" | "+/-")
            || cell.ends_with(',')
            // `1. Trial`
            || (cell.ends_with('.') && cell.starts_with(|c: char| c.is_ascii_digit()))
            || cell.starts_with(['(', '[']) && !cell.ends_with([')', ']']);
    }
    all
}
