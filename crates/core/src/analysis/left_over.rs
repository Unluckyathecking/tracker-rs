//! What is left over once a curve has been fitted, which shows whether it is the right one.

use super::Analysis;
use crate::fit::{Doubt, Fit};
use crate::geom::Measured;
use crate::project::FitChoice;
use crate::table::{Column, Table, Value};
use std::collections::BTreeMap;

/// How far one point lies from a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftOver {
    pub frame: usize,
    /// Real seconds, as in the table.
    pub time: f64,
    /// Above zero if the point is above the curve. The uncertainty is what differs from
    /// point to point. It leaves out the click and the scale, which move neighbours
    /// together and so make no pattern.
    pub distance: Measured,
}

impl Doubt {
    /// Whether it is a warning. The others only help to read the uncertainties.
    pub fn is_warning(self) -> bool {
        match self {
            Self::Misses => true,
            Self::TooShort => false,
        }
    }
}

impl Analysis {
    /// The last column of [`Analysis::table_with_fit`].
    pub const LEFT_OVER: &'static str = "Distance from the curve";

    /// What to ask beside a graph of [`Analysis::left_over`]. It never says what to
    /// expect.
    pub const PATTERN: &'static str = "Is there a pattern in these, or are they scattered?";

    /// How far each point lies from the curve that [`Analysis::fit`] found for the same
    /// choice, in order of time. If a run of points is off the curve as a whole, that is
    /// taken away first. A run of a single point is not here, as nothing is ever left of it.
    pub fn left_over(&self, choice: FitChoice, fit: &Fit) -> Vec<LeftOver> {
        let runs = self.runs(choice);
        let mut found = Vec::new();
        for (run, offset) in runs.iter().zip(&fit.offsets) {
            if run.len() < 2 {
                continue;
            }
            let offset = offset.map_or(0.0, |offset| offset.value);
            found.extend(run.iter().map(|row| {
                let place = choice.along(row.state.position);
                let distance = place.value - fit.at(row.state.time) - offset;
                LeftOver {
                    frame: row.frame,
                    time: row.state.time,
                    distance: Measured::new(distance, place.sigma),
                }
            }));
        }
        found.sort_by_key(|point| point.frame);
        found
    }

    /// [`Analysis::table`] with a last column of [`Analysis::left_over`], and what makes
    /// the fit doubtful.
    pub fn table_with_fit(&self, choice: FitChoice, fit: &Fit) -> Table {
        let left: BTreeMap<usize, Measured> = self
            .left_over(choice, fit)
            .into_iter()
            .map(|point| (point.frame, point.distance))
            .collect();
        let frames = self.lines().into_iter().map(|line| line.frame());
        let values = frames.map(|frame| Value::measured(*left.get(&frame)?));
        let column = Column::numbers(Self::LEFT_OVER, "", &self.unit, values);
        let table = self.table().with_column(column);
        let mut coverage = self.coverage();
        coverage.full +=
            " For distances from the curve it is only what differs from point to point.";
        table
            .expect("the column has an entry for each line")
            .with_coverage(coverage)
            .with_doubts(fit.doubts.clone())
    }
}
