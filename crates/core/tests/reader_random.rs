//! Tables as people and programs write them, from known numbers, read back and compared:
//! values, names, units, columns and rows. None may differ without a word about it.
//!
//! `READER_SEED` and `READER_COUNT` make another run or a longer one, as in
//! `READER_COUNT=100000 cargo test -p tracker-core --test reader_random -- --nocapture`.

use std::collections::BTreeMap;
use tracker_core::sheet::{Fault, Note, Sheet, decode, read};
use tracker_core::table::Decimal;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn upto(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.upto(n) == 0
    }

    fn pick<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.upto(all.len())].clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    empty: bool,
    neg: bool,
    whole: String,
    part: String,
    exp: String,
    grouped: bool,
    /// Written with the other decimal sign than the rest.
    stray: bool,
    err: Option<String>,
}

impl Cell {
    fn truth(&self) -> Option<f64> {
        let minus = if self.neg { "-" } else { "" };
        let exp = if self.exp.is_empty() { "e0" } else { &self.exp };
        let text = format!("{minus}{}.{}0{exp}", self.whole, self.part);
        (!self.empty).then(|| text.parse().unwrap())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Enc {
    Utf8,
    Utf8Mark,
    Utf16Le,
    Utf16Be,
    Windows,
}

/// As written, its name and its unit.
type Name = (&'static str, &'static str, &'static str);

#[derive(Clone, Debug)]
struct Table {
    sep: &'static str,
    comma: bool,
    group: &'static str,
    minus: &'static str,
    enc: Enc,
    eol: &'static str,
    last_eol: bool,
    above: Vec<&'static str>,
    names: Option<Vec<Name>>,
    /// A second row with the units.
    units: bool,
    rows: Vec<Vec<Cell>>,
    trailing: usize,
    /// Programs fill short rows up with separators; people do not.
    padded: bool,
    /// Cells with a separator in them stand in quotation marks.
    quotes: bool,
    quote_all: bool,
    /// Before which rows there is an empty line.
    blanks: Vec<usize>,
    said: bool,
}

const NAMES: &[Name] = &[
    ("Length (m)", "Length", "m"),
    ("Period (s)", "Period", "s"),
    ("t / s", "t", "s"),
    ("T [s]", "T", "s"),
    ("Mass", "Mass", ""),
    ("m", "m", ""),
    ("V", "V", ""),
    ("h", "h", ""),
    ("t", "t", ""),
    ("x1", "x1", ""),
    ("Trial 1", "Trial 1", ""),
    ("Trial 2", "Trial 2", ""),
    ("Drop height (cm)", "Drop height", "cm"),
    ("Length, m", "Length, m", ""),
    ("Temperature (°C)", "Temperature", "°C"),
    ("v (m/s)", "v", "m/s"),
    ("± T (s)", "± T", "s"),
    ("Uncertainty (s)", "Uncertainty", "s"),
    ("a (m/s²)", "a", "m/s²"),
    ("t/s", "t", "s"),
    ("Force, average (N)", "Force, average", "N"),
    ("E", "E", ""),
    ("1/T (1/s)", "1/T", "1/s"),
    ("T² (s²)", "T²", "s²"),
];

const ABOVE: &[&str] = &[
    "Pendulum",
    "Falling ball",
    "Pendulum, group 7",
    "Room 5",
    "By Ann; Ben",
    "Ann, Ben and Cem",
    "Version 1.2, of May",
    "Date: 27 May 2026",
    "27.05.2026",
    "Group\t7",
    "Weather; cold",
    "2026",
    "\"Our table\"",
    "Data",
    "g = 9.81 m/s²",
    "We used 3 strings, 1 ball",
    "5 trials, 2 people",
    "---",
];

fn number(r: &mut Rng, places: usize, sci: bool, grouped: bool) -> Cell {
    let digits = r.pick(&[1, 1, 1, 2, 2, 3, 4, 5, 7]);
    let mut whole: String = (0..digits)
        .map(|_| char::from(b'0' + r.upto(10) as u8))
        .collect();
    whole = whole.trim_start_matches('0').to_owned();
    if whole.is_empty() {
        whole = "0".into();
    }
    let part = (0..places)
        .map(|_| char::from(b'0' + r.upto(10) as u8))
        .collect();
    let exp = if sci {
        r.pick(&["e3", "E-3", "E+03", "e-12", "e5"]).to_owned()
    } else {
        String::new()
    };
    Cell {
        empty: false,
        neg: r.one_in(4),
        whole,
        part,
        exp,
        grouped,
        stray: false,
        err: None,
    }
}

fn table(r: &mut Rng) -> Table {
    let width = 1 + r.upto(6);
    let height = 1 + r.upto(12);
    let sep = r.pick(&["\t", "\t", ";", ";", ",", ",", " ", "  ", ", ", "; "]);
    let comma = r.one_in(2);
    let has_groups = r.one_in(5);
    let group = match (comma, r.upto(4)) {
        (_, 0) => "\u{a0}",
        (_, 1) => "\u{202f}",
        (true, _) => ".",
        (false, _) => ",",
    };
    let gaps = r.one_in(3);
    let err = r.one_in(15);
    let strays = r.one_in(25);
    let wild = r.one_in(4);
    let kinds: Vec<(usize, bool)> = (0..width)
        .map(|_| (r.pick(&[0, 0, 1, 2, 2, 3, 4]), r.one_in(8)))
        .collect();
    let rows = (0..height)
        .map(|_| {
            kinds
                .iter()
                .map(|(places, sci)| {
                    let places = if wild { r.upto(4) } else { *places };
                    let mut cell = number(r, places, *sci, has_groups);
                    cell.empty = gaps && r.one_in(5);
                    cell.stray = strays && r.one_in(4) && !sep.contains(',');
                    if err && r.one_in(2) {
                        cell.err = Some(r.pick(&[" ± 0,1", "±0.1", " +/- 0.1", " ± 2"]).into());
                    }
                    cell
                })
                .collect()
        })
        .collect();
    let mut rows: Vec<Vec<Cell>> = rows;
    // Without one full row nobody can see where a gap is between spaces.
    if sep.trim().is_empty() && sep != "\t" {
        let full = r.upto(height);
        rows[full].iter_mut().for_each(|cell| cell.empty = false);
    }
    // A last column with nothing in it, and no separator for it, is not there.
    for column in 0..width {
        if rows.iter().all(|row| row[column].empty) {
            rows[0][column].empty = false;
        }
    }
    let names = (!r.one_in(3)).then(|| {
        let count = match r.upto(8) {
            0 => width.saturating_sub(1).max(1),
            1 => width + 1,
            _ => width,
        };
        (0..count).map(|_| r.pick(NAMES)).collect::<Vec<_>>()
    });
    let above = if r.one_in(2) { 0 } else { r.upto(13) };
    let blanks = if r.one_in(4) {
        (0..1 + r.upto(3)).map(|_| r.upto(height + 1)).collect()
    } else {
        vec![]
    };
    Table {
        sep,
        comma,
        group,
        minus: r.pick(&["-", "-", "−", "–"]),
        enc: r.pick(&[
            Enc::Utf8,
            Enc::Utf8Mark,
            Enc::Utf16Le,
            Enc::Utf16Be,
            Enc::Windows,
        ]),
        eol: r.pick(&["\n", "\r\n", "\r\n", "\r"]),
        last_eol: r.one_in(2),
        above: (0..above)
            .map(|_| r.pick(ABOVE))
            .filter(|a| *a != "2026" || names.is_some() || width > 1)
            .collect(),
        units: names.is_some() && r.one_in(8),
        names,
        rows,
        trailing: if r.one_in(5) { 1 + r.upto(3) } else { 0 },
        padded: !r.one_in(4),
        quotes: !r.one_in(4),
        quote_all: r.one_in(8),
        blanks,
        said: r.one_in(4),
    }
}

struct Truth {
    columns: Vec<Vec<Option<f64>>>,
    names: Vec<(String, String)>,
    rows: Vec<usize>,
}

impl Table {
    fn is_spaces(&self) -> bool {
        self.sep.trim().is_empty() && self.sep != "\t"
    }

    fn cell(&self, cell: &Cell) -> String {
        if cell.empty {
            return String::new();
        }
        let sign = if self.comma != cell.stray { "," } else { "." };
        let len = cell.whole.len();
        let mut text = String::new();
        if cell.neg {
            text.push_str(if self.enc == Enc::Windows && self.minus == "−" {
                "–"
            } else {
                self.minus
            });
        }
        for (at, digit) in cell.whole.chars().enumerate() {
            if cell.grouped && !cell.stray && at > 0 && (len - at).is_multiple_of(3) {
                text.push_str(if self.enc == Enc::Windows && self.group == "\u{202f}" {
                    "\u{a0}"
                } else {
                    self.group
                });
            }
            text.push(digit);
        }
        if !cell.part.is_empty() {
            text += sign;
            text += &cell.part;
        }
        text += &cell.exp;
        if let Some(err) = &cell.err {
            text += err;
        }
        text
    }

    fn quoted(&self, text: String) -> String {
        let needs = text.contains(self.sep.trim_matches(' ')) && !self.is_spaces();
        if !text.is_empty() && (self.quote_all || needs && self.quotes) {
            format!("\"{text}\"")
        } else {
            text
        }
    }

    fn line(&self, mut cells: Vec<String>) -> String {
        if !self.is_spaces() {
            if self.padded {
                let width = self.rows.first().map_or(0, Vec::len);
                while cells.len() < width {
                    cells.push(String::new());
                }
            } else {
                while cells.last().is_some_and(String::is_empty) {
                    cells.pop();
                }
            }
            for _ in 0..self.trailing {
                cells.push(String::new());
            }
        } else {
            cells.retain(|c| !c.is_empty());
        }
        cells.join(self.sep)
    }

    fn write(&self) -> (String, Truth) {
        let mut lines: Vec<String> = self.above.iter().map(|s| (*s).to_owned()).collect();
        if let Some(names) = &self.names {
            let first = |n: &Name| if self.units { n.1 } else { n.0 };
            lines.push(
                self.line(
                    names
                        .iter()
                        .map(|n| self.quoted(first(n).to_owned()))
                        .collect(),
                ),
            );
            if self.units {
                lines.push(
                    self.line(
                        names
                            .iter()
                            .map(|n| {
                                self.quoted(if n.2.is_empty() {
                                    String::new()
                                } else {
                                    format!("({})", n.2)
                                })
                            })
                            .collect(),
                    ),
                );
            }
        }
        let mut rows = Vec::new();
        for (at, row) in self.rows.iter().enumerate() {
            for _ in self.blanks.iter().filter(|b| **b == at) {
                lines.push(String::new());
            }
            lines.push(self.line(row.iter().map(|c| self.quoted(self.cell(c))).collect()));
            if row.iter().any(|c| !c.empty) {
                rows.push(lines.len());
            }
        }
        let mut text = lines.join(self.eol);
        if self.last_eol {
            text += self.eol;
        }
        let width = self.rows.first().map_or(0, Vec::len);
        let given = self.names.clone().unwrap_or_default();
        let (mut columns, mut names) = (Vec::new(), Vec::new());
        for place in 0..width.max(given.len()) {
            let values: Vec<_> = self
                .rows
                .iter()
                .filter(|row| row.iter().any(|c| !c.empty))
                .map(|row| row.get(place).and_then(Cell::truth))
                .collect();
            let name = given.get(place).map(|n| (n.1.to_owned(), n.2.to_owned()));
            if name.is_none() && values.iter().all(Option::is_none) {
                continue;
            }
            names.push(name.unwrap_or((format!("Column {}", columns.len() + 1), String::new())));
            columns.push(values);
        }
        (
            text,
            Truth {
                columns,
                names,
                rows,
            },
        )
    }

    fn bytes(&self, text: &str) -> Vec<u8> {
        match self.enc {
            Enc::Utf8 => text.as_bytes().to_vec(),
            Enc::Utf8Mark => format!("\u{feff}{text}").into_bytes(),
            Enc::Utf16Le => format!("\u{feff}{text}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
            Enc::Utf16Be => format!("\u{feff}{text}")
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect(),
            Enc::Windows => text
                .chars()
                .map(|c| match c {
                    '–' => 0x96,
                    '—' => 0x97,
                    c => {
                        assert!((c as u32) < 256, "{c:?}");
                        c as u32 as u8
                    }
                })
                .collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Values,
    Rows,
    Columns,
    Names,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict {
    Exact,
    ExactWithWord,
    Refused,
    DifferentWithWord,
    /// Nothing in the text shows it.
    NobodyCanTell,
    Silent(Kind),
}

/// Whether a note says more than which rows are not part of the table.
fn is_word(note: &Note) -> bool {
    !matches!(note, Note::Above(_) | Note::NoNumbers(_))
}

fn difference(found: &Sheet, truth: &Truth) -> Option<Kind> {
    if found.columns.len() != truth.columns.len() {
        return Some(Kind::Columns);
    }
    if found.rows != truth.rows {
        return Some(Kind::Rows);
    }
    // A cell that was not read is named.
    let is_named = |row: usize, column: usize| {
        let mut problems = found.problems.iter();
        problems.any(|p| p.row == row && p.column == column && p.fault != Fault::Empty)
    };
    for (column, (read, written)) in found.columns.iter().zip(&truth.columns).enumerate() {
        for ((row, read), written) in found.rows.iter().zip(&read.values).zip(written) {
            if read != written && !(read.is_none() && is_named(*row, column)) {
                return Some(Kind::Values);
            }
        }
    }
    let headings = found.columns.iter().map(|column| &column.heading);
    let names = headings.map(|heading| (heading.name.clone(), heading.unit.clone()));
    (!names.eq(truth.names.iter().cloned())).then_some(Kind::Names)
}

/// What no reader could find out:
/// - A title with as many cells as the table has columns looks like its names.
/// - `0,8` where somebody chose the decimal comma, but it stands between two columns.
/// - `0,8` where somebody chose the decimal point, but it is one number with a comma.
/// - `7.257` where somebody chose the decimal comma, or beside `7.257,8` in its column, but the
///   point is a decimal point.
/// - `Force, average` over two columns, where a comma and a space part the others too.
/// - `3,398` without quotation marks between commas, in a row that lacks a cell.
fn nobody_can_tell(table: &Table, kind: Kind) -> bool {
    let is_stray = |cell: &Cell| cell.stray && cell.part.len() == 3;
    let mut cells = table.rows.iter().flatten();
    let is_open = table.sep.starts_with(',') && table.group == "," && !table.quotes;
    if kind == Kind::Values && is_open && cells.clone().any(|c| c.grouped && c.whole.len() > 3) {
        return true;
    }
    let Some(names) = &table.names else {
        let is_said = match table.comma {
            true => table.said && table.sep.starts_with(','),
            false => table.said && cells.clone().any(|cell| cell.stray),
        };
        return kind == Kind::Names || is_said || (kind == Kind::Values && cells.any(is_stray));
    };
    let has_comma = names.iter().any(|name| name.0.contains(", "));
    match kind {
        Kind::Names => table.sep == ", " && has_comma && names.len() < table.rows[0].len(),
        Kind::Values => cells.any(is_stray),
        Kind::Columns => table.said && table.comma && table.sep.starts_with(','),
        Kind::Rows => false,
    }
}

fn judge(table: &Table) -> (Verdict, String) {
    let (text, truth) = table.write();
    let decoded = decode(&table.bytes(&text)).unwrap();
    assert_eq!(decoded.trim_start_matches('\u{feff}'), text);
    let sign = match table.comma {
        true => Decimal::Comma,
        false => Decimal::Point,
    };
    let Ok(found) = read(&decoded, table.said.then_some(sign)) else {
        return (Verdict::Refused, text);
    };
    let gaps = truth.columns.iter().flatten().filter(|v| v.is_none());
    let has_word = found.notes.iter().any(is_word)
        || found.problems.iter().any(|p| p.fault != Fault::Empty)
        // Cells are called empty that were never written.
        || found.problems.len() > gaps.count();
    let verdict = match (difference(&found, &truth), has_word) {
        (None, false) => Verdict::Exact,
        (None, true) => Verdict::ExactWithWord,
        (Some(_), true) => Verdict::DifferentWithWord,
        (Some(kind), false) if nobody_can_tell(table, kind) => Verdict::NobodyCanTell,
        (Some(kind), false) => Verdict::Silent(kind),
    };
    (verdict, text)
}

fn setting(name: &str, usual: u64) -> u64 {
    let given = std::env::var(name).ok();
    given.and_then(|text| text.parse().ok()).unwrap_or(usual)
}

/// How many of each, and the shortest text.
fn count_all(count: u64, mut one: impl FnMut() -> Table) -> BTreeMap<Verdict, (u64, String)> {
    let mut all: BTreeMap<Verdict, (u64, String)> = BTreeMap::new();
    for _ in 0..count {
        let (verdict, text) = judge(&one());
        let (number, shortest) = all.entry(verdict).or_insert((0, text.clone()));
        *number += 1;
        if text.len() < shortest.len() {
            *shortest = text;
        }
    }
    for (verdict, (number, shortest)) in &all {
        println!("{number:7} {verdict:?}, such as {shortest:?}");
    }
    all
}

#[test]
fn random_tables_are_read_as_written_or_with_a_word() {
    let mut rng = Rng(setting("READER_SEED", 1));
    let count = setting("READER_COUNT", 20_000);
    let all = count_all(count, || table(&mut rng));
    let silent = all.keys().filter(|v| matches!(v, Verdict::Silent(_)));
    assert_eq!(silent.count(), 0, "{all:#?}");
    let number = |verdict| all.get(&verdict).map_or(0, |(number, _)| *number);
    assert!(number(Verdict::NobodyCanTell) < count / 50);
    assert!(number(Verdict::Exact) + number(Verdict::ExactWithWord) > count / 2);
}

/// Tables with a decimal point and names with units, as a spreadsheet saves them.
#[test]
fn ordinary_tables_are_read_as_written_and_hardly_ever_need_a_word() {
    let mut rng = Rng(setting("READER_SEED", 1) ^ 0xABCD);
    let is_ordinary = |name: &&Name| !name.2.is_empty() && !name.0.contains(',');
    let names: Vec<Name> = NAMES.iter().filter(is_ordinary).copied().collect();
    let count = setting("READER_COUNT", 20_000);
    let all = count_all(count, || {
        let sep = rng.pick(&["\t", ";", ","]);
        let width = 2 + rng.upto(5);
        let kinds: Vec<usize> = (0..width).map(|_| rng.pick(&[0, 1, 2, 2, 3])).collect();
        let mut rows = Vec::new();
        for _ in 0..3 + rng.upto(10) {
            let cells = kinds
                .iter()
                .map(|places| number(&mut rng, *places, false, false));
            rows.push(cells.collect());
        }
        Table {
            sep,
            comma: false,
            group: ",",
            minus: "-",
            enc: Enc::Utf8,
            eol: "\r\n",
            last_eol: true,
            above: vec![],
            names: Some((0..width).map(|_| rng.pick(&names)).collect()),
            units: false,
            rows,
            trailing: 0,
            padded: true,
            quotes: true,
            quote_all: false,
            blanks: vec![],
            said: false,
        }
    });
    let number = |verdict| all.get(&verdict).map_or(0, |(number, _)| *number);
    assert_eq!(
        number(Verdict::Exact) + number(Verdict::ExactWithWord),
        count,
        "{all:#?}"
    );
    assert!(number(Verdict::ExactWithWord) < count / 100);
}
