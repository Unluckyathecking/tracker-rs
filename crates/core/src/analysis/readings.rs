//! The points of a table with where their uncertainties come from, for statistics.

use super::{Analysis, Quantity, Row};
use crate::geom::Measured;
use crate::kinematics::Vector;
use crate::project::is_inside;
use crate::stats::Reading;
use std::collections::BTreeSet;

/// Sources of error that points share. Each click has one, after those each place that was
/// put by hand, and last each thing that marks along a ruler leave uncertain.
const SCALE: usize = 0;
const ZERO: usize = 1;
const ZERO_CLICK: usize = 2;
const CLICKS: usize = 3;

impl Analysis {
    /// Times and values of a quantity, wherever it has one. Each has the uncertainty that
    /// [`Analysis::value`] gives, and knows what it shares with the others, so that a
    /// [`gradient`](crate::stats::gradient), an [`area`](crate::stats::area) or a mean of
    /// them gets the right one too.
    ///
    /// Speeds and accelerations share points with their neighbours. How much is not said, so
    /// results from them err on the wide side.
    pub fn readings(&self, quantity: Quantity) -> (Vec<f64>, Vec<Reading>) {
        let runs: BTreeSet<Option<u32>> = self.rows.iter().map(|row| row.run).collect();
        let runs: Vec<Option<u32>> = runs.into_iter().collect();
        let reading = |(i, row): (usize, &Row)| {
            let own = quantity.of(&row.state)?;
            let group = runs.binary_search(&row.run).ok()?;
            let reading = match quantity {
                Quantity::X => self.place(row, |v| v.x, group, CLICKS + runs.len() + i),
                Quantity::Y => self.place(row, |v| v.y, group, CLICKS + runs.len() + i),
                _ => Reading::linked(own.value, own.sigma, group as u32),
            };
            let marks = CLICKS + runs.len() + self.rows.len();
            let scale = self.scale_errors(row, quantity, marks)?;
            let with = |reading: Reading, (source, amount)| reading.with(source, amount);
            let reading = scale.into_iter().fold(reading, with);
            // Each point between the sides of a bounce is by itself, so nothing is bent there.
            let part = if is_inside(row.part) {
                usize::MAX - i
            } else {
                row.part
            };
            Some((row.state.time, reading.in_part(part)))
        };
        self.rows.iter().enumerate().filter_map(reading).unzip()
    }

    /// Each source of error in the scale, and how far it moves a value. Those of marks along a
    /// ruler count from `marks`.
    pub(super) fn scale_errors(
        &self,
        row: &Row,
        quantity: Quantity,
        marks: usize,
    ) -> Option<Vec<(usize, f64)>> {
        if self.marked.is_empty() {
            let value = quantity.of(&row.state)?.value;
            let error = value * self.scale_error * f64::from(quantity.lengths());
            return Some(vec![(SCALE, error)]);
        }
        let moved = self.moved_values(row, quantity)?;
        Some((marks..).zip(self.marked.errors(&moved)).collect())
    }

    fn place(
        &self,
        row: &Row,
        along: impl Fn(Vector) -> Measured,
        group: usize,
        own: usize,
    ) -> Reading {
        let is_zero = self.zero.frame == Some(row.frame);
        let place = along(row.whole_place());
        // The zero is exactly where it is, and all the others have its error.
        let sigma = if is_zero { 0.0 } else { place.sigma };
        let reading = match row.run {
            Some(_) => Reading::followed(place.value, sigma, group as u32),
            None => Reading::new(place.value, sigma, own),
        };
        if is_zero {
            return reading;
        }
        let [click, zero_click] = self.zero.separate_clicks(row).map(|v| along(v).sigma);
        reading
            .with(ZERO, -along(self.zero.scatter).sigma)
            .with(CLICKS + group, click)
            .with(ZERO_CLICK, -zero_click)
    }
}
