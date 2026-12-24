//! From marks in a video to motion in real units.

mod marked;
mod notes;
mod runs;
mod show;
mod zero;

pub use show::{Quantity, unit};

use crate::calibration::{CLICK_SIGMA, CalibrationError, Mapping};
use crate::fit::{Curve, Datum, Doubt, Fit, FitError, fit_runs_from};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{State, Vector};
use crate::project::{Axis, FitChoice, Mark, Project, TrackedObject};
use marked::Marked;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use zero::ZeroError;

pub static LAB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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
    /// Points with the same number share the error of one click.
    pub run: Option<u32>,
    /// That error. None for places that share it with no other.
    click: Vector,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// In order of time.
    pub rows: Vec<Row>,
    /// Unit of length.
    pub unit: String,
    /// Things the user should know before trusting the numbers.
    pub notes: Vec<String>,
    /// How far out every length may be together, as a fraction, from placing the
    /// scale. Infinite when marks along a ruler set it, as then no one fraction will do.
    pub scale_error: f64,
    /// Used in its place then.
    marked: Marked,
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
        let rows = runs::rows(self, &used.points, &mapping);
        Ok(Analysis {
            notes: notes::notes(self, object, &used, &rows),
            zero: ZeroError::new(self, object, &mapping, &rows),
            rows,
            unit: self.calibration.unit().to_owned(),
            scale_error: self
                .calibration
                .scale_uncertainty()
                .unwrap_or(f64::INFINITY),
            marked: Marked::new(self, object)?,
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
        let notes = self.off_the_curve(choice, &runs, &found.offsets);
        Ok((
            Fit {
                parameters,
                ..found
            },
            notes,
        ))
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
            if LAB.load(std::sync::atomic::Ordering::Relaxed) {
                let (fit, _) = fit_runs_from(choice.model, &data, 0.0, None).ok()?;
                return Some(fit.parameters.iter().map(|m| m.value).collect());
            }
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

    fn off_the_curve(
        &self,
        choice: FitChoice,
        runs: &[Vec<&Row>],
        offsets: &[Option<Measured>],
    ) -> Vec<String> {
        let click = |run: &[&Row]| choice.along(run[0].click).sigma;
        let told = |(run, offset): (&Vec<&Row>, &Option<Measured>)| {
            let offset = (*offset)?;
            let clicks = click(run).hypot(click(&runs[0]));
            let far = offset.value.abs() > UNLIKELY * offset.sigma.hypot(clicks);
            far.then(|| notes::off_the_curve(run, offset, &self.unit))
        };
        runs.iter().zip(offsets).filter_map(told).collect()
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
        self.named(self.model.equation())
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> Vec<(String, i32, i32)> {
        let named = |(name, length, time): &(&str, i32, i32)| (self.named(name), *length, *time);
        self.model.parameters().iter().map(named).collect()
    }

    /// `Model` writes every curve for x.
    fn named(self, text: &str) -> String {
        match self.axis {
            Axis::X => text.to_owned(),
            Axis::Y => text.replace("x0", "y0"),
        }
    }
}
