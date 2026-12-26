//! Work out the columns, with what the errors of the measured ones do to them.
//!
//! At each point an error is a push: something that is off, and how far one standard error
//! of it moves each value that it touches. A column that uses others adds up what each push
//! does to them, so errors that are shared cancel or grow as they really do:
//!
//! - The scale moves every length, speed and acceleration by the same fraction.
//! - `v` and `a` are worked out from their parts along x and y, so they move with those.
//! - A place, a speed and an acceleration along one axis come from the same marks, but how
//!   their errors go together is not known. Their pushes are added as if they all went the
//!   same way, which is the most that they can do. So are those of the other tools.
//! - Errors along x and along y are separate, as [`Quantity::Speed`] takes them to be. With
//!   a rectangle or marks along a ruler as the scale they need not be, and nothing here can
//!   split them. Then everything is added as if it went the same way.
//!
//! All this holds only while the formula is nearly straight over the size of the errors.
//! That is tried by really pushing, one at a time and in pairs. Where it is not straight,
//! as for `v^2` near rest, the uncertainty is said to be not known.

use super::model::{Calculated, Columns};
use super::sheet::{Sheet, Source};
use crate::model::Session;
use tracker_core::analysis::{Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::table::{Column, Value};

/// From a standard error to half of a 95 % interval, as in [`Value::measured`].
const TO_HALF: f64 = 1.96;

/// How much of ± the bend of a formula may be before ± means nothing.
const STRAIGHT: f64 = 0.5;

/// Rounding errors of sums that should come to nothing, as a part of what is added up.
const ROUNDING: f64 = 1e-9;
const EXACT: f64 = 1e-13;

/// In characters of formula, for all points together. A fraction of a second.
const MOST_WORK: usize = 50_000_000;

pub const ABOUT: &str = "± is worked out from the ± of the columns in the formula. Errors that \
    they share at one point, such as that of the scale, are counted as shared. Where nobody \
    knows how errors go together, as for a place and a speed, ± is the widest that it can be. \
    Typed numbers, times and frames are taken as exact. What ± leaves out for the columns that \
    are used, it leaves out here too.";

/// What an error does together with others.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    Scale,
    AlongX,
    AlongY,
    /// Nothing is known.
    Any,
}

/// For one row.
struct Point {
    /// By the places in [`Sheet::names`].
    values: Vec<f64>,
    /// Whether the uncertainty of a value is not known.
    not_known: Vec<bool>,
    pushes: Vec<Push>,
}

struct Push {
    group: Group,
    /// What one standard error adds to each value.
    adds: Vec<f64>,
}

/// The size of the scale's error, if it is one fraction for everything and leaves the errors
/// along x and y separate.
fn shared_fraction(session: &Session) -> Option<f64> {
    let is_rectangle = matches!(
        session.project().calibration.scale,
        Some(Scale::Rectangle { .. })
    );
    let fraction = session.analysis().scale_error;
    (fraction.is_finite() && !is_rectangle).then_some(fraction)
}

impl Point {
    /// Only what `is_used` says is looked up.
    fn new(session: &Session, sheet: &Sheet, is_used: &[bool], at: usize) -> Self {
        let row = &session.analysis().rows[at];
        let count = sheet.names.len();
        let mut point = Self {
            values: vec![f64::NAN; count],
            not_known: vec![false; count],
            pushes: Vec::new(),
        };
        let fraction = shared_fraction(session);
        for (k, (_, source)) in sheet.names.iter().enumerate() {
            if !is_used[k] {
                continue;
            }
            match *source {
                Source::Time => point.values[k] = row.state.time,
                Source::VideoTime => point.values[k] = row.video_time,
                Source::Frame => point.values[k] = row.frame as f64,
                Source::Of(quantity) => point.measured(session, row, k, quantity, fraction),
                Source::Other(other) => {
                    if let Some(value) = sheet.others[other].value(at) {
                        point.values[k] = value.value();
                        match value.half() {
                            Some(half) => point.push(Group::Any, k, half / TO_HALF),
                            None => point.not_known[k] = true,
                        }
                    }
                }
                Source::Calculated(_) => {}
            }
        }
        point.join_shared(sheet);
        point
    }

    fn push(&mut self, group: Group, name: usize, by: f64) {
        if by != 0.0 {
            let mut adds = vec![0.0; self.values.len()];
            adds[name] = by;
            self.pushes.push(Push { group, adds });
        }
    }

    fn measured(
        &mut self,
        session: &Session,
        row: &Row,
        name: usize,
        quantity: Quantity,
        fraction: Option<f64>,
    ) {
        let Some(whole) = session.analysis().value(row, quantity) else {
            return;
        };
        self.values[name] = whole.value;
        let Some(fraction) = fraction else {
            self.push(Group::Any, name, whole.sigma);
            return;
        };
        let by_scale = whole.value * fraction;
        self.push(Group::Scale, name, by_scale);
        let own = (whole.sigma.powi(2) - by_scale.powi(2)).max(0.0).sqrt();
        let parts = match quantity {
            Quantity::Speed => row.state.velocity,
            Quantity::Acceleration => row.state.acceleration,
            Quantity::X | Quantity::Vx | Quantity::Ax => {
                self.push(Group::AlongX, name, own);
                return;
            }
            Quantity::Y | Quantity::Vy | Quantity::Ay => {
                self.push(Group::AlongY, name, own);
                return;
            }
        };
        match parts {
            Some(v) if whole.value > 0.0 => {
                self.push(Group::AlongX, name, v.x.value * v.x.sigma / whole.value);
                self.push(Group::AlongY, name, v.y.value * v.y.sigma / whole.value);
            }
            // It has no direction, so nobody can say along which axis its error is.
            _ => self.push(Group::Any, name, own),
        }
    }

    /// Make one push of those that have the same cause: the scale's, and the error of `vx`
    /// in `vx`, `v` and `speed`.
    fn join_shared(&mut self, sheet: &Sheet) {
        let kind = |push: &Push| {
            let name = push.adds.iter().position(|by| *by != 0.0);
            match (push.group, name.map(|k| sheet.names[k].1)) {
                (Group::Any, Some(Source::Of(q))) => Some((Group::Any, 3 + q as usize)),
                (Group::Any, _) | (_, None) => None,
                (Group::Scale, _) => Some((Group::Scale, 0)),
                (group, Some(Source::Of(Quantity::X | Quantity::Y))) => Some((group, 0)),
                (group, Some(Source::Of(Quantity::Vx | Quantity::Vy | Quantity::Speed))) => {
                    Some((group, 1))
                }
                (group, _) => Some((group, 2)),
            }
        };
        let mut joined: Vec<(Option<(Group, usize)>, Push)> = Vec::new();
        for push in std::mem::take(&mut self.pushes) {
            let kind = kind(&push);
            let same = joined
                .iter_mut()
                .find(|(k, _)| kind.is_some() && *k == kind);
            if let Some((_, first)) = same {
                for (all, by) in first.adds.iter_mut().zip(push.adds) {
                    *all += by;
                }
            } else {
                joined.push((kind, push));
            }
        }
        self.pushes = joined.into_iter().map(|(_, push)| push).collect();
    }

    /// Put the calculated columns in, each after those that it uses.
    fn work_out(&mut self, sheet: &Sheet, places: &[usize], may_try: bool) -> Vec<Option<Value>> {
        let mut found = vec![None; places.len()];
        let trials = if may_try { self.trials() } else { Vec::new() };
        let mut trials: Vec<(Trial, Vec<f64>)> = trials
            .into_iter()
            .map(|trial| (trial, self.pushed(trial)))
            .collect();
        for &k in &sheet.order {
            let (Ok(ready), name) = (&sheet.ready[k], places[k]) else {
                continue;
            };
            let value = ready.expr.eval(&self.values);
            self.values[name] = value;
            for (_, values) in &mut trials {
                values[name] = ready.expr.eval(values);
            }
            let slopes = ready.expr.slopes(&self.values);
            let mut size = value.abs();
            for &used in &ready.uses {
                size += (slopes[used] * self.values[used]).abs();
            }
            for push in &mut self.pushes {
                // An infinite slope does no harm to what is exact.
                let moved = ready.uses.iter().filter(|&&used| push.adds[used] != 0.0);
                push.adds[name] = moved.map(|&used| slopes[used] * push.adds[used]).sum();
            }
            let mut half = TO_HALF * self.error(name);
            if half <= EXACT * size {
                half = 0.0;
            }
            let has_errors = ready.uses.iter().any(|&used| {
                self.not_known[used] || self.pushes.iter().any(|push| push.adds[used] != 0.0)
            });
            let is_straight =
                || may_try && self.bend(name, &trials) <= STRAIGHT * half + ROUNDING * size;
            let from_unknown = ready.uses.iter().any(|&used| self.not_known[used]);
            self.not_known[name] = has_errors && (from_unknown || !is_straight());
            let value = Value::new(value, Some(half));
            found[k] = value.map(|value| match self.not_known[name] {
                true => value.not_known(),
                false => value,
            });
        }
        found
    }

    /// The standard error of a value.
    fn error(&self, name: usize) -> f64 {
        let sum = |group: Group| -> f64 {
            let pushes = self.pushes.iter().filter(|push| push.group == group);
            pushes.map(|push| push.adds[name].abs()).sum()
        };
        let separate = sum(Group::Scale)
            .hypot(sum(Group::AlongX))
            .hypot(sum(Group::AlongY));
        separate + sum(Group::Any)
    }

    fn trials(&self) -> Vec<Trial> {
        let count = self.pushes.len();
        let mut trials = Vec::with_capacity(trials_of(count));
        for a in 0..count {
            trials.extend([Trial::Up(a), Trial::Down(a)]);
        }
        for a in 0..count {
            trials.extend((a + 1..count).map(|b| Trial::Both(a, b)));
        }
        trials
    }

    /// The values if this were off by all of its ±.
    fn pushed(&self, trial: Trial) -> Vec<f64> {
        let by = |push: usize, name: usize| TO_HALF * self.pushes[push].adds[name];
        let values = self.values.iter().enumerate();
        let moved = values.map(|(name, value)| match trial {
            Trial::Up(a) => value + by(a, name),
            Trial::Down(a) => value - by(a, name),
            Trial::Both(a, b) => value + by(a, name) + by(b, name),
        });
        moved.collect()
    }

    /// How far a value is, at the most, from where a straight formula would put it.
    fn bend(&self, name: usize, trials: &[(Trial, Vec<f64>)]) -> f64 {
        let value = self.values[name];
        let up = |push: usize| trials[2 * push].1[name];
        let bends = trials.iter().map(|(trial, values)| {
            let now = values[name];
            match *trial {
                Trial::Up(a) => now - value - TO_HALF * self.pushes[a].adds[name],
                Trial::Down(a) => now - value + TO_HALF * self.pushes[a].adds[name],
                // Both are rarely off by so much at once.
                Trial::Both(a, b) => (now - up(a) - up(b) + value) / 2.0,
            }
        });
        // Not `max`, which would pass over a trial without a value.
        bends.fold(0.0, |most: f64, bend| match bend.abs() {
            bend if bend.is_finite() => most.max(bend),
            _ => f64::INFINITY,
        })
    }
}

/// Up and down for each push come first, in order.
#[derive(Clone, Copy)]
enum Trial {
    Up(usize),
    Down(usize),
    Both(usize, usize),
}

fn trials_of(pushes: usize) -> usize {
    2 * pushes + pushes * pushes.saturating_sub(1) / 2
}

/// The most pushes that any point can have.
fn pushes_of(session: &Session, sheet: &Sheet, is_used: &[bool]) -> usize {
    let used = sheet.names.iter().zip(is_used).filter(|(_, used)| **used);
    let count = |is: fn(&Source) -> bool| used.clone().filter(|((_, s), _)| is(s)).count();
    let measured = count(|source| matches!(source, Source::Of(_)));
    let others = count(|source| matches!(source, Source::Other(_)));
    let of_measured = match shared_fraction(session) {
        // The scale, and three things along each axis. `v` and `a` are along both.
        Some(_) if measured > 0 => (1 + 2 * measured).min(7),
        _ => measured,
    };
    of_measured + others
}

/// The names that the columns use, their own among them.
fn used(sheet: &Sheet) -> Vec<bool> {
    let mut is_used = vec![false; sheet.names.len()];
    let ready = sheet
        .order
        .iter()
        .filter_map(|&k| sheet.ready[k].as_ref().ok());
    for &name in ready.flat_map(|ready| &ready.uses) {
        is_used[name] = true;
    }
    is_used
}

pub fn columns(session: &Session) -> Vec<Column> {
    let all = Columns::of(session).unwrap_or_default().all;
    if all.is_empty() {
        return Vec::new();
    }
    let sheet = Sheet::new(session, &all);
    let place = |k: usize| {
        let mut names = sheet.names.iter();
        names.position(|(_, source)| *source == Source::Calculated(k))
    };
    let places: Vec<usize> = (0..all.len()).filter_map(place).collect();
    let is_used = used(&sheet);
    let rows = session.analysis().rows.len();
    let length: usize = all.iter().map(|column| column.formula.len()).sum();
    let trials = trials_of(pushes_of(session, &sheet, &is_used));
    // For all points or for none, or nobody could see why only some have ±.
    let may_try = rows * length * trials <= MOST_WORK;
    let mut values: Vec<Vec<Option<Value>>> = vec![Vec::with_capacity(rows); all.len()];
    for at in 0..rows {
        let mut point = Point::new(session, &sheet, &is_used, at);
        let found = point.work_out(&sheet, &places, may_try);
        for (column, value) in values.iter_mut().zip(found) {
            column.push(value);
        }
    }
    let is_free = |column: &Calculated| {
        // Two columns of one name would be taken for each other.
        !sheet.others.iter().any(|other| other.name == column.name)
    };
    let made = all.iter().zip(values).filter(|(column, _)| is_free(column));
    let made = made.map(|(column, values)| {
        let note = format!(
            "Calculated column: {} = {}, with lengths in {}. {ABOUT}",
            column.word(),
            column.formula,
            column.lengths_in
        );
        Column::numbers(&column.name, "", &column.unit, values).with_note(&note)
    });
    made.collect()
}
