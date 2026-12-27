//! How the errors that many points share move each of them.
//!
//! For a comparison with something that starts from one of the points, it matters which
//! errors move both. [`Analysis::value`] only says how large all of them are together.

use super::{Analysis, Row};
use crate::kinematics::Vector;

/// What an error does to a point: its place and its speed, both across and up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shift(pub [f64; 4]);

impl Shift {
    pub(super) fn of(row: &Row) -> Self {
        let place = row.state.position;
        let speed = row.state.velocity.unwrap_or_default();
        Self([place.x, place.y, speed.x, speed.y].map(|m| m.value))
    }

    pub fn less(self, other: Self) -> Self {
        Self(std::array::from_fn(|k| self.0[k] - other.0[k]))
    }

    pub fn times(self, by: f64) -> Self {
        Self(self.0.map(|value| value * by))
    }
}

impl Analysis {
    /// The standard uncertainties that a point shares with no other.
    pub fn own_error(&self, row: &Row) -> Shift {
        let place = match self.zero.frame == Some(row.frame) {
            // Its error moves all the others instead.
            true => Vector::default(),
            false => row.whole_place(),
        };
        let speed = row.state.velocity.unwrap_or_default();
        Shift([place.x, place.y, speed.x, speed.y].map(|m| m.sigma))
    }

    /// For each separate error that points share, how far one standard error moves every
    /// row. Those are the mark that is zero, the clicks and the scale. Together with
    /// [`Analysis::own_error`] they make the uncertainty of [`Analysis::value`]. Nothing if
    /// there is no telling.
    pub fn shared_errors(&self) -> Option<Vec<Vec<Shift>>> {
        self.shared_from(self.zero.scatter)
    }

    /// The same, with another error of the mark that is zero.
    pub(super) fn shared_from(&self, scatter: Vector) -> Option<Vec<Vec<Shift>>> {
        let mut found = Vec::new();
        let mut add = |error: Vector, part: &dyn Fn(&Row) -> f64| {
            for along in [[error.x.sigma, 0.0], [0.0, error.y.sigma]] {
                if along != [0.0; 2] {
                    let shift = |row| Shift([along[0], along[1], 0.0, 0.0]).times(part(row));
                    found.push(self.rows.iter().map(shift).collect());
                }
            }
        };
        let is_zero = |row: &Row| self.zero.frame == Some(row.frame);
        add(scatter, &|row| f64::from(!is_zero(row)));
        // Everything counts from the zero, so its click moves all but its own run.
        let of_zero = self
            .rows
            .iter()
            .map(|row| self.zero.separate_clicks(row)[1]);
        let widest = |a: Vector, b: Vector| if a.x.sigma >= b.x.sigma { a } else { b };
        let of_zero = of_zero.fold(Vector::default(), widest);
        add(of_zero, &|row| {
            f64::from(self.zero.separate_clicks(row)[1] != Vector::default())
        });
        let mut runs: Vec<u32> = self.rows.iter().filter_map(|row| row.run).collect();
        runs.sort_unstable();
        runs.dedup();
        for run in runs {
            let of_run = |row: &&Row| row.run == Some(run);
            let clicks = self.rows.iter().filter(of_run);
            let click = clicks.map(|row| self.zero.separate_clicks(row)[0]);
            let click = click.fold(Vector::default(), widest);
            add(click, &|row| f64::from(row.run == Some(run)));
        }
        if self.marked.is_empty() {
            let shift = |row| Shift::of(row).times(self.scale_error);
            found.push(self.rows.iter().map(shift).collect());
        } else {
            found.extend(self.marked.shifts(&self.rows)?);
        }
        let is_known = |shift: &Shift| shift.0.iter().all(|value| value.is_finite());
        found.iter().flatten().all(is_known).then_some(found)
    }
}
