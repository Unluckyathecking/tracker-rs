//! From marks in a video to motion in real units.

mod doubt;
mod left_over;
mod notes;
mod runs;
mod show;
mod table;
mod zero;

pub use left_over::LeftOver;
pub use show::{Quantity, unit};

use crate::calibration::{CLICK_SIGMA, CalibrationError, Mapping};
use crate::fit::{Datum, Doubt, Fit, FitError, fit_runs_from};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{State, Vector};
use crate::project::{Axis, FitChoice, Mark, Project, TrackedObject, may_be_wrong};
use std::collections::BTreeMap;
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
    /// scale.
    pub scale_error: f64,
    zero: ZeroError,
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
            rows,
            unit: self.calibration.unit().to_owned(),
            scale_error: self.calibration.scale_uncertainty(),
            not_covered: self.calibration.not_covered(),
        })
    }
}

/// Standard errors that chance hardly ever reaches. For two clicks these are about
/// two pixels.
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
        Some(_) => place_error(mapping, mark.pixel, Cov2::round(CLICK_SIGMA)),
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
        Some(with_scale(placed, self.scale_error, 1))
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
        let datum = |row: &&Row| {
            let m = choice.along(row.state.position);
            Datum {
                time: row.state.time,
                value: m.value,
                sigma: m.sigma,
            }
        };
        let data: Vec<Vec<Datum>> = runs
            .iter()
            .map(|run| run.iter().map(datum).collect())
            .collect();
        let is_zero = |row: &&Row| self.zero.frame == Some(row.frame);
        let zero = runs.first().and_then(|run| run.iter().position(is_zero));
        let mut found = fit_runs_from(choice.model, &data, 0.0, zero)?;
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
        let parameters = found.parameters.iter().zip(choice.model.parameters());
        let parameters = parameters.enumerate().map(|(k, (p, (_, lengths, _)))| {
            let shift = if k == 0 { shift } else { 0.0 };
            let placed = Measured::new(p.value, p.sigma.hypot(shift));
            with_scale(placed, self.scale_error, *lengths)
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

    /// What to show as a warning beside a curve while any place that it uses is still to be
    /// checked.
    pub fn unchecked(&self, choice: FitChoice) -> Option<String> {
        let runs = self.runs(choice);
        // A later run of one point tells the curve nothing.
        let used = runs.iter().enumerate();
        let used = used.filter(|(k, run)| *k == 0 || run.len() > 1);
        let count = used
            .flat_map(|(_, run)| run)
            .filter(|row| row.to_check)
            .count();
        let places = match count {
            0 => return None,
            1 => "a place that has".to_owned(),
            n => format!("{n} places that have"),
        };
        let wrong = may_be_wrong(count);
        Some(format!("The curve uses {places} not been checked. {wrong}"))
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

/// Add the error of the scale to a finished value, by the power of length in it.
/// All points share it, so it must not go into the errors that a fit weighs them by.
fn with_scale(m: Measured, scale_error: f64, lengths: i32) -> Measured {
    let shared = m.value * scale_error * f64::from(lengths);
    Measured::new(m.value, m.sigma.hypot(shared))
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
