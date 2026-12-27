//! Random tables written from known numbers, read back and compared: values, names, units,
//! columns and rows. `cargo test -p tracker-core --test reader_random -- --nocapture`.
//! READER_SEED and READER_COUNT change the run.
#![allow(clippy::all, clippy::pedantic, dead_code)]

use std::collections::BTreeMap;
use tracker_core::sheet::{Fault, Note, Sheet, SheetError, decode, read};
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
    has_names: bool,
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
            if cell.grouped && !cell.stray && at > 0 && (len - at) % 3 == 0 {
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
                has_names: self.names.is_some(),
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
    RowNumbers,
    Names,
    /// `9,4 8.120`: nobody can tell whether the second is eight or eight thousand.
    StrayThousands,
    /// A title that has as many cells as the table is taken for its names. Nobody can tell.
    TitleAsNames,
    /// The names are not used, and the only word is that the row is above the names.
    Unnamed,
}

#[derive(Clone, Debug, PartialEq)]
enum Verdict {
    Exact(bool),
    Refused(String),
    Said(Vec<&'static str>),
    Silent(Kind),
}

fn word(note: &Note) -> &'static str {
    match note {
        Note::Thousands(_) => "Thousands",
        Note::CommaBetween => "CommaBetween",
        Note::BothSigns => "BothSigns",
        Note::Names { .. } => "Names",
        Note::Above(_) => "Above",
        Note::NoNumbers(_) => "NoNumbers",
    }
}

fn difference(found: &Sheet, truth: &Truth) -> Option<Kind> {
    // A row or cell that is not read has a problem; that is compared in `verdict`.
    let failed = |row: usize, column: usize| {
        found
            .problems
            .iter()
            .any(|p| p.row == row && p.column == column && p.fault != Fault::Empty)
    };
    if found.columns.len() != truth.columns.len() {
        return Some(Kind::Columns);
    }
    if found.rows.len() != truth.rows.len() {
        return Some(Kind::Rows);
    }
    for (column, (a, b)) in found.columns.iter().zip(&truth.columns).enumerate() {
        for (at, (a, b)) in a.values.iter().zip(b).enumerate() {
            let same = match (a, b) {
                (Some(a), Some(b)) => a == b,
                (None, None) => true,
                (None, Some(_)) => failed(found.rows[at], column),
                _ => false,
            };
            if !same {
                return Some(Kind::Values);
            }
        }
    }
    if found.rows != truth.rows {
        return Some(Kind::RowNumbers);
    }
    let names: Vec<_> = found
        .columns
        .iter()
        .map(|c| (c.heading.name.clone(), c.heading.unit.clone()))
        .collect();
    if names != truth.names {
        if !truth.has_names {
            return Some(Kind::TitleAsNames);
        }
        let none = names
            .iter()
            .enumerate()
            .all(|(k, n)| n.0 == format!("Column {}", k + 1));
        return Some(if none { Kind::Unnamed } else { Kind::Names });
    }
    None
}

fn judge(table: &Table) -> (Verdict, Option<Sheet>, String) {
    let (text, truth) = table.write();
    let decoded = decode(&table.bytes(&text)).unwrap();
    assert_eq!(decoded.trim_start_matches('\u{feff}'), text);
    let decimal = table.said.then_some(if table.comma {
        Decimal::Comma
    } else {
        Decimal::Point
    });
    let found = match read(&decoded, decimal) {
        Ok(found) => found,
        Err(why) => {
            let why = match why {
                SheetError::Together(_) => "Together".into(),
                other => format!("{other:?}"),
            };
            return (Verdict::Refused(why), None, text);
        }
    };
    let mut words: Vec<&'static str> = found.notes.iter().map(word).collect();
    words.extend(found.problems.iter().filter_map(|p| match p.fault {
        Fault::Empty => None,
        Fault::Words(_) => Some("words"),
        Fault::OtherSign(_) => Some("sign"),
        Fault::Size(_) => Some("size"),
        Fault::Misfit { .. } => Some("misfit"),
    }));
    words.sort();
    words.dedup();
    let strong: Vec<&'static str> = words
        .iter()
        .copied()
        .filter(|w| !matches!(*w, "Above" | "NoNumbers"))
        .collect();
    let verdict = match difference(&found, &truth) {
        None => Verdict::Exact(!strong.is_empty()),
        // Cells are called empty, or columns to be without numbers, that were never written.
        Some(Kind::Columns | Kind::Rows | Kind::Values)
            if strong.is_empty()
                && found.problems.len()
                    > truth
                        .columns
                        .iter()
                        .flatten()
                        .filter(|v| v.is_none())
                        .count() =>
        {
            Verdict::Said(vec!["cells called empty"])
        }
        Some(Kind::Values | Kind::Columns)
            if strong.is_empty()
                && table
                    .rows
                    .iter()
                    .flatten()
                    .any(|c| c.stray && !c.empty && c.part.len() == 3) =>
        {
            Verdict::Silent(Kind::StrayThousands)
        }
        Some(kind) if strong.is_empty() => Verdict::Silent(kind),
        // One of the table's rows is left out of the names with a word that it is `above` them.
        Some(_) => Verdict::Said(strong),
    };
    (verdict, Some(found), text)
}

/// Smaller tables of the same kind.
fn smaller(t: &Table) -> Vec<Table> {
    let mut all = Vec::new();
    let mut with = |f: &dyn Fn(&mut Table)| {
        let mut c = t.clone();
        f(&mut c);
        all.push(c);
    };
    for k in 0..t.above.len() {
        with(&|c| {
            c.above.remove(k);
        });
    }
    for k in 0..t.rows.len() {
        if t.rows.len() > 2 {
            with(&|c| {
                c.rows.remove(k);
            });
        }
    }
    let width = t.rows[0].len();
    for k in 0..width {
        if width > 1 {
            with(&|c| {
                for row in &mut c.rows {
                    row.remove(k);
                }
                if let Some(names) = &mut c.names {
                    if k < names.len() && names.len() > 1 {
                        names.remove(k);
                    }
                }
            });
        }
    }
    if t.names.is_some() {
        with(&|c| {
            c.names = None;
            c.units = false;
        });
    }
    if t.units {
        with(&|c| c.units = false);
    }
    if !t.blanks.is_empty() {
        with(&|c| c.blanks.clear());
    }
    if t.trailing > 0 {
        with(&|c| c.trailing = 0);
    }
    if t.enc != Enc::Utf8 {
        with(&|c| c.enc = Enc::Utf8);
    }
    if t.eol != "\n" {
        with(&|c| c.eol = "\n");
    }
    if t.last_eol {
        with(&|c| c.last_eol = false);
    }
    if t.minus != "-" {
        with(&|c| c.minus = "-");
    }
    if t.quote_all {
        with(&|c| c.quote_all = false);
    }
    if !t.quotes {
        with(&|c| c.quotes = true);
    }
    if !t.padded {
        with(&|c| c.padded = true);
    }
    if t.said {
        with(&|c| c.said = false);
    }
    if t.sep.len() > 1 {
        with(&|c| {
            c.sep = match c.sep {
                "; " => ";",
                ", " => ",",
                _ => " ",
            }
        });
    }
    if let Some(names) = &t.names {
        for k in 0..names.len() {
            for simple in [NAMES[4], NAMES[0]] {
                if names[k] != simple && names[k].0.len() > simple.0.len() {
                    with(&|c| c.names.as_mut().unwrap()[k] = simple);
                }
            }
        }
    }
    for i in 0..t.rows.len() {
        for j in 0..width {
            let cell = &t.rows[i][j];
            let mut edit = |f: &dyn Fn(&mut Cell)| with(&|c| f(&mut c.rows[i][j]));
            if cell.empty {
                edit(&|c| c.empty = false);
                continue;
            }
            if cell.neg {
                edit(&|c| c.neg = false);
            }
            if cell.stray {
                edit(&|c| c.stray = false);
            }
            if cell.err.is_some() {
                edit(&|c| c.err = None);
            }
            if !cell.exp.is_empty() {
                edit(&|c| c.exp.clear());
            }
            if cell.grouped {
                edit(&|c| c.grouped = false);
            }
            if !cell.part.is_empty() {
                edit(&|c| c.part.clear());
            }
            if cell.part.len() > 1 {
                edit(&|c| {
                    c.part.pop();
                });
            }
            if cell.whole.len() > 1 {
                edit(&|c| {
                    c.whole.pop();
                });
            }
        }
    }
    all
}

fn reduce(mut t: Table) -> Table {
    let Verdict::Silent(kind) = judge(&t).0 else {
        return t;
    };
    let is_fair = |t: &Table| {
        let spaces = t.sep.trim().is_empty() && t.sep != "\t";
        (!spaces || t.rows.iter().any(|row| row.iter().all(|c| !c.empty)))
            && (0..t.rows[0].len()).all(|k| t.rows.iter().any(|row| !row[k].empty))
            && (t.names.is_some() || t.rows[0].len() > 1 || !t.above.contains(&"2026"))
    };
    'again: loop {
        for c in smaller(&t).into_iter().filter(is_fair) {
            if judge(&c).0 == Verdict::Silent(kind) {
                t = c;
                continue 'again;
            }
        }
        return t;
    }
}

/// A cause already understood, so that others are seen beside it.
fn cause(t: &Table, kind: Kind) -> &'static str {
    let spaces = t.sep.trim().is_empty() && t.sep != "\t";
    let width = t.rows[0].len();
    let Some(names) = &t.names else {
        return "no names";
    };
    let units = ["m", "V", "h"];
    match kind {
        Kind::Names if t.units && spaces => "a row of units between spaces",
        Kind::Names
            if !t.above.is_empty() && !t.units && names.iter().all(|n| units.contains(&n.0)) =>
        {
            "names that are units"
        }
        Kind::Names if spaces && names.len() < width => "fewer names than columns, between spaces",
        Kind::Names if spaces => "names between spaces",
        _ if names.len() > width && !t.padded => "more names than columns, rows not filled up",
        _ if t.said => "sign said",
        _ if t.eol == "\r" => "CR",
        _ => "other",
    }
}

fn env(name: &str, or: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(or)
}

#[test]
fn random_tables_are_read_exactly_or_with_a_word() {
    let (seed, count) = (env("READER_SEED", 1), env("READER_COUNT", 200_000));
    let mut r = Rng(seed);
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut found: BTreeMap<(Kind, &'static str, String), (usize, Table)> = BTreeMap::new();
    let mut beside: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let begun = std::time::Instant::now();
    for _ in 0..count {
        let t = table(&mut r);
        let (verdict, sheet, text) = judge(&t);
        // Numbers that are other ones, and what was said beside them: is it about them?
        if let (Verdict::Said(words), Some(sheet)) = (&verdict, &sheet) {
            let truth = t.write().1;
            let wrong = sheet.columns.len() == truth.columns.len()
                && sheet.rows.iter().enumerate().any(|(at, row)| {
                    truth.rows.iter().position(|r| r == row).is_some_and(|k| {
                        sheet
                            .columns
                            .iter()
                            .zip(&truth.columns)
                            .any(|(a, b)| a.values[at].is_some() && a.values[at] != b[k])
                    })
                });
            if wrong {
                let entry = beside
                    .entry(format!("{words:?}"))
                    .or_insert((0, text.clone()));
                entry.0 += 1;
                if text.len() < entry.1.len() {
                    entry.1 = text;
                }
            }
        }
        *tally
            .entry(match &verdict {
                Verdict::Exact(true) => "exact, with a word".into(),
                Verdict::Exact(false) => "exact".into(),
                Verdict::Silent(kind) => format!("SILENT {kind:?}"),
                Verdict::Refused(_) => "refused".into(),
                Verdict::Said(_) => "different, with a word".into(),
            })
            .or_default() += 1;
        if let Verdict::Silent(kind) = verdict {
            let small = reduce(t);
            // One entry for each shape: digits are all the same.
            let shape: String = small
                .write()
                .0
                .chars()
                .map(|c| if c.is_ascii_digit() { '1' } else { c })
                .collect();
            found
                .entry((kind, cause(&small, kind), shape))
                .or_insert((0, small))
                .0 += 1;
        }
    }
    println!("seed {seed}, {count} tables in {:?}", begun.elapsed());
    for (what, count) in &tally {
        println!("{count:7} {what}");
    }
    println!("other numbers in the same columns, beside these words:");
    for (words, (count, text)) in &beside {
        println!("{count:7} {words} {text:?}");
    }
    let mut all: Vec<_> = found.into_iter().collect();
    all.sort_by_key(|((kind, cause, _), (count, _))| (*kind, *cause, std::cmp::Reverse(*count)));
    let mut shown: BTreeMap<(Kind, &str), usize> = BTreeMap::new();
    let mut causes: BTreeMap<(Kind, &str), usize> = BTreeMap::new();
    for ((kind, cause, _), (count, _)) in &all {
        *causes.entry((*kind, *cause)).or_default() += count;
    }
    for (cause, count) in &causes {
        println!("{count:7} {cause:?}");
    }
    for ((kind, cause, _), (count, t)) in &all {
        let shown = shown.entry((*kind, *cause)).or_default();
        *shown += 1;
        if *shown > env("READER_SHOW", 14) as usize {
            continue;
        }
        let (_, sheet, text) = judge(t);
        let sheet = sheet.unwrap();
        println!(
            "{count:5} {kind:?}, {cause}: {text:?} sep={:?} comma={} said={} enc={:?}",
            t.sep, t.comma, t.said, t.enc
        );
        let read: Vec<_> = sheet
            .columns
            .iter()
            .map(|c| (&c.heading.name, &c.heading.unit, &c.values))
            .collect();
        println!(
            "      read {read:?} rows {:?} {:?} notes {:?}",
            sheet.rows, sheet.separator, sheet.notes
        );
    }
    println!("{} shapes", all.len());
    let silent: usize = tally
        .iter()
        .filter(|(k, _)| {
            k.starts_with("SILENT") && !k.ends_with("TitleAsNames") && !k.ends_with("Unnamed")
        })
        .map(|(_, n)| n)
        .sum();
    assert_eq!(
        silent, 0,
        "tables read otherwise than written, without a word"
    );
}

/// How often an ordinary table, as a spreadsheet saves it, gets a needless word.
#[test]
fn ordinary_tables_need_no_word() {
    let mut r = Rng(env("READER_SEED", 1) ^ 0xABCD);
    let ordinary: Vec<Name> = NAMES
        .iter()
        .copied()
        .filter(|n| !n.2.is_empty() && !n.0.contains(','))
        .collect();
    let mut tally: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for _ in 0..env("READER_COUNT", 20_000) {
        let sep = r.pick(&["\t", ";", ","]);
        let width = 2 + r.upto(5);
        let kinds: Vec<usize> = (0..width).map(|_| r.pick(&[0, 1, 2, 2, 3])).collect();
        let rows = (0..3 + r.upto(10))
            .map(|_| {
                kinds
                    .iter()
                    .map(|p| number(&mut r, *p, false, false))
                    .collect()
            })
            .collect();
        let t = Table {
            sep,
            comma: false,
            group: ",",
            minus: "-",
            enc: Enc::Utf8,
            eol: "\r\n",
            last_eol: true,
            above: vec![],
            names: Some((0..width).map(|_| r.pick(&ordinary)).collect()),
            units: false,
            rows,
            trailing: 0,
            padded: true,
            quotes: true,
            quote_all: false,
            blanks: vec![],
            said: false,
        };
        let (verdict, sheet, text) = judge(&t);
        let notes: Vec<_> = sheet
            .iter()
            .flat_map(|s| s.notes.iter().map(word))
            .collect();
        let inverse = if text.contains("1/T") { "with 1/T" } else { "" };
        let entry = tally
            .entry(format!("{sep:?} {inverse} {verdict:?} {notes:?}"))
            .or_insert((0, text.clone()));
        entry.0 += 1;
        if text.len() < entry.1.len() {
            entry.1 = text;
        }
    }
    for (what, (count, text)) in tally {
        println!("{count:7} {what}   {text:?}");
    }
}
