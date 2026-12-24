//! From marks in a video to motion in real units.

mod doubt;
mod left_over;
mod marked;
mod notes;
mod repeats;
mod runs;
mod show;
mod table;
mod zero;

pub use left_over::LeftOver;
pub use show::{Quantity, unit};

use crate::calibration::{CalibrationError, Mapping};
use crate::fit::{Curve, Datum, Doubt, Fit, FitError, fit_runs_from};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{State, Vector};
use crate::project::{Axis, Checks, FitChoice, Mark, Project, TrackedObject};
use marked::Marked;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use zero::ZeroError;

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub frame: usize,
    /// Seconds from the start of the video, as the file tells it.
    pub video_time: f64,
    /// The time is in real seconds from [`Project::zero`]. The
    /// uncertainties are those that differ from point to point, which is what
    /// fitting needs. To show a value, take it from [`Analysis::value`].
    pub state: State,
    pub by_hand: bool,
    /// The error in pixels that its place, speed and acceleration take on trust, where
    /// too few places were clicked to judge it from their scatter. This is only the error of
    /// its own click. [`Analysis::value`] also holds the errors of the clicks that a place
    /// and its zero were followed from, which are always taken on trust.
    pub assumed: Option<f64>,
    /// Following may have got it wrong, and nobody has looked; see [`Project::to_check`].
    pub to_check: bool,
    /// It was so until the user found it right; see [`Project::checked`].
    pub checked: bool,
    /// Points with the same number share the error of one click.
    pub run: Option<u32>,
    /// That error. None for places that share it with no other.
    click: Vector,
}

/// A place that the user left out. It is shown, but nothing is worked out from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftOut {
    pub frame: usize,
    /// As in [`Row`].
    pub video_time: f64,
    /// As in [`Row::state`].
    pub time: f64,
    pub place: Point,
    pub by_hand: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// In order of time.
    pub rows: Vec<Row>,
    /// In order of time. They are in no fit and no other number.
    pub left_out: Vec<LeftOut>,
    /// Unit of length.
    pub unit: String,
    /// Things the user should know before trusting the numbers, the most serious first.
    pub notes: Vec<String>,
    /// How far out every length may be together, as a fraction, from placing the
    /// scale. Infinite when marks along a ruler set it, as then no one fraction will do.
    pub scale_error: f64,
    /// Used in its place then.
    marked: Marked,
    zero: ZeroError,
    /// The error of a click, in pixels of the video.
    click_error: f64,
    /// Of all the doubtful places in use.
    pub(crate) checks: Checks,
    /// One sentence on what no uncertainty here covers. Show it in sight beside any value
    /// that a scale changes, and not beside others, such as a period. Empty without a scale.
    pub not_covered: String,
}

impl Project {
    /// The motion of one of the project's objects.
    pub fn analyse(&self, object: &TrackedObject) -> Result<Analysis, CalibrationError> {
        let mapping = self.mapping()?;
        let used = runs::used(self, object, &mapping);
        let rows = runs::rows(self, object, &used.points, &mapping);
        Ok(Analysis {
            notes: notes::notes(self, object, &used, &rows),
            zero: ZeroError::new(self, object, &mapping, &rows),
            left_out: runs::left_out(self, object, &mapping),
            unit: self.calibration.unit().to_owned(),
            scale_error: self
                .calibration
                .scale_uncertainty()
                .unwrap_or(f64::INFINITY),
            checks: count(rows.iter(), object.checks()),
            marked: Marked::new(self, object)?,
            click_error: self.calibration.click_error(),
            not_covered: self.calibration.not_covered(),
            rows,
        })
    }
}

/// The doubtful places among these rows. The rest is as in `checks`.
fn count<'a>(rows: impl Iterator<Item = &'a Row>, checks: Checks) -> Checks {
    let none = Checks {
        left: 0,
        checked: 0,
        ..checks
    };
    rows.fold(none, |sum, row| Checks {
        left: sum.left + usize::from(row.to_check),
        checked: sum.checked + usize::from(row.checked),
        ..sum
    })
}

/// Standard errors that chance hardly ever reaches. For two clicks these are at least two
/// pixels, and ten at 1920 pixels across.
const UNLIKELY: f64 = 3.0;

/// An error in the picture, in real units.
fn place_error(mapping: &Mapping, at: Point, error: Cov2) -> Vector {
    let cov = mapping.covariance(at, error);
    Vector {
        x: Measured::new(0.0, cov.sigma_x()),
        y: Measured::new(0.0, cov.sigma_y()),
    }
}

/// The error of the click that a mark was followed from.
fn click_error(mapping: &Mapping, mark: &Mark) -> Vector {
    match mark.run {
        Some(_) => place_error(mapping, mark.pixel, Cov2::round(mapping.click_error())),
        None => Vector::default(),
    }
}

impl Analysis {
    /// A quantity with its whole uncertainty, including what its neighbours share:
    /// the click that its run was followed from, the mark that is zero, and the scale.
    pub fn value(&self, row: &Row, quantity: Quantity) -> Option<Measured> {
        let own = quantity.of(&row.state)?;
        let placed = match quantity {
            Quantity::X => self.placed(row, |v| v.x),
            Quantity::Y => self.placed(row, |v| v.y),
            _ => own,
        };
        let read = |moved: &Analysis| {
            // In order of time, so in order of frame.
            let at = moved.rows.binary_search_by_key(&row.frame, |r| r.frame);
            Some(quantity.of(&moved.rows[at.ok()?].state)?.value)
        };
        Some(self.with_scale(placed, 1, &self.marked.each(read)?))
    }

    /// Add the error of the scale to a finished value, by the power of length in it.
    /// All points share it, so it must not go into the errors that a fit weighs them by.
    /// `moved` is what the value would be for each pair in [`Marked`].
    fn with_scale(&self, m: Measured, lengths: i32, moved: &[[f64; 2]]) -> Measured {
        let shared = if moved.is_empty() {
            m.value * self.scale_error * f64::from(lengths)
        } else {
            self.marked.error(moved)
        };
        Measured::new(m.value, m.sigma.hypot(shared))
    }

    fn placed(&self, row: &Row, along: impl Fn(Vector) -> Measured) -> Measured {
        if self.zero.frame == Some(row.frame) {
            return Measured::new(0.0, 0.0);
        }
        let own = along(row.state.position);
        let zero = along(self.zero.scatter).sigma;
        let clicks = along(self.zero.clicks(row)).sigma;
        Measured::new(own.value, own.sigma.hypot(zero).hypot(clicks))
    }

    /// A curve through one axis. Its `t` counts from [`Project::zero`], as in
    /// the table. Uncertainties include the clicks and the scale. Show
    /// [`Analysis::about_fit`] with it.
    pub fn fit(&self, choice: FitChoice) -> Result<Fit, FitError> {
        self.fit_with_notes(choice).map(|(fit, _)| fit)
    }

    /// As [`Analysis::fit`], with a note on each run of points that lies further from
    /// the curve than its clicks explain. Runs are only compared with each other. A
    /// single run gets no note, even if the curve has quite the wrong shape for it.
    pub fn fit_with_notes(&self, choice: FitChoice) -> Result<(Fit, Vec<String>), FitError> {
        let runs = self.runs(choice);
        let is_zero = |row: &&Row| self.zero.frame == Some(row.frame);
        let zero = runs.first().and_then(|run| run.iter().position(is_zero));
        let (mut found, curve) = fit_runs_from(choice.model, &data(choice, &runs), 0.0, zero)?;
        // Separate clicks don't share errors, so few of them hide none. A link that was
        // found still counts: it means the curve is wrong.
        if runs.iter().flatten().all(|row| row.by_hand) {
            found.doubts.retain(|doubt| *doubt != Doubt::TooShort);
        }
        // Every model starts with the height it is drawn at. The click of that run and
        // the zero move it up or down, however many points there are.
        let clicks = choice.along(self.zero.clicks(runs[0][0])).sigma;
        let shift = match zero {
            Some(_) => clicks,
            None => clicks.hypot(choice.along(self.zero.scatter).sigma),
        };
        let moved = self.moved_curves(choice, &curve)?;
        let parameters = found.parameters.iter().zip(choice.model.parameters());
        let parameters = parameters.enumerate().map(|(k, (p, (_, lengths, time)))| {
            let shift = if k == 0 { shift } else { 0.0 };
            let placed = Measured::new(p.value, p.sigma.hypot(shift));
            let is_phase = (*lengths, *time) == (0, 0);
            let near = |q: &Vec<f64>| match q[k] {
                phase if is_phase => nearest_turn(phase, p.value),
                other => other,
            };
            let moved: Vec<_> = moved.iter().map(|[a, b]| [near(a), near(b)]).collect();
            self.with_scale(placed, *lengths, &moved)
        });
        let parameters = parameters.collect();
        let notes = self.off_the_curve(choice, &runs, &found);
        Ok((
            Fit {
                parameters,
                ..found
            },
            notes,
        ))
    }

    /// From the first to the last point that a curve is fitted to, in the curve's `t`.
    pub fn fitted_between(&self, choice: FitChoice) -> Option<(f64, f64)> {
        let runs = self.runs(choice);
        let times = || runs.iter().flatten().map(|row| row.state.time);
        Some((times().reduce(f64::min)?, times().reduce(f64::max)?))
    }

    /// The doubtful places that a curve uses. They say how to show [`Analysis::unchecked`].
    pub fn checks(&self, choice: FitChoice) -> Checks {
        count(self.used(choice).into_iter(), self.checks)
    }

    /// The frames of those that nobody has looked at, in order.
    pub fn to_check(&self, choice: FitChoice) -> Vec<usize> {
        let used = self.used(choice).into_iter();
        let mut frames: Vec<usize> = used
            .filter(|row| row.to_check)
            .map(|row| row.frame)
            .collect();
        frames.sort_unstable();
        frames
    }

    fn used(&self, choice: FitChoice) -> Vec<&Row> {
        let runs = self.runs(choice).into_iter().enumerate();
        // A later run of one point tells the curve nothing.
        let used = runs.filter(|(k, run)| *k == 0 || run.len() > 1);
        used.flat_map(|(_, run)| run).collect()
    }

    /// What to show beside a curve while places that it uses are still to be checked, as
    /// [`Checks::is_advice`] says.
    pub fn unchecked(&self, choice: FitChoice) -> Option<String> {
        let checks = self.checks(choice);
        let places = match checks.left {
            0 => return None,
            _ if checks.are_enough() => return checks.told(),
            1 => "a place that has".to_owned(),
            n => format!("{n} places that have"),
        };
        let places = format!("The curve uses {places}");
        Some(checks.not_checked(&places))
    }

    /// The parameters of the same curve for each pair in [`Marked`].
    fn moved_curves(
        &self,
        choice: FitChoice,
        curve: &Curve,
    ) -> Result<Vec<[Vec<f64>; 2]>, FitError> {
        let moved = |moved: &Analysis| {
            // A place that is lost when the marks move could be anywhere.
            let is_whole = moved.rows.len() == self.rows.len();
            let data = data(choice, &moved.runs(choice));
            is_whole.then(|| curve.moved_to(&data)).flatten()
        };
        self.marked.each(moved).ok_or(FitError::Undetermined)
    }

    /// The rows that a curve is drawn through, by run. It goes through the first, the
    /// run that says most about where it is.
    fn runs(&self, choice: FitChoice) -> Vec<Vec<&Row>> {
        let (from, to) = choice.between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let mut runs: BTreeMap<Option<u32>, Vec<&Row>> = BTreeMap::new();
        for row in &self.rows {
            if (from..=to).contains(&row.video_time) {
                runs.entry(row.run).or_default().push(row);
            }
        }
        let mut runs: Vec<Vec<&Row>> = runs.into_values().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.len()));
        runs
    }

    fn off_the_curve(&self, choice: FitChoice, runs: &[Vec<&Row>], found: &Fit) -> Vec<String> {
        let click = |run: &[&Row]| choice.along(run[0].click).sigma;
        let told = |(run, offset): (&Vec<&Row>, &Option<Measured>)| {
            let offset = (*offset)?;
            let clicks = click(run).hypot(click(&runs[0]));
            let far = offset.value.abs() > UNLIKELY * offset.sigma.hypot(clicks);
            let size = found.value(Measured::new(offset.value.abs(), offset.sigma))?;
            far.then(|| notes::off_the_curve(run, size, &self.unit))
        };
        runs.iter().zip(&found.offsets).filter_map(told).collect()
    }
}

fn data(choice: FitChoice, runs: &[Vec<&Row>]) -> Vec<Vec<Datum>> {
    let datum = |row: &&Row| {
        let m = choice.along(row.state.position);
        Datum {
            time: row.state.time,
            value: m.value,
            sigma: m.sigma,
        }
    };
    runs.iter()
        .map(|run| run.iter().map(datum).collect())
        .collect()
}

/// A phase just above zero and one just below a whole turn are close.
fn nearest_turn(phase: f64, to: f64) -> f64 {
    phase - TAU * ((phase - to) / TAU).round()
}

impl FitChoice {
    fn along(self, v: Vector) -> Measured {
        match self.axis {
            Axis::X => v.x,
            Axis::Y => v.y,
        }
    }

    /// The curve as a formula for its own axis.
    pub fn equation(self) -> String {
        self.model.equation_for(self.quantity().symbol())
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> Vec<(String, i32, i32)> {
        self.model.parameters_for(self.quantity().symbol())
    }

    /// What the curve goes through.
    pub fn quantity(self) -> Quantity {
        match self.axis {
            Axis::X => Quantity::X,
            Axis::Y => Quantity::Y,
        }
    }
}
