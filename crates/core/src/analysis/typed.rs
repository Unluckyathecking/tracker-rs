//! Curves that a person typed, through the points of a graph.

use super::{Analysis, FOLLOWED_LINK, Quantity, Row, UNLIKELY, notes};
use crate::custom::{Points, PointsFit};
use crate::expr::Powers;
use crate::fit::{Datum, Doubt, Model, Together};
use crate::geom::Measured;
use crate::kinematics::Vector;
use crate::project::{Axis, FitChoice};
use crate::table::Value;

impl Quantity {
    /// The position that a curve can go through run by run.
    fn axis(self) -> Option<Axis> {
        match self {
            Self::X => Some(Axis::X),
            Self::Y => Some(Axis::Y),
            _ => None,
        }
    }

    fn powers(self) -> Powers {
        let seconds = match self {
            Self::X | Self::Y => 0.0,
            Self::Vx | Self::Vy | Self::Speed => -1.0,
            Self::Ax | Self::Ay | Self::Acceleration => -2.0,
        };
        [f64::from(self.lengths()), seconds]
    }
}

impl Analysis {
    /// The points of a graph, for [`crate::custom::fit_points`]. `between` chooses some of
    /// them, by the times of the video as in [`FitChoice::between`].
    ///
    /// Positions come in runs, each with the error of its click. Speeds and accelerations
    /// have no such error, but share points with their neighbours.
    pub fn points(&self, quantity: Quantity, between: Option<(f64, f64)>) -> Points {
        let runs = self.runs_of(quantity, between);
        let axis = quantity.axis();
        let along = |v: Vector| axis.map_or(Measured::default(), |axis| pick(axis, v));
        let datum = |row: &Row| {
            let own = quantity.of(&row.state).unwrap_or_default();
            Datum {
                time: row.state.time,
                value: own.value,
                sigma: own.sigma,
            }
        };
        let drift = |row: &Row| match axis {
            Some(Axis::X) => row.smear.drift.x,
            Some(Axis::Y) => row.smear.drift.y,
            None => 0.0,
        };
        let together = runs.iter().map(|run| {
            let is_followed = run.iter().any(|row| row.run.is_some());
            let of_places = if is_followed { FOLLOWED_LINK } else { 0.0 };
            // Speeds are linked by the places they share, even if those were clicked.
            let by_sharing = axis.map_or(1.0 - 2.0 / (self.window as f64 + 1.0), |_| 0.0);
            Together {
                link: of_places.max(by_sharing),
                drift: run.iter().map(drift).collect(),
                is_stated: axis.is_none(),
            }
        });
        let is_zero = |row: &Row| axis.is_some() && self.zero.frame == Some(row.frame);
        let zero = runs.first().and_then(|run| run.iter().position(is_zero));

        let each = |of: &dyn Fn(&Row) -> f64| -> Vec<Vec<f64>> {
            runs.iter()
                .map(|run| run.iter().map(of).collect())
                .collect()
        };
        let mut shared = Vec::new();
        if axis.is_some() {
            if zero.is_none() {
                let scatter = along(self.zero.scatter).sigma;
                shared.push(each(&|row| if is_zero(row) { 0.0 } else { scatter }));
            }
            let click = |k: usize| move |row: &Row| along(self.zero.separate_clicks(row)[k]).sigma;
            shared.push(each(&click(1)));
            for run in &runs {
                let of_run = |row: &Row| row.run == run[0].run && row.run.is_some();
                let of_run = |row: &Row| if of_run(row) { click(0)(row) } else { 0.0 };
                shared.push(each(&of_run));
            }
        }
        let errors = |row: &Row| self.scale_errors(row, quantity, 1).unwrap_or_default();
        let scale: Vec<Vec<Vec<f64>>> = runs
            .iter()
            .map(|run| {
                let of = |row| errors(row).into_iter().map(|(_, error)| error).collect();
                run.iter().map(of).collect()
            })
            .collect();
        let sources = scale.iter().flatten().map(Vec::len).max().unwrap_or(0);
        for source in 0..sources {
            // A place that is lost when the marks move could be anywhere.
            let of = |errors: &Vec<f64>| errors.get(source).copied().unwrap_or(f64::NAN);
            let of_run = |run: &Vec<Vec<f64>>| run.iter().map(of).collect();
            shared.push(scale.iter().map(of_run).collect());
        }
        Points {
            together: together.collect(),
            zero,
            shared,
            is_separate: axis.is_some() && runs.iter().flatten().all(|row| row.by_hand),
            powers: quantity.powers(),
            runs: runs
                .iter()
                .map(|run| run.iter().map(datum).collect())
                .collect(),
        }
    }

    fn runs_of(&self, quantity: Quantity, between: Option<(f64, f64)>) -> Vec<Vec<Row>> {
        let choice = choice(quantity, between);
        if quantity.axis().is_some() {
            return self.runs(choice);
        }
        let part = self.part(choice);
        let is_in = |row: &&Row| {
            quantity.of(&row.state).is_some()
                && between.is_none_or(|times| row.is_within(times))
                && part.is_none_or(|part| row.part == part)
        };
        vec![self.rows.iter().filter(is_in).copied().collect()]
    }

    /// What to know of these points before trusting a curve through them, as
    /// [`Analysis::fit_with_notes`] says it of a ready-made one.
    pub fn notes_on_typed(
        &self,
        quantity: Quantity,
        between: Option<(f64, f64)>,
        found: &PointsFit,
    ) -> Vec<String> {
        let runs = self.runs_of(quantity, between);
        let click = |run: &[Row]| {
            let axis = quantity.axis();
            axis.map_or(0.0, |axis| pick(axis, run[0].click).sigma)
        };
        let told = |(run, offset): (&Vec<Row>, &Option<Measured>)| {
            let offset = (*offset)?;
            let clicks = click(run).hypot(click(&runs[0]));
            let far = offset.value.abs() > UNLIKELY * offset.sigma.hypot(clicks);
            let size = found.value(Measured::new(offset.value.abs(), offset.sigma))?;
            far.then(|| notes::off_the_curve(run, size, &self.unit))
        };
        let off = runs.iter().zip(&found.offsets).filter_map(told);
        let used = runs.iter().enumerate();
        let mut used = used.filter(|(k, run)| *k == 0 || run.len() > 1);
        let is_long = used.any(|(_, run)| run.iter().any(|row| row.smear.is_long));
        let streak = is_long.then(|| notes::STREAK.to_owned());
        let one_side = self.note_on_side(choice(quantity, between), &runs);
        one_side.into_iter().chain(streak).chain(off).collect()
    }
}

/// The same points for a ready-made curve. For a speed, only the times count.
fn choice(quantity: Quantity, between: Option<(f64, f64)>) -> FitChoice {
    FitChoice {
        axis: quantity.axis().unwrap_or(Axis::X),
        // Any will do.
        model: Model::Line,
        between,
    }
}

fn pick(axis: Axis, v: Vector) -> Measured {
    match axis {
        Axis::X => v.x,
        Axis::Y => v.y,
    }
}

impl PointsFit {
    /// A parameter ready to be shown, as [`Fit::value`](crate::fit::Fit::value) gives it: if
    /// the curve misses its points, the uncertainty is not known.
    pub fn value(&self, found: Measured) -> Option<Value> {
        let value = Value::measured(found)?;
        Some(if self.doubts.contains(&Doubt::Misses) {
            value.not_known()
        } else {
            value
        })
    }
}

/// A unit with any whole powers, such as `m^2/s` or `1/(m s)`. None for others.
pub fn unit_of(length: &str, powers: Powers) -> Option<String> {
    let whole = |power: f64| (power - power.round()).abs() < 1e-6 && power.abs() < 100.0;
    if !powers.into_iter().all(whole) {
        return None;
    }
    let part = |name: &str, power: f64| match power.abs().round() {
        1.0 => name.to_owned(),
        // A length such as `px` or `m` takes a power as it is, and `sea miles` does not.
        size if name.contains(' ') => format!("({name})^{size}"),
        size => format!("{name}^{size}"),
    };
    let named = [(length, powers[0]), ("s", powers[1])];
    let of = |sign: f64| -> Vec<String> {
        let parts = named
            .iter()
            .filter(|(_, power)| (sign * power).round() > 0.0);
        parts.map(|(name, power)| part(name, *power)).collect()
    };
    let (top, bottom) = (of(1.0).join(" "), of(-1.0));
    let top = if top.is_empty() && !bottom.is_empty() {
        "1".into()
    } else {
        top
    };
    Some(match &bottom[..] {
        [] => top,
        [one] => format!("{top}/{one}"),
        more => format!("{top}/({})", more.join(" ")),
    })
}
