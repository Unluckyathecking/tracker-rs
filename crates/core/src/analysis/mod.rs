//! From marks in a video to motion in real units.

mod notes;
mod runs;
mod show;

pub use show::{Quantity, unit};

use crate::calibration::{CLICK_SIGMA, CalibrationError, Mapping};
use crate::fit::{Datum, Fit, FitError, fit_runs};
use crate::geom::{Cov2, Measured};
use crate::kinematics::{State, Vector};
use crate::measure::Ruler;
use crate::project::{Axis, FitChoice, Project, TrackedObject};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub frame: usize,
    /// Seconds from the start of the video, as the file tells it.
    pub video_time: f64,
    /// The time is in real seconds from the project's time origin. The
    /// uncertainties are those that differ from point to point, which is what
    /// fitting needs. To show a value, take it from [`Analysis::value`].
    pub state: State,
    pub by_hand: bool,
    /// Points with the same number share the error of one click.
    pub run: Option<u32>,
    /// That error, compared with the first click followed.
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
    /// scale.
    pub scale_error: f64,
    /// Used in place of `scale_error` when marks along a ruler set the scale.
    pub doubts: Doubts,
}

/// What marks along a ruler leave uncertain. It moves some places more than others,
/// so no one fraction gives the error of a speed or a curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doubts {
    /// The analysis with each doubt out one way and the other.
    pairs: Vec<[Analysis; 2]>,
    /// How much of the change between them makes a standard error.
    share: f64,
}

impl Doubts {
    fn new(project: &Project, object: &TrackedObject) -> Result<Self, CalibrationError> {
        if project.calibration.correction()?.is_none() {
            return Ok(Self::default());
        }
        let ruler = Ruler::new(project)?;
        let (pairs, share) = ruler.doubts();
        let analysis = |mapping: Mapping| Analysis {
            rows: runs::rows(
                project,
                &runs::used(project, object, &mapping).points,
                &mapping,
            ),
            ..Analysis::default()
        };
        let pairs = pairs.iter().map(|pair| pair.map(analysis)).collect();
        Ok(Self { pairs, share })
    }
}

impl Project {
    /// The motion of one of the project's objects.
    pub fn analyse(&self, object: &TrackedObject) -> Result<Analysis, CalibrationError> {
        let mapping = self.mapping()?;
        let used = runs::used(self, object, &mapping);
        let rows = runs::rows(self, &used.points, &mapping);
        Ok(Analysis {
            notes: notes::notes(self, object, &used, &rows),
            rows,
            doubts: Doubts::new(self, object)?,
            unit: self.calibration.unit().to_owned(),
            scale_error: self.calibration.scale_uncertainty(),
        })
    }
}

/// The error of `clicks` clicks at a place, in real units.
fn click_error(mapping: &Mapping, at: crate::geom::Point, clicks: f64) -> Vector {
    let cov = mapping.covariance(at, Cov2::round(CLICK_SIGMA * clicks.sqrt()));
    Vector {
        x: Measured::new(0.0, cov.sigma_x()),
        y: Measured::new(0.0, cov.sigma_y()),
    }
}

impl Analysis {
    /// A quantity with its whole uncertainty, including what its neighbours share:
    /// the click that its run was followed from, and the scale.
    pub fn value(&self, row: &Row, quantity: Quantity) -> Option<Measured> {
        let own = quantity.of(&row.state)?;
        let click = match quantity {
            Quantity::X => row.click.x.sigma,
            Quantity::Y => row.click.y.sigma,
            _ => 0.0,
        };
        let placed = Measured::new(own.value, own.sigma.hypot(click));
        let read = |moved: &Analysis| {
            // In order of time, so in order of frame.
            let at = moved.rows.binary_search_by_key(&row.frame, |r| r.frame);
            Some(quantity.of(&moved.rows[at.ok()?].state)?.value)
        };
        let moved = self.doubts.pairs.iter();
        let moved: Option<Vec<_>> = moved.map(|[a, b]| Some([read(a)?, read(b)?])).collect();
        Some(self.with_scale(placed, 1, &moved?))
    }

    /// Add the error of the scale to a finished value, by the power of length in it.
    /// All points share it, so it must not go into the errors that a fit weighs them by.
    /// `moved` is what the value would be for each pair of doubts.
    fn with_scale(&self, m: Measured, lengths: i32, moved: &[[f64; 2]]) -> Measured {
        let shared = if moved.is_empty() {
            m.value * self.scale_error * f64::from(lengths)
        } else {
            let change = |[a, b]: &[f64; 2]| (a - b) * self.doubts.share;
            moved
                .iter()
                .map(|pair| change(pair).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        Measured::new(m.value, m.sigma.hypot(shared))
    }

    /// The same curve through the places there would be with each doubt out.
    fn moved_fits(&self, choice: FitChoice) -> Result<Vec<[Fit; 2]>, FitError> {
        let pairs = self.doubts.pairs.iter();
        pairs
            .map(|[a, b]| Ok([a.fit(choice)?, b.fit(choice)?]))
            .collect()
    }

    /// A curve through one axis. Its `t` counts from the project's time origin, as
    /// in the table. Uncertainties include the clicks and the scale.
    pub fn fit(&self, choice: FitChoice) -> Result<Fit, FitError> {
        let (from, to) = choice.between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let along = |v: Vector| match choice.axis {
            Axis::X => v.x,
            Axis::Y => v.y,
        };
        let mut runs: BTreeMap<Option<u32>, Vec<&Row>> = BTreeMap::new();
        for row in &self.rows {
            if (from..=to).contains(&row.video_time) {
                runs.entry(row.run).or_default().push(row);
            }
        }
        // The curve goes through the run that says most about where it is.
        let mut runs: Vec<Vec<&Row>> = runs.into_values().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.len()));
        let datum = |row: &&Row| {
            let m = along(row.state.position);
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
        let found = fit_runs(choice.model, &data, 0.0)?;
        // Every model starts with the height it is drawn at, which that run's click
        // moves up or down.
        let click = along(runs[0][0].click).sigma;
        let moved = self.moved_fits(choice)?;
        let parameters = found.parameters.iter().zip(choice.model.parameters());
        let parameters = parameters.enumerate().map(|(k, (p, (_, lengths, time)))| {
            let click = if k == 0 { click } else { 0.0 };
            let placed = Measured::new(p.value, p.sigma.hypot(click));
            let is_phase = (*lengths, *time) == (0, 0);
            let near = |fit: &Fit| match fit.parameters[k].value {
                phase if is_phase => nearest_turn(phase, p.value),
                other => other,
            };
            let moved: Vec<_> = moved.iter().map(|[a, b]| [near(a), near(b)]).collect();
            self.with_scale(placed, *lengths, &moved)
        });
        Ok(Fit {
            parameters: parameters.collect(),
            ..found
        })
    }
}

/// A phase just above zero and one just below a whole turn are close.
fn nearest_turn(phase: f64, to: f64) -> f64 {
    phase - TAU * ((phase - to) / TAU).round()
}

impl FitChoice {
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
