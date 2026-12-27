//! From the numbers a fit found to what a graph says about them.

use super::{BestFit, FitValue, Graph, GraphError, points};
use crate::analysis::Analysis;
use crate::fit::{Fit, Model};
use crate::notation::{self, Turn, Units};
use crate::project::FitChoice;
use crate::table::{Column, Decimal, Table, superscript, unit_text};

impl Graph {
    /// A curve through the results, for [`Analysis::table`]. With it come notes on
    /// points that are off the curve, as from [`Analysis::fit_with_notes`].
    pub fn of_fit(
        analysis: &Analysis,
        choice: FitChoice,
        decimal: Decimal,
    ) -> Result<(Self, Vec<String>), GraphError> {
        let (fit, notes) = analysis.fit_with_notes(choice)?;
        let (x, y) = (Analysis::TIME_COLUMN, choice.quantity().column());
        let between = analysis.fitted_between(choice);
        let best_fit = BestFit::new(&fit, &analysis.table(), x, y, between, decimal)?;
        let graph = Self {
            title: String::new(),
            x,
            y,
            best_fit: Some(best_fit),
        };
        Ok((graph, notes))
    }

    /// How far each point lies from the curve, for [`Analysis::table_with_fit`]. The curve
    /// itself is a level line at zero. The title only asks what can be seen.
    pub fn of_left_over(table: &Table) -> Result<Self, GraphError> {
        let named = |name: &str| table.columns().iter().position(|c| c.name == name);
        let (x, y) = named(Analysis::TIME)
            .zip(named(Analysis::LEFT_OVER))
            .ok_or(GraphError::NoPoints)?;
        let mut graph = Self {
            title: Analysis::PATTERN.into(),
            x,
            y,
            best_fit: None,
        };
        let times = || points(table, &graph).map(|p| p.into_iter().map(|p| p.x.value()));
        let first = times()?.fold(f64::INFINITY, f64::min);
        let last = times()?.fold(f64::NEG_INFINITY, f64::max);
        graph.best_fit = Some(BestFit {
            curve: vec![(first, 0.0), (last, 0.0)],
            doubts: table.doubts().to_vec(),
            ..BestFit::default()
        });
        Ok(graph)
    }
}

impl Graph {
    /// The same for its table in these units, as from [`Table::in_units`].
    pub(in crate::export) fn in_units(mut self, table: &Table, units: Units) -> Self {
        let turn = |column: usize| table.columns().get(column).map(|c| units.turn(&c.unit));
        if let (Some(fit), Some(x), Some(y)) = (&mut self.best_fit, turn(self.x), turn(self.y)) {
            turn_all(&mut fit.curve, &x, &y);
            for value in &mut fit.values {
                *value = value.clone().in_units(units);
            }
        }
        self
    }
}

impl FitValue {
    pub(super) fn in_units(self, units: Units) -> Self {
        let turn = units.turn(&self.unit);
        Self {
            value: self.value.turned(&turn),
            unit: turn.unit,
            ..self
        }
    }
}

pub(super) fn turn_all(points: &mut [(f64, f64)], x: &Turn, y: &Turn) {
    for point in points {
        *point = (x.value(point.0), y.value(point.1));
    }
}

impl BestFit {
    /// The line, equation and values of a fit of column `y` against column `x`,
    /// in the units of those columns.
    ///
    /// A fit counts time from its first point. The equation takes that away from
    /// `t`, as in `y = x0 + v (t - 0.1 s)`, so it holds for the times on the
    /// graph. The line is drawn `between` two values of `x`, the first and last that
    /// were fitted, or across every row in use if that is not given.
    pub fn new(
        fit: &Fit,
        table: &Table,
        x: usize,
        y: usize,
        between: Option<(f64, f64)>,
        decimal: Decimal,
    ) -> Result<Self, GraphError> {
        let graph = Graph {
            x,
            y,
            ..Graph::default()
        };
        let (from, to) = between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let used = points(table, &graph)?
            .into_iter()
            .filter(|p| !p.left_out && (from..=to).contains(&p.x.value()));
        let (low, high) = used
            .map(|p| p.x.value())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
        if low > high {
            return Err(GraphError::NoPoints);
        }
        let (across, up) = (table.column(x)?, table.column(y)?);
        let time = time_from(called(across, fit.model), fit, high - low, across, decimal);
        let right = with_time(&fit.model.equation_for(up.symbol.trim()), &time);
        let parameters = fit.model.parameters_for(up.symbol.trim()).into_iter();
        let values = parameters.zip(&fit.parameters);
        let values = values.map(|((symbol, ups, acrosses), &found)| {
            Some(FitValue {
                symbol,
                unit: parameter_unit(&up.unit, &across.unit, ups, acrosses),
                value: fit.value(found)?,
            })
        });
        Ok(Self {
            equation: format!("{} = {right}", called(up, fit.model)),
            values: values
                .collect::<Option<_>>()
                .ok_or(GraphError::BrokenLine)?,
            curve: curve(fit, low, high),
            doubts: fit.doubts.clone(),
        })
    }
}

/// The symbol of a column, or its name if the symbol means something else in the
/// equation. In `v = x0 + v t`, `v` would be two different things.
fn called(column: &Column, model: Model) -> &str {
    let taken = model.parameters().iter().any(|p| p.0 == column.label());
    match column.name.trim() {
        name if taken && !name.is_empty() => name,
        _ => column.label(),
    }
}

/// Time since the first point, such as `(t - 0.1 s)`. What rounding takes away
/// is less than a millionth of the length of the graph.
fn time_from(name: &str, fit: &Fit, span: f64, across: &Column, decimal: Decimal) -> String {
    let plain = match name.contains(' ') {
        true => format!("({name})"),
        false => name.to_owned(),
    };
    let turn = notation::now().units.turn(&across.unit);
    let (start, span) = (turn.value(fit.start), turn.value(span));
    if start == 0.0 {
        return plain;
    }
    let span = span.max(1e-9 * start.abs());
    let places = (6 - span.log10().floor() as i32).max(0) as usize;
    let text = format!("{:.places$}", start.abs());
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "0" {
        return plain;
    }
    let sign = if start > 0.0 { '-' } else { '+' };
    let shift = format!("{} {}", decimal.write(text), unit_text(&turn.unit));
    format!("({name} {sign} {})", shift.trim_end())
}

/// Put `time` in place of each `t` that stands alone, unlike the one in `tau`.
fn with_time(equation: &str, time: &str) -> String {
    let mut text = String::new();
    let mut before = ' ';
    let mut letters = equation.chars().peekable();
    while let Some(letter) = letters.next() {
        let alone =
            !before.is_alphanumeric() && !letters.peek().is_some_and(|c| c.is_alphanumeric());
        match letter {
            't' if alone => text += time,
            _ => text.push(letter),
        }
        before = letter;
    }
    text
}

/// Points along the line, enough of them to follow every swing.
pub(super) fn curve(fit: &Fit, low: f64, high: f64) -> Vec<(f64, f64)> {
    let names = fit.model.parameters().iter().zip(&fit.parameters);
    let period = names.filter(|(p, _)| p.0 == "T").map(|(_, m)| m.value);
    let turns: f64 = period.map(|period| (high - low) / period.abs()).sum();
    let steps = (40.0 * turns).clamp(200.0, 5000.0) as u32;
    (0..=steps)
        .map(|i| low + (high - low) * f64::from(i) / f64::from(steps))
        .map(|time| (time, fit.at(time)))
        .collect()
}

/// How fast the curve changes at each of these places, or for an `order` of 2 how fast
/// that changes.
pub(super) fn changing(fit: &Fit, order: u8, curve: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else {
        return Vec::new();
    };
    // A curve that swings often has more places.
    let h = 0.2 * (last.0 - first.0) / curve.len() as f64;
    let at = |t: f64| {
        let (before, here, after) = (fit.at(t - h), fit.at(t), fit.at(t + h));
        match order {
            0 => here,
            1 => (after - before) / (2.0 * h),
            _ => (after - 2.0 * here + before) / (h * h),
        }
    };
    curve.iter().map(|&(t, _)| (t, at(t))).collect()
}

/// The unit of something that goes as powers of what is up the side and what is
/// along the bottom: `m/s` and `s`, to the powers 1 and -1, give `m s⁻²`.
fn parameter_unit(up: &str, across: &str, ups: i32, acrosses: i32) -> String {
    match (ups, acrosses) {
        // The only number without a size is the angle in a sine.
        (0, 0) => return "rad".into(),
        (1, 0) => return up.into(),
        (0, 1) => return across.into(),
        _ => {}
    }
    let raised = |unit: &str, power: i32| {
        let factors = factors(unit).into_iter();
        factors.map(move |(base, own)| (base, own * power))
    };
    let mut product: Vec<(String, i32)> = Vec::new();
    for (base, power) in raised(up, ups).chain(raised(across, acrosses)) {
        match product.iter_mut().find(|known| known.0 == base) {
            Some(known) => known.1 += power,
            None => product.push((base, power)),
        }
    }
    let written = product.into_iter().filter_map(|(base, power)| match power {
        0 => None,
        1 => Some(base),
        n => Some(base + &superscript(n)),
    });
    written.collect::<Vec<_>>().join(" ")
}

/// Parts of a unit and their powers. One that is not understood stays whole, in
/// brackets.
fn factors(unit: &str) -> Vec<(String, i32)> {
    let text = unit_text(unit);
    let factor = |factor: &str| {
        let base = factor.trim_end_matches(|c| "⁻⁰¹²³⁴⁵⁶⁷⁸⁹".contains(c));
        let raised = &factor[base.len()..];
        let power = match raised {
            "" => 1,
            _ => (-99..=99).find(|&n| superscript(n) == raised)?,
        };
        let known = |c: char| c.is_alphabetic() || matches!(c, '%' | '°');
        (!base.is_empty() && base.chars().all(known)).then(|| (base.to_owned(), power))
    };
    let parts: Option<Vec<_>> = text.split_whitespace().map(factor).collect();
    parts.unwrap_or_else(|| vec![(format!("({text})"), 1)])
}
