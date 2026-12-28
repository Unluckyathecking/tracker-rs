//! The way between the points beside a marked bounce, which turns between them.

use super::model::sample;
use crate::model::Session;
use tracker_core::analysis::{Analysis, AtBounce, Row};
use tracker_core::geom::Measured;

/// With more points inside a mark, the object may have rested there.
const MOST_INSIDE: usize = 1;

/// Over a bounce, from the last point before it to the first after it.
pub struct Pass {
    /// Frames.
    pub from: usize,
    pub to: usize,
    start: f64,
    end: f64,
    moment: Measured,
    /// On both sides.
    speeds: [Measured; 2],
    /// What does not come from the speeds.
    other: f64,
}

impl Pass {
    /// Over each bounce with known speeds on both sides.
    pub fn all(session: &Session) -> Vec<Self> {
        let analysis = session.analysis();
        let bounces = analysis.bounces();
        bounces
            .iter()
            .filter_map(|at| Self::of(analysis, at))
            .collect()
    }

    fn of(analysis: &Analysis, at: &AtBounce) -> Option<Self> {
        if at.is_apart || at.inside > MOST_INSIDE {
            return None;
        }
        let rows = &analysis.rows;
        let last = rows.partition_point(|row| row.frame <= at.mark.before);
        let from = &rows[last.checked_sub(1)?];
        let to = rows.get(rows.partition_point(|row| row.frame < at.mark.after))?;
        // The whole way gets the error of the scale at the end.
        let [Some(before), Some(after)] = at.speeds_without_scale else {
            return None;
        };
        // The mean of the speeds at both ends of each leg.
        let mean = |point: &Row, there: Measured| {
            let here = point.state.velocity.map_or(there, |v| v.magnitude());
            Measured::new(f64::midpoint(here.value, there.value), there.sigma)
        };
        let speeds = [mean(from, before), mean(to, after)];
        let (start, end) = (from.state.time, to.state.time);
        // It slows down and speeds up again while it touches something, which can take up to
        // half of a mark that has a point inside.
        let touching = if at.inside > 0 {
            f64::midpoint(speeds[0].value, speeds[1].value) * (end - start) / 2.0 / 12f64.sqrt()
        } else {
            0.0
        };
        let place = |row| sample(row).cov.sigma_max();
        Some(Self {
            from: from.frame,
            to: to.frame,
            start,
            end,
            moment: at.time?,
            speeds,
            other: touching.hypot(place(from)).hypot(place(to)),
        })
    }

    /// Whether a point is inside the mark.
    pub fn is_around(&self, row: &Row) -> bool {
        self.from < row.frame && row.frame < self.to
    }

    /// The way from the last point before the bounce until this time.
    pub fn until(&self, time: f64) -> Measured {
        let [before, after] = self.speeds;
        let first = time.min(self.moment.value) - self.start;
        let second = (time - self.moment.value).max(0.0);
        // Over the whole of it, a later moment only trades one speed for the other.
        let by_moment = if time >= self.end {
            before.value - after.value
        } else {
            before.value.max(after.value)
        };
        let sigma = (before.sigma * first)
            .hypot(after.sigma * second)
            .hypot(by_moment * self.moment.sigma)
            .hypot(self.other);
        Measured::new(before.value * first + after.value * second, sigma)
    }

    pub fn whole(&self) -> Measured {
        self.until(self.end)
    }
}
