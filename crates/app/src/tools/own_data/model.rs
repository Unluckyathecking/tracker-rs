//! The numbers as they were typed or pasted, which of them go on the graph, and what is wrong
//! with the others.

use crate::model::{Axis, Kind, Session, Way, quantity, tidy_unit};
use crate::ui::Placed;
use serde::{Deserialize, Serialize};
use tracker_core::analysis::Quantity;
use tracker_core::fit::{Model, Pair};
use tracker_core::geom::Measured;
use tracker_core::notation;
use tracker_core::project::{LONGEST, is_unseen};
use tracker_core::sheet::{self, Column, Fault, Note, Sheet};
use tracker_core::table::Decimal;

pub const KEY: &str = "own_data";

/// Names of columns are cut to this on the graph, and in sentences.
const LONGEST_NAME: usize = 24;

/// What the project keeps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    /// The text as it is, line by line. Each line is cut at its tabs, as a project keeps no
    /// text with one inside. A piece of the greatest length goes on in the next one.
    pub lines: Vec<Vec<String>>,
    /// The decimal sign, if the student has said it.
    pub sign: Option<Sign>,
    /// Places of columns. Nothing where the program has chosen.
    pub across: Option<usize>,
    pub up: Option<usize>,
    pub half_across: Half,
    pub half_up: Half,
    pub curve: Option<Chosen>,
    pub over: Option<Over>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Sign {
    Point,
    Comma,
}

/// Where the ± of a column is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Half {
    /// In the column whose name says so, if there is one.
    #[default]
    ByName,
    None,
    In(usize),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Chosen {
    Ready(Model),
    /// With `x` for what is along the bottom. It may be empty or wrong.
    Typed(String),
}

/// The numbers are shown over the motion too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Over {
    /// The name of what the graph showed when it was asked for.
    pub quantity: String,
    /// Seconds to add to the times of the numbers.
    pub shift: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Across,
    Up,
}

impl Saved {
    pub fn of(session: &Session) -> Result<Self, String> {
        let saved: Self = session.part(KEY)?;
        let is_right = saved
            .over
            .as_ref()
            .is_none_or(|over| over.shift.is_finite());
        is_right
            .then_some(saved)
            .ok_or_else(|| "The time shift of your own data is no number.".into())
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        for (k, line) in self.lines.iter().enumerate() {
            if k > 0 {
                text.push('\n');
            }
            for (k, piece) in line.iter().enumerate() {
                text.push_str(piece);
                if k + 1 < line.len() && piece.chars().count() < LONGEST {
                    text.push('\t');
                }
            }
        }
        text
    }

    pub fn set_text(&mut self, text: &str) {
        self.lines = match text {
            "" => Vec::new(),
            text => {
                let cells = |line: &str| line.split('\t').flat_map(pieces).collect();
                text.split('\n').map(cells).collect()
            }
        };
    }

    pub fn decimal(&self) -> Option<Decimal> {
        self.sign.map(|sign| match sign {
            Sign::Point => Decimal::Point,
            Sign::Comma => Decimal::Comma,
        })
    }

    pub fn choose(&mut self, side: Side, column: usize) {
        match side {
            Side::Across => self.across = Some(column),
            Side::Up => self.up = Some(column),
        }
    }

    pub fn half(&mut self, side: Side) -> &mut Half {
        match side {
            Side::Across => &mut self.half_across,
            Side::Up => &mut self.half_up,
        }
    }

    /// Other numbers have other columns. The curve may be meant for them too.
    pub fn forget_columns(&mut self) {
        *self = Self {
            lines: std::mem::take(&mut self.lines),
            curve: self.curve.take(),
            ..Self::default()
        };
    }
}

/// Cut where a project can't keep more in one piece. The last one is always shorter.
fn pieces(cell: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut rest = cell;
    while let Some((at, _)) = rest.char_indices().nth(LONGEST) {
        all.push(rest[..at].to_owned());
        rest = &rest[at..];
    }
    let is_full = rest.chars().count() == LONGEST;
    all.push(rest.to_owned());
    all.extend(is_full.then(String::new));
    all
}

/// With one kind of line end. What a project does not keep gets a mark that can be seen:
/// without a word, a number could be another one afterwards.
pub fn tidy(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let is_kept = |c: char| matches!(c, '\n' | '\t') || !is_unseen(c);
    let kept = text
        .chars()
        .map(|c| if is_kept(c) { c } else { '\u{fffd}' });
    kept.collect()
}

fn cut(name: &str, most: usize) -> String {
    let mut short: String = name.chars().take(most).collect();
    if short.len() < name.len() {
        short.push('…');
    }
    short
}

/// The names to choose from, each only once.
pub fn names(sheet: &Sheet) -> Vec<String> {
    let name = |column: &Column| cut(&column.heading.name, LONGEST_NAME);
    let all: Vec<String> = sheet.columns.iter().map(name).collect();
    let is_twice = |name: &String| all.iter().filter(|other| *other == name).count() > 1;
    let numbered = all
        .iter()
        .enumerate()
        .map(|(k, name)| match is_twice(name) {
            true => format!("{name} (column {})", k + 1),
            false => name.clone(),
        });
    numbered.collect()
}

pub fn has_numbers(column: &Column) -> bool {
    column.values.iter().any(Option::is_some)
}

/// What there is to draw and to fit.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub across: Axis,
    pub up: Axis,
    /// The places of the columns on show.
    pub columns: [usize; 2],
    /// Those of their ±.
    pub halves: [Option<usize>; 2],
    pub points: Vec<Placed>,
    pub pairs: Vec<Pair>,
    /// Rows without a number for one of the axes, in order.
    pub left_out: Vec<usize>,
    /// What is wrong with which row, and what else to know. Warnings first.
    pub notes: Vec<(String, bool)>,
}

impl View {
    pub fn of(saved: &Saved, sheet: &Sheet) -> Result<Self, String> {
        let columns = columns(saved, sheet)?;
        let names = names(sheet);
        let mut notes = Vec::new();
        let halves = [Side::Across, Side::Up].map(|side| {
            let of = columns[side as usize];
            let half = match side {
                Side::Across => saved.half_across,
                Side::Up => saved.half_up,
            };
            let found = half_of(sheet, of, half)?;
            let why = share(sheet, &names, of, found);
            let why = why.or_else(|| other_unit(sheet, &names, of, found));
            let is_used = why.is_none();
            notes.extend(why);
            is_used.then_some(found)
        });
        let value = |column: usize, row: usize| sheet.columns[column].values[row];
        // Only a ± above zero says anything.
        let half = |side: usize, row: usize| value(halves[side]?, row).filter(|half| *half > 0.0);
        let mut left_out = Vec::new();
        let mut used = Vec::new();
        for (row, number) in sheet.rows.iter().enumerate() {
            match columns.map(|column| value(column, row)) {
                [Some(x), Some(y)] => used.push((row, x, y)),
                _ => left_out.push(*number),
            }
        }
        let axis = |side: usize| {
            let column = &sheet.columns[columns[side]];
            let largest = used.iter().map(|(_, x, y)| [x, y][side].abs());
            Axis::new(
                &names[columns[side]],
                &cut(&column.heading.name, 10),
                &column.heading.unit,
                largest.fold(0.0, f64::max),
            )
        };
        let (across, up) = (axis(0), axis(1));
        let points = used.iter().map(|&(row, x, y)| Placed {
            at: [across.at(x), up.at(y)],
            halves: [
                half(0, row).map(|h| across.at(h)),
                half(1, row).map(|h| up.at(h)),
            ],
        });
        let measured = |value, half: Option<f64>| Measured::new(value, half.unwrap_or(0.0) / 1.96);
        let pairs = used.iter().map(|&(row, x, y)| Pair {
            time: x,
            x: measured(x, half(0, row)),
            y: measured(y, half(1, row)),
        });
        let (points, pairs) = (points.collect(), pairs.collect());
        notes.extend(problems(sheet, columns));
        for (side, place) in halves.iter().enumerate() {
            let name = place.map(|place| &*names[place]);
            let all: Vec<_> = used.iter().map(|(row, ..)| half(side, *row)).collect();
            let rows: Vec<_> = used.iter().map(|(row, ..)| sheet.rows[*row]).collect();
            notes.extend(name.and_then(|name| without_half(name, &rows, &all)));
        }
        let mut notes: Vec<(String, bool)> = notes.into_iter().map(|note| (note, true)).collect();
        notes.extend(sheet.notes.iter().map(|note| {
            let is_warning = !matches!(
                note,
                Note::NoNumbers(_)
                    | Note::Above(_)
                    | Note::Units(_)
                    | Note::FromTitle(_)
                    | Note::NotNames(_)
            );
            (note.to_string(), is_warning)
        }));
        notes.sort_by_key(|(_, is_warning)| !is_warning);
        Ok(Self {
            across,
            up,
            columns,
            halves,
            points,
            pairs,
            left_out,
            notes,
        })
    }

    pub fn has_half(&self) -> bool {
        self.points.iter().any(|point| point.halves != [None; 2])
    }

    /// Times and values for the graph of the motion, in the order of the times.
    pub fn over(&self, shift: f64) -> Vec<[f64; 2]> {
        let places = self.pairs.iter().map(|p| [p.x.value + shift, p.y.value]);
        let mut places: Vec<[f64; 2]> = places.collect();
        places.sort_by(|a, b| a[0].total_cmp(&b[0]));
        places
    }

    /// Why these numbers cannot be shown over the graph of the motion as it is.
    pub fn why_not_over(&self, session: &Session) -> Option<String> {
        let (quantity, unit) = on_graph(session);
        if self.across.unit == "s" && self.up.unit == unit {
            return None;
        }
        // The graph may show another unit than the one that the numbers have to be in.
        let units = notation::now().units;
        let is_as_shown = units.turn("s").is_none() && units.turn(&unit).is_none();
        let as_there = if is_as_shown {
            ", as on that graph"
        } else {
            ""
        };
        Some(format!(
            "To see your data over the graph of the motion too, put a time in s along the bottom \
             and something in {unit} up the side{as_there} ({}). The unit stands behind \
             the name of a column, as in Time (s).",
            quantity.name()
        ))
    }
}

/// What the graph of the motion shows now, with its unit as it is printed.
pub fn on_graph(session: &Session) -> (Quantity, String) {
    let (kind, way): (Kind, Way) = (session.kind(), session.way());
    let quantity = quantity(kind, way);
    (
        quantity,
        tidy_unit(&quantity.unit(&session.analysis().unit)),
    )
}

/// The places of the two columns: those chosen, or else the first ones that are no ±.
fn columns(saved: &Saved, sheet: &Sheet) -> Result<[usize; 2], String> {
    let is_free = |column: &Column| has_numbers(column) && !column.heading.is_half;
    let places = 0..sheet.columns.len();
    let free: Vec<usize> = places.filter(|k| is_free(&sheet.columns[*k])).collect();
    let first_but = |other: Option<usize>| free.iter().copied().find(|k| Some(*k) != other);
    let across = saved.across.or_else(|| first_but(saved.up));
    let up = saved.up.or_else(|| first_but(across));
    let (Some(across), Some(up)) = (across, up) else {
        return Err(
            "A graph needs two columns of numbers, one for each axis. Put a tab, a semicolon or \
             a space between them."
                .into(),
        );
    };
    let is_there = |k: usize| sheet.columns.get(k).is_some_and(has_numbers);
    if !(is_there(across) && is_there(up)) {
        return Err("A column that you chose has no numbers now. Choose another one.".into());
    }
    Ok([across, up])
}

/// The column with the ± of this one.
fn half_of(sheet: &Sheet, of: usize, half: Half) -> Option<usize> {
    let found = match half {
        Half::None => None,
        Half::In(place) => Some(place),
        Half::ByName => {
            let mut places = 0..sheet.columns.len();
            places.find(|k| sheet.columns[*k].heading.is_half && belongs_to(sheet, *k) == Some(of))
        }
    };
    found.filter(|k| sheet.columns.get(*k).is_some_and(has_numbers))
}

/// Which column a ± is of: the one that it names, as in `± y`, or else the last one before it.
fn belongs_to(sheet: &Sheet, half: usize) -> Option<usize> {
    let words = |name: &str| -> Vec<String> {
        let name = name.to_lowercase().replace('±', " ");
        name.split_whitespace().map(Into::into).collect()
    };
    let all = words(&sheet.columns[half].heading.name);
    let columns = sheet.columns.iter().enumerate();
    let others = columns.filter(|(_, column)| !column.heading.is_half);
    let is_named = |column: &Column| {
        let name = words(&column.heading.name);
        !name.is_empty() && name.iter().all(|word| all.contains(word))
    };
    let named = others.clone().filter(|(_, column)| is_named(column));
    // The longest, as `Length error` is not that of `L`.
    let named = named.max_by_key(|(_, column)| column.heading.name.len());
    let before = others.take_while(|(k, _)| *k < half).last();
    named.or(before).map(|(k, _)| k)
}

/// Why a ± in per cent of the numbers cannot be used.
fn share(sheet: &Sheet, names: &[String], of: usize, half: usize) -> Option<String> {
    let is_share = |k: usize| sheet.columns[k].heading.is_share;
    (is_share(half) && !is_share(of)).then(|| {
        format!(
            "The ± in “{}” seems to be a part of each value, such as per cent. So it is not \
             used. Work it out in the unit of “{}”.",
            names[half], names[of]
        )
    })
}

/// Why a ± in another unit than its numbers cannot be used.
fn other_unit(sheet: &Sheet, names: &[String], of: usize, half: usize) -> Option<String> {
    let [unit, other] = [of, half].map(|k| tidy_unit(&sheet.columns[k].heading.unit));
    if unit == other || other.is_empty() {
        return None;
    }
    let unit = match &*unit {
        "" => "have no unit".into(),
        unit => format!("are in {unit}"),
    };
    Some(format!(
        "The ± in “{}” is in {other}, but the numbers of “{}” {unit}. So it is not used. Give \
         both the same unit.",
        names[half], names[of]
    ))
}

/// Say so for the first few, and count the others.
const MOST_SAID: usize = 5;

fn problems(sheet: &Sheet, columns: [usize; 2]) -> Vec<String> {
    let of_axes = sheet.problems.iter();
    // A row that does not fit is told once.
    let is_first =
        |p: &&sheet::Problem| !matches!(p.fault, Fault::Misfit { .. }) || p.column == columns[0];
    let of_axes = of_axes.filter(|p| columns.contains(&p.column));
    let of_axes: Vec<_> = of_axes.filter(is_first).collect();
    let told = of_axes.iter().take(MOST_SAID).map(|p| sheet.told(p));
    let mut told: Vec<String> = told.collect();
    match of_axes.len().saturating_sub(MOST_SAID) {
        0 => {}
        1 => told.push("One more cell is like that.".into()),
        more => told.push(format!("{more} more cells are like that.")),
    }
    told
}

/// What the fit does with points whose ± is missing, or far smaller than the others.
fn without_half(name: &str, rows: &[usize], halves: &[Option<f64>]) -> Option<String> {
    let mut known: Vec<f64> = halves.iter().copied().flatten().collect();
    if known.is_empty() {
        return Some(format!("There is no ± above 0 in “{name}”."));
    }
    known.sort_by(f64::total_cmp);
    let usual = known[known.len() / 2];
    // As the fit in the core does.
    let is_odd = |half: &Option<f64>| half.is_none_or(|half| half < 0.1 * usual);
    let odd = rows.iter().zip(halves).filter(|(_, half)| is_odd(half));
    let odd: Vec<usize> = odd.map(|(row, _)| *row).collect();
    (!odd.is_empty()).then(|| {
        format!(
            "{}: “{name}” has no ± above 0 there, or a far smaller one than elsewhere. A fit \
             takes the usual one for them.",
            in_rows(&odd)
        )
    })
}

/// Such as `Rows 4, 5, 7 and 12 more`.
pub fn in_rows(rows: &[usize]) -> String {
    let first = rows.iter().take(MOST_SAID).map(usize::to_string);
    let first = first.collect::<Vec<_>>().join(", ");
    match rows.len().saturating_sub(MOST_SAID) {
        0 if rows.len() == 1 => format!("Row {first}"),
        0 => format!("Rows {first}"),
        more => format!("Rows {first} and {more} more"),
    }
}

/// Everything that follows from what the project keeps.
#[derive(Clone, Debug)]
pub struct Shown {
    pub saved: Saved,
    pub text: String,
    /// Nothing if there is no text.
    pub sheet: Option<Result<Sheet, String>>,
    pub view: Option<Result<View, String>>,
}

impl Shown {
    pub fn of(saved: Saved) -> Self {
        let text = saved.text();
        let sheet = (!text.trim().is_empty())
            .then(|| sheet::read(&text, saved.decimal()).map_err(|why| why.to_string()));
        let view = sheet.as_ref().and_then(|sheet| sheet.as_ref().ok());
        let view = view.map(|sheet| View::of(&saved, sheet));
        Self {
            saved,
            text,
            sheet,
            view,
        }
    }
}
