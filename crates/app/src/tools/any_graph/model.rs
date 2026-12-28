//! Which columns are along the axes, the points that have a number in both, and the straight
//! line through them. All of it comes from [`Session::table`].

use crate::model::{Dot, Session, tidy_unit, told};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::fit::{Common, Neighbours, Pair, Straight, StraightDoubt, straight};
use tracker_core::geom::Measured;
use tracker_core::table::{Column, Decimal, Table, Value};

pub const KEY: &str = "any_graph";

/// What the project keeps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    /// The names of the columns. Before anything is chosen it is the path.
    pub across: Option<String>,
    pub up: Option<String>,
    /// Whether to draw a line of best fit.
    pub line: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Across,
    Up,
}

impl Saved {
    pub fn of(session: &Session) -> Result<Self, String> {
        session.part(KEY)
    }

    /// One step to undo.
    pub fn save(&self, session: &mut Session) -> Result<(), String> {
        session.set_part(KEY, "any graph", self)
    }

    pub fn name(&self, side: Side) -> &str {
        let (chosen, first) = match side {
            Side::Across => (&self.across, Quantity::X),
            Side::Up => (&self.up, Quantity::Y),
        };
        chosen.as_deref().unwrap_or(first.name())
    }

    pub fn choose(&mut self, side: Side, name: &str) {
        let chosen = match side {
            Side::Across => &mut self.across,
            Side::Up => &mut self.up,
        };
        *chosen = Some(name.into());
    }
}

/// One of the axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// In words, as on the main graph if that can have it.
    name: String,
    /// The symbol, or the name of a column that has none.
    pub symbol: String,
    /// As it is printed.
    pub unit: String,
    /// The numbers along the axis are in units of this power of ten, as nobody can read
    /// `0.0000012`.
    power: i32,
}

impl Axis {
    fn new(place: usize, column: &Column, largest: f64) -> Self {
        let name = quantity(place).map(Quantity::on_axis);
        Self {
            name: name.unwrap_or(&column.name).into(),
            symbol: column.label().into(),
            unit: tidy_unit(&column.unit),
            power: power(largest),
        }
    }

    /// Such as `Position up, y (m)`.
    pub fn label(&self) -> String {
        with_unit(&self.name, &self.unit_drawn())
    }

    /// Such as `y (m)`.
    pub fn short_label(&self) -> String {
        with_unit(&self.symbol, &self.unit_drawn())
    }

    /// Such as `10⁻⁶ J`.
    fn unit_drawn(&self) -> String {
        match self.power {
            0 => self.unit.clone(),
            power => tidy_unit(&format!("10^{power} {}", self.unit)),
        }
    }

    /// Where a number is along the axis.
    fn at(&self, value: f64) -> f64 {
        value / 10f64.powi(self.power)
    }

    /// Such as `y = 1.20 ± 0.01 m`.
    fn told(&self, value: Value) -> String {
        format!("{} = {}", self.symbol, in_words(value, &self.unit))
    }
}

/// None for numbers that are short as they are.
fn power(largest: f64) -> i32 {
    if largest == 0.0 || (1e-2..1e5).contains(&largest) {
        return 0;
    }
    let power = 3 * (largest.log10() / 3.0).floor() as i32;
    // Beyond this the power itself is no number any more.
    power.clamp(-300, 300)
}

fn with_unit(name: &str, unit: &str) -> String {
    match unit {
        "" => name.into(),
        unit => format!("{name} ({unit})"),
    }
}

/// A number with its ±, with a true minus sign.
fn in_words(value: Value, unit: &str) -> String {
    if let Some(half) = value.half() {
        return told(Measured::new(value.value(), half / 1.96), unit);
    }
    let text = value.with_unit(Decimal::Point, unit);
    match text.strip_prefix('-') {
        Some(rest) => format!("−{rest}"),
        None => text,
    }
}

/// A frame with a number in both columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Where it is on the graph. In place of the time it has the number along the bottom.
    pub dot: Dot,
    /// Half of its ± along the axes, if it has one.
    pub halves: [Option<f64>; 2],
    time: f64,
    /// Which side of the marked bounces it is on.
    part: usize,
    pub across: Value,
    pub up: Value,
}

/// What the line of best fit is and says.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its two ends, as far as the points reach.
    pub ends: [[f64; 2]; 2],
    pub gradient: String,
    pub intercept: String,
    /// What to know before trusting it, the warnings first.
    pub notes: Vec<(String, bool)>,
}

/// The graph as it is on show.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub across: Axis,
    pub up: Axis,
    pub points: Vec<Point>,
    pub line: Option<Result<Line, String>>,
    /// What the tools say about the columns on show.
    pub notes: Vec<String>,
}

impl View {
    /// The point of a frame in words.
    pub fn told(&self, frame: usize) -> Option<String> {
        let point = self.points.iter().find(|point| point.dot.frame == frame)?;
        let [across, up] = [self.across.told(point.across), self.up.told(point.up)];
        // A number must not be parted from its unit.
        let [across, up] = [across, up].map(|text| text.replace(' ', "\u{a0}"));
        Some(format!("{across}, {up}"))
    }

    pub fn to_check(&self) -> usize {
        self.points.iter().filter(|p| p.dot.to_check).count()
    }
}

/// What a view is worked out from.
#[derive(Debug, PartialEq)]
struct Basis {
    revision: u64,
    object: u32,
    /// These can change by themselves, when a tool has finished some work.
    of_tools: Vec<Column>,
}

/// The last graph, until something that it depends on changes.
#[derive(Debug, Default)]
pub struct Kept(Option<(Basis, Rc<Shown>)>);

#[derive(Debug)]
pub struct Shown {
    /// The names of all columns that can be chosen.
    pub choices: Vec<String>,
    /// Or why there is none, such as that a column is gone.
    pub graph: Result<View, String>,
}

impl Kept {
    pub fn show(&mut self, session: &Session, saved: &Saved) -> Rc<Shown> {
        let (revision, object) = (session.revision(), session.chosen_object().number);
        if let Some((of, shown)) = &self.0
            && (of.revision, of.object) == (revision, object)
            && of.of_tools == session.tool_columns()
        {
            return shown.clone();
        }
        let shown = Rc::new(show(session.analysis(), &session.table(), saved));
        let of = Basis {
            revision,
            object,
            of_tools: session.tool_columns().to_vec(),
        };
        self.0 = Some((of, shown.clone()));
        shown
    }
}

fn show(analysis: &Analysis, table: &Table, saved: &Saved) -> Shown {
    // Estimates are no measurements, and here they would look like some.
    let can_be_chosen = |column: &Column| column.has_numbers() && !column.is_estimate;
    let columns = table.columns().iter().enumerate();
    let columns: Vec<_> = columns.filter(|(_, c)| can_be_chosen(c)).collect();
    let choices: Vec<String> = columns.iter().map(|(_, c)| c.name.clone()).collect();
    let find = |side| {
        let name = saved.name(side);
        let found = columns.iter().find(|(_, column)| column.name == name);
        found.copied().ok_or_else(|| gone(name))
    };
    let graph = || {
        let (across, up) = (find(Side::Across)?, find(Side::Up)?);
        let columns = Columns {
            analysis,
            across,
            up,
        };
        Ok(columns.view(table, saved.line))
    };
    Shown {
        graph: graph(),
        choices,
    }
}

/// The name may be from a file, and as long as anything.
fn gone(name: &str) -> String {
    const LONGEST: usize = 40;
    let mut short: String = name.chars().take(LONGEST).collect();
    if short.len() < name.len() {
        short.push('…');
    }
    format!("There is no column called “{short}” now. Choose another one, or bring it back.")
}

/// The two columns, with their places in the table.
struct Columns<'a> {
    analysis: &'a Analysis,
    across: (usize, &'a Column),
    up: (usize, &'a Column),
}

impl Columns<'_> {
    fn view(&self, table: &Table, has_line: bool) -> View {
        let axis = |(place, column): (usize, &Column)| {
            let values = (0..table.rows()).filter_map(|row| column.value(row));
            let largest = values.map(|value| value.value().abs()).fold(0.0, f64::max);
            Axis::new(place, column, largest)
        };
        let (across, up) = (axis(self.across), axis(self.up));
        let points = self.points(table, &across, &up);
        let line = has_line.then(|| self.line(&points, &across, &up));
        // Those on speeds are about lines from a spreadsheet, which don't allow for that.
        let of_tools = [self.across, self.up]
            .into_iter()
            .filter(|(place, column)| quantity(*place).is_none() && !column.note.is_empty());
        let mut notes: Vec<String> = of_tools.map(|(_, column)| column.note.clone()).collect();
        notes.dedup();
        View {
            across,
            up,
            points,
            line,
            notes,
        }
    }

    fn points(&self, table: &Table, on_x: &Axis, on_y: &Axis) -> Vec<Point> {
        let rows = &self.analysis.rows;
        let point = |line: usize| {
            if table.is_left_out(line) {
                return None;
            }
            let (across, up) = (self.across.1.value(line)?, self.up.1.value(line)?);
            let frame = table.columns()[0].value(line)?.value() as usize;
            let row = &rows[rows.binary_search_by_key(&frame, |row| row.frame).ok()?];
            Some(Point {
                dot: Dot {
                    frame,
                    time: on_x.at(across.value()),
                    value: on_y.at(up.value()),
                    sigma: on_y.at(up.half().unwrap_or(0.0) / 1.96),
                    by_hand: row.by_hand,
                    to_check: row.to_check,
                },
                halves: [
                    across.half().map(|h| on_x.at(h)),
                    up.half().map(|h| on_y.at(h)),
                ],
                time: row.state.time,
                part: row.part,
                across,
                up,
            })
        };
        (0..table.rows()).filter_map(point).collect()
    }

    fn line(&self, points: &[Point], across: &Axis, up: &Axis) -> Result<Line, String> {
        let pair = |point: &Point| Pair {
            time: point.time,
            x: measured(point.across),
            y: measured(point.up),
        };
        let pairs: Vec<Pair> = points.iter().map(pair).collect();
        let common = [
            self.common(self.across.0, pairs.iter().map(|p| p.x)),
            self.common(self.up.0, pairs.iter().map(|p| p.y)),
        ];
        let found = straight(&pairs, common, self.neighbours(points));
        let found = found.map_err(|why| why.to_string())?;
        let is_unknown = points
            .iter()
            .any(|p| p.across.is_not_known() || p.up.is_not_known());
        let is_known = !is_unknown && !found.doubts.contains(&StraightDoubt::Misses);
        let told = |number: Measured, unit: &str| {
            let value = Value::measured(number).ok_or("The numbers are too large for a line.")?;
            let value = if is_known { value } else { value.not_known() };
            Ok::<_, String>(in_words(value, unit))
        };
        let mut notes: Vec<_> = found.doubts.iter().map(|d| (d.to_string(), true)).collect();
        if points.windows(2).any(|w| w[0].part != w[1].part) {
            notes.insert(0, (BOUNCE.into(), true));
        }
        if is_unknown {
            let why = "The ± of some points is not known, so that of the line is not either.";
            notes.push((why.into(), true));
        }
        let mut about = about(points, across, up);
        if is_known {
            about.push_str(HOLDS);
        }
        notes.push((about, false));
        Ok(Line {
            ends: ends(&found, points).map(|[x, y]| [across.at(x), up.at(y)]),
            gradient: told(found.gradient, &unit_of_gradient(&up.unit, &across.unit))?,
            intercept: told(found.intercept, &up.unit)?,
            notes,
        })
    }

    /// What the errors of all points in a column have in common.
    fn common(&self, place: usize, values: impl Iterator<Item = Measured>) -> Common {
        if place <= Analysis::TIME_COLUMN {
            return Common::default();
        }
        // What a tool worked out may have shared errors that only the tool knows.
        let at_most = Common::at_most(values);
        let Some(quantity) = quantity(place) else {
            return at_most;
        };
        let scale = self.analysis.scale_error * f64::from(quantity.lengths());
        let is_place = matches!(quantity, Quantity::X | Quantity::Y);
        Common {
            // The click at zero, and the one that the object was followed from.
            shift: if is_place { at_most.shift } else { 0.0 },
            ..if scale.is_finite() {
                Common {
                    scale,
                    ..Common::default()
                }
            } else {
                at_most
            }
        }
    }

    /// Only places that were each clicked have nothing to do with the next one. Speeds share
    /// some places with their neighbours, and nobody knows what a tool has made of them.
    fn neighbours(&self, points: &[Point]) -> Neighbours {
        let is_plain = |place| {
            place <= Analysis::TIME_COLUMN
                || matches!(quantity(place), Some(Quantity::X | Quantity::Y))
        };
        let by_hand = points.iter().all(|point| point.dot.by_hand);
        match by_hand && is_plain(self.across.0) && is_plain(self.up.0) {
            true => Neighbours::Separate,
            false => Neighbours::Linked,
        }
    }
}

fn quantity(place: usize) -> Option<Quantity> {
    Quantity::ALL.into_iter().find(|q| q.column() == place)
}

fn measured(value: Value) -> Measured {
    Measured::new(value.value(), value.half().unwrap_or(0.0) / 1.96)
}

fn ends(line: &Straight, points: &[Point]) -> [[f64; 2]; 2] {
    let at = points.iter().map(|point| point.across.value());
    let from = at.clone().fold(f64::INFINITY, f64::min);
    let to = at.fold(f64::NEG_INFINITY, f64::max);
    [from, to].map(|x| [x, line.intercept.value + line.gradient.value * x])
}

const BOUNCE: &str = "A bounce is marked among these points, and the line goes through both sides \
     of it. That is only right if one line holds for both. To use one side, drag the ends of the \
     timeline.";

const HOLDS: &str = " The ± of its numbers is a 95 % interval, if the points really are on a \
     straight line and the errors of a point along the two axes have nothing to do with each \
     other.";

/// What the line is, and what it makes of the ± of the points.
fn about(points: &[Point], across: &Axis, up: &Axis) -> String {
    let has = |of: fn(&Point) -> Value| points.iter().any(|point| of(point).half().is_some());
    let from = match (has(|p| p.across), has(|p| p.up)) {
        (true, true) => "The line allows for the ± of the points along both axes.".into(),
        (false, true) => exact(&across.symbol),
        (true, false) => exact(&up.symbol),
        (false, false) => "The points have no ±, so any of the line is only from how far they lie \
             off it."
            .into(),
    };
    format!(
        "The intercept is {} where {} is 0. {from}",
        up.symbol, across.symbol
    )
}

fn exact(symbol: &str) -> String {
    format!("There is no ± for {symbol}, so the line takes it as exact.")
}

/// `m s⁻¹` over `s` is `m s⁻²`.
pub fn unit_of_gradient(up: &str, across: &str) -> String {
    if across.is_empty() {
        return up.into();
    }
    if up == across {
        return String::new();
    }
    let (Some(above), Some(below)) = (factors(up), factors(across)) else {
        return match up {
            "" => format!("1/({across})"),
            up => format!("({up})/({across})"),
        };
    };
    let mut all: Vec<(&str, i32)> = Vec::new();
    let below = below.into_iter().map(|(name, power)| (name, -power));
    for (name, power) in above.into_iter().chain(below) {
        match all.iter_mut().find(|(other, _)| *other == name) {
            Some((_, sum)) => *sum += power,
            None => all.push((name, power)),
        }
    }
    let written = all.iter().filter(|(_, power)| *power != 0);
    let written: Vec<String> = written.map(|(n, power)| format!("{n}^{power}")).collect();
    tidy_unit(&written.join(" "))
}

/// The units in one that is printed as `m s⁻²`, with their powers. None if a person has
/// typed something else.
fn factors(unit: &str) -> Option<Vec<(&str, i32)>> {
    const DIGITS: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
    let factor = |factor| {
        let factor: &str = factor;
        let end = factor.find(|c| c == '⁻' || DIGITS.contains(c));
        let (name, power) = factor.split_at(end.unwrap_or(factor.len()));
        if name.is_empty() || !name.chars().all(|c| c.is_alphabetic() || "°%".contains(c)) {
            return None;
        }
        if power.is_empty() {
            return Some((name, 1));
        }
        let plain = |c: char| match c {
            '⁻' => Some('-'),
            c => char::from_digit(DIGITS.chars().position(|d| d == c)? as u32, 10),
        };
        let power: Option<String> = power.chars().map(plain).collect();
        // No real unit has more, and sums of these cannot be too large.
        let power: i32 = power?.parse().ok()?;
        (power.abs() < 100).then_some((name, power))
    };
    unit.split_whitespace().map(factor).collect()
}
