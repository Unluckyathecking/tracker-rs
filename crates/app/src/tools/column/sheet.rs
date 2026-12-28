//! What the formulas may use, which of them can be worked out, and in what order.

use super::model::{Calculated, KEY, Refused, is_same, word};
use crate::model::{Session, tidy_unit};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::expr::{Expr, ExprError, can_be_name, unknown_names};
use tracker_core::table::Column;

/// What a name in a formula stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Time,
    Frame,
    VideoTime,
    Of(Quantity),
    /// One of [`Sheet::others`].
    Other(usize),
    /// A calculated column, by its place.
    Calculated(usize),
}

/// In the order in which an error lists them.
const MEASURED: [(&str, Source); 12] = [
    ("t", Source::Time),
    ("x", Source::Of(Quantity::X)),
    ("y", Source::Of(Quantity::Y)),
    ("vx", Source::Of(Quantity::Vx)),
    ("vy", Source::Of(Quantity::Vy)),
    ("v", Source::Of(Quantity::Speed)),
    ("ax", Source::Of(Quantity::Ax)),
    ("ay", Source::Of(Quantity::Ay)),
    ("a", Source::Of(Quantity::Acceleration)),
    ("speed", Source::Of(Quantity::Speed)),
    ("Frame", Source::Frame),
    ("Video_time", Source::VideoTime),
];

/// Other headings of the table, which cannot be used in a formula.
const HEADINGS: [&str; 7] = [
    Analysis::TIME,
    "Placed_by_hand",
    "Own_click_error_assumed",
    "Left_out",
    "Check_this_place",
    "Notes",
    "My_note",
];

/// Whether the table has something of this name whatever the project is.
pub fn is_taken(name: &str) -> bool {
    let quantities = Quantity::ALL.map(|quantity| word(quantity.name()));
    let mut all = MEASURED.iter().map(|(known, _)| *known).chain(HEADINGS);
    all.any(|known| is_same(known, name)) || quantities.iter().any(|q| is_same(q, name))
}

/// A formula that can be worked out.
#[derive(Debug)]
pub struct Ready {
    pub expr: Expr,
    /// Those of the names that it uses, by their places in [`Sheet::names`].
    pub uses: Vec<usize>,
}

pub struct Sheet {
    pub names: Vec<(String, Source)>,
    /// The columns of the other tools.
    pub others: Vec<Column>,
    /// For each calculated column, what to work out or why that cannot be done.
    pub ready: Vec<Result<Ready, Refused>>,
    /// Those that are ready, each after all that it uses.
    pub order: Vec<usize>,
}

impl Sheet {
    pub fn new(session: &Session, all: &[Calculated]) -> Self {
        // Not from the session, which still has those from before the last change.
        let tools = crate::tools::all().into_iter();
        let others: Vec<Column> = tools
            .filter(|tool| tool.key() != KEY)
            .flat_map(|tool| tool.columns(session))
            .collect();
        let (measured, extra) = MEASURED.split_at(9);
        let own = |(name, source): &(&str, Source)| ((*name).to_owned(), *source);
        let mut names: Vec<(String, Source)> = measured.iter().map(own).collect();
        let calculated = all.iter().enumerate();
        names.extend(calculated.map(|(k, column)| (column.word(), Source::Calculated(k))));
        names.extend(extra.iter().map(own));
        for (k, column) in others.iter().enumerate() {
            let name = word(&column.name);
            let is_new = !names.iter().any(|(known, _)| is_same(known, &name));
            if column.has_numbers() && is_new && can_be_name(&name) {
                names.push((name, Source::Other(k)));
            }
        }
        let mut sheet = Self {
            ready: Vec::new(),
            order: Vec::new(),
            names,
            others,
        };
        let unit = session.project().calibration.unit();
        sheet.ready = all.iter().map(|column| sheet.read(column, unit)).collect();
        sheet.refuse_circles(all);
        sheet.put_in_order(all);
        sheet
    }

    /// Every name with the unit that it has in a formula, which is not always that of the
    /// table on show.
    pub fn own_units(&self, session: &Session, all: &[Calculated]) -> String {
        let length = session.project().calibration.unit();
        let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
        for (name, source) in &self.names {
            let unit = match *source {
                Source::Time | Source::VideoTime => "s".into(),
                Source::Frame => String::new(),
                Source::Of(quantity) => quantity.unit(length),
                Source::Other(k) => self.others[k].unit.clone(),
                Source::Calculated(k) => all[k].unit.clone(),
            };
            let unit = tidy_unit(&unit);
            match groups.iter_mut().find(|(known, _)| *known == unit) {
                Some((_, names)) => names.push(name),
                None => groups.push((unit, vec![name])),
            }
        }
        let told = groups.iter().map(|(unit, names)| {
            let names = names.join(", ");
            match unit.as_str() {
                "" => format!("{names} without a unit"),
                unit => format!("{names} in {}", unit.replace(' ', "\u{a0}")),
            }
        });
        let told: Vec<String> = told.collect();
        format!(
            "In a formula, whatever the table shows: {}.",
            told.join("; ")
        )
    }

    fn read(&self, column: &Calculated, unit: &str) -> Result<Ready, Refused> {
        let is_other = |other: &&Column| is_same(&word(&other.name), &column.word());
        if let Some(other) = self.others.iter().find(is_other) {
            let why = format!(
                "Another tool has a column called {}. Give this one another name.",
                other.name
            );
            return Err(why.into());
        }
        let names: Vec<&str> = self.names.iter().map(|(name, _)| name.as_str()).collect();
        let expr = Expr::parse(&column.formula, &names).map_err(|error| {
            // An error lists what can be used, and its own name cannot.
            let own = column.word();
            let others: Vec<&str> = names.iter().copied().filter(|n| *n != own).collect();
            let error = Expr::parse(&column.formula, &others).err().unwrap_or(error);
            explained(&error, &column.formula, &others)
        })?;
        let uses: Vec<usize> = (0..names.len()).filter(|&k| expr.uses(k)).collect();
        let is_length = |&k: &usize| matches!(self.names[k].1, Source::Of(_) | Source::Other(_));
        if uses.iter().any(is_length) && column.lengths_in != unit {
            let short = |unit: &str| unit.chars().take(20).collect::<String>();
            let why = format!(
                "This formula was written for lengths in {}, and they are in {} now. Press Change, make the formula and its unit right for that, and save it again.",
                short(&column.lengths_in),
                short(unit)
            );
            return Err(why.into());
        }
        Ok(Ready { expr, uses })
    }

    /// The calculated columns that one uses itself.
    fn next(&self, place: usize) -> Vec<usize> {
        let uses = self.ready[place].iter().flat_map(|ready| &ready.uses);
        let calculated = uses.filter_map(|&k| match self.names[k].1 {
            Source::Calculated(next) => Some(next),
            _ => None,
        });
        calculated.collect()
    }

    /// The way from a column back to itself, if there is one.
    fn circle(&self, start: usize) -> Option<Vec<usize>> {
        let mut seen = vec![false; self.ready.len()];
        let mut ways = vec![vec![start]];
        while let Some(way) = ways.pop() {
            for next in self.next(*way.last()?) {
                if next == start {
                    return Some(way);
                }
                if !std::mem::replace(&mut seen[next], true) {
                    ways.push([&way[..], &[next]].concat());
                }
            }
        }
        None
    }

    fn refuse_circles(&mut self, all: &[Calculated]) {
        let circles: Vec<_> = (0..all.len()).map(|k| self.circle(k)).collect();
        for (k, circle) in circles.into_iter().enumerate() {
            let Some(way) = circle else { continue };
            let name = &all[k].name;
            let why = if way.len() == 1 {
                format!("The formula of {name} uses {name} itself, so it can never be worked out.")
            } else {
                let rest = way[1..].iter().chain([&k]).map(|&k| all[k].name.as_str());
                let rest = rest.collect::<Vec<_>>().join(", which uses ");
                format!("These go round in a circle: {name} uses {rest}. Change one of them.")
            };
            self.ready[k] = Err(why.into());
        }
    }

    /// There are no circles any more, so each round finds one until all that are left use
    /// something that cannot be worked out.
    fn put_in_order(&mut self, all: &[Calculated]) {
        let is_next = |sheet: &Self, k: usize| {
            let has = |k: &usize| sheet.order.contains(k);
            sheet.ready[k].is_ok() && !has(&k) && sheet.next(k).iter().all(has)
        };
        while let Some(next) = (0..all.len()).find(|&k| is_next(self, k)) {
            self.order.push(next);
        }
        for k in 0..all.len() {
            if self.ready[k].is_err() || self.order.contains(&k) {
                continue;
            }
            let missing = self.next(k).into_iter().find(|k| !self.order.contains(k));
            let name = missing.map_or("", |k| &all[k].name);
            let why = format!("This uses {name}, which cannot be worked out. Mend {name} first.");
            self.ready[k] = Err(why.into());
        }
    }
}

/// What is wrong and where, with what to do about a letter such as `m`.
fn explained(error: &ExprError, formula: &str, names: &[&str]) -> Refused {
    let rest: String = formula.chars().skip(error.at).collect();
    let place = match rest.trim() {
        "" if formula.trim().is_empty() => String::new(),
        "" => " Look at the end of the formula.".into(),
        rest => {
            let shown: String = rest.chars().take(12).collect();
            let more = if rest.chars().nth(12).is_some() {
                "…"
            } else {
                ""
            };
            let number = error.at + 1;
            format!(" Look at character {number}, where it says \"{shown}{more}\".")
        }
    };
    let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
    let name = &rest[..end.unwrap_or(rest.len())];
    let unknown = unknown_names(formula, names).unwrap_or_default();
    let is_number = unknown.iter().any(|n| n == name) && name.chars().nth(30).is_none();
    let help = if is_number {
        format!(
            " If {name} is a number that stays the same, such as a mass, first add a column called {name} with that number as its formula."
        )
    } else {
        String::new()
    };
    Refused {
        why: format!("{}{place}{help}", error.message),
        at: Some(error.at),
    }
}
