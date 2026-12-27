//! The motion of a model for the times of the clip, and how far it is from the points.

use super::model::{Made, corners, metres, other_unit, place_of, start_at};
use crate::model::{Kind, Session, Way};
use tracker_core::analysis::Row;
use tracker_core::geom::Point;
use tracker_core::predict::{Apart, Case, Model, Moment, Motion, Pair, apart};

/// Even times to draw the model at, besides those of the points.
const PIECES: usize = 300;

/// Part of the size of the whole motion that the steps aim for.
const FINE: f64 = 1e-6;

/// Work for one motion that can be done four times more without anybody noticing.
const LIGHT: usize = 400_000;

/// Standard uncertainties in the half of a 95 % interval.
pub const HALF: f64 = 1.96;

pub struct Work {
    pub made: Made,
    pub motion: Motion,
    /// Each point from the start on, as far as the model gets, with its frame and time.
    pub pairs: Vec<(usize, f64, Pair)>,
    pub apart: Option<Apart>,
    /// Points before the start.
    pub before: usize,
    /// Points after the model has stopped.
    pub after: usize,
    /// How far the ± of the start alone can move the end of the model, if the start is
    /// that of a point.
    pub reach: Option<f64>,
    /// The ± of a usual point.
    pub half: Option<f64>,
}

impl Work {
    /// Or why it cannot be drawn.
    pub fn of(session: &Session, made: Made) -> Result<Self, String> {
        let metres = metres(session)?;
        if let Some(why) = other_unit(session, &made) {
            return Err(why);
        }
        let model = made.parse().map_err(|wrong| wrong.why)?;
        let rows = &session.analysis().rows;
        let (low, high) = corners(rows).ok_or("There are no points yet.")?;
        let numbers = model.numbers().iter();
        let case = Case {
            start: made.start,
            numbers: numbers
                .map(|name| made.value(name).unwrap_or(1.0))
                .collect(),
            metres,
            precision: FINE * low.distance(high).max(1e-6 / metres),
        };
        let times = times(rows, made.start.time);
        let motion = model.run(&case, &times);
        let mut pairs = Vec::new();
        for row in rows {
            let time = row.state.time;
            let at = motion.moments.binary_search_by(|m| m.time.total_cmp(&time));
            if let (Ok(k), Some(point)) = (at, place_of(session, row)) {
                let model = motion.moments[k].place;
                pairs.push((row.frame, time, Pair { point, model }));
            }
        }
        let before = rows.partition_point(|row| row.state.time < made.start.time);
        let bare: Vec<Pair> = pairs.iter().map(|(.., pair)| *pair).collect();
        let mut halves: Vec<f64> = bare
            .iter()
            .flat_map(|pair| pair.point)
            .map(|m| HALF * m.sigma)
            .filter(|half| *half > 0.0)
            .collect();
        halves.sort_by(f64::total_cmp);
        Ok(Self {
            apart: apart(&bare),
            before,
            after: (rows.len() - before).saturating_sub(pairs.len()),
            pairs,
            reach: reach(session, &model, &case, &motion),
            half: halves.get(halves.len() / 2).copied(),
            motion,
            made,
        })
    }

    /// Whether errors from the steps could be taken for something about the points.
    pub fn is_rough(&self) -> bool {
        let error = self.motion.error.unwrap_or(0.0);
        self.half.is_some_and(|half| error > 0.1 * half)
    }

    /// Where the model is at any time that it runs through.
    pub fn at(&self, time: f64) -> Option<Point> {
        let moments = &self.motion.moments;
        let next = moments.partition_point(|m| m.time < time);
        let b = moments.get(next)?;
        if b.time == time {
            return Some(b.place);
        }
        let a = moments.get(next.checked_sub(1)?)?;
        Some(between(a, b, time))
    }

    /// For the graph, with a value that is not a number where the line breaks.
    pub fn line(&self, kind: Kind, way: Way) -> Vec<[f64; 2]> {
        let along = |at: Option<Point>| {
            let at = at.unwrap_or(Point::new(f64::NAN, f64::NAN));
            match way {
                Way::Across => at.x,
                Way::Up => at.y,
                Way::Overall => at.length(),
            }
        };
        let value = |m: &Moment| match kind {
            Kind::Position => along(Some(m.place)),
            Kind::Velocity => along(m.velocity),
            Kind::Acceleration => along(m.acceleration),
        };
        let moments = self.motion.moments.iter();
        moments.map(|m| [m.time, value(m)]).collect()
    }
}

/// Those of the points and some more, from the start on.
fn times(rows: &[Row], from: f64) -> Vec<f64> {
    let to = rows.last().map_or(from, |row| row.state.time);
    if to < from {
        return Vec::new();
    }
    let part = |k: usize| from + (to - from) * k as f64 / PIECES as f64;
    let mut times: Vec<f64> = (0..PIECES).map(part).collect();
    let rows = rows.iter().map(|row| row.state.time);
    times.extend(rows.filter(|time| *time >= from));
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

/// Along the curve that has both places and both speeds.
fn between(a: &Moment, b: &Moment, time: f64) -> Point {
    let h = b.time - a.time;
    let s = (time - a.time) / h;
    let straight = a.place + (b.place - a.place) * s;
    let (Some(from), Some(to)) = (a.velocity, b.velocity) else {
        return straight;
    };
    let mean = (b.place - a.place) * (1.0 / h);
    let bend = (from - mean) * (1.0 - s) - (to - mean) * s;
    straight + bend * (h * s * (1.0 - s))
}

/// Move each number of the start by its ±, and see where the model ends.
fn reach(session: &Session, model: &Model, case: &Case, motion: &Motion) -> Option<f64> {
    let rows = &session.analysis().rows;
    let row = rows.iter().find(|row| start_at(row) == Some(case.start))?;
    let end = motion.moments.last()?;
    if motion.stopped.is_some() || motion.work > LIGHT {
        return None;
    }
    let (place, velocity) = (row.state.position, row.state.velocity?);
    let halves = [place.x, place.y, velocity.x, velocity.y].map(|m| HALF * m.sigma);
    let mut squares = 0.0;
    for (k, half) in halves.into_iter().enumerate() {
        let mut moved = case.clone();
        let start = &mut moved.start;
        let number = match k {
            0 => &mut start.place.x,
            1 => &mut start.place.y,
            2 => &mut start.velocity.x,
            _ => &mut start.velocity.y,
        };
        *number += half;
        let ended = model.run(&moved, &[case.start.time, end.time]);
        let to = ended.moments.last().filter(|m| m.time == end.time)?;
        squares += to.place.distance(end.place).powi(2);
    }
    Some(squares.sqrt()).filter(|reach| *reach > 0.0)
}
