//! The motion of a model for the times of the clip, and how far it is from the points.

use super::model::{Made, corners, metres, other_unit, place_of};
use crate::model::{Kind, Session, Way};
use tracker_core::analysis::{Analysis, Row, Shift};
use tracker_core::geom::Point;
use tracker_core::predict::{Apart, Case, Model, Moment, Motion, Pair, Start, apart};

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
    /// that of a point and there is time to tell.
    pub reach: Option<f64>,
    /// It starts from a point, so that the ± of the start counts too.
    pub is_from_point: bool,
    /// Its numbers mean something else now; see [`Made::is_stale`].
    pub is_stale: bool,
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
        let errors = Errors::of(
            session.analysis(),
            (&model, &case, &motion),
            made.source(rows),
        );
        let mut pairs = Vec::new();
        for (row, at) in rows.iter().enumerate() {
            let time = at.state.time;
            let k = motion.moments.binary_search_by(|m| m.time.total_cmp(&time));
            if let (Ok(k), Some(point)) = (k, place_of(session, at)) {
                let pair = Pair {
                    point,
                    model: motion.moments[k].place,
                    sigma: errors.as_ref().and_then(|errors| errors.apart(row, k)),
                };
                pairs.push((at.frame, time, pair));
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
            reach: errors.and_then(|errors| errors.reach(motion.moments.len())),
            is_from_point: made.source(rows).is_some(),
            is_stale: made.is_stale(session),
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

/// What can put the model and the points apart if the model is right.
struct Errors<'a> {
    analysis: &'a Analysis,
    /// See [`Analysis::shared_errors`].
    shared: Vec<Vec<Shift>>,
    from: Option<Source>,
}

/// The point that the model starts from.
struct Source {
    row: usize,
    /// How far the model moves at each of its times, for each number of the start: its
    /// place across and up, and its speed across and up.
    turns: [Vec<Point>; 4],
}

impl Source {
    /// How far the model is off at one of its times if the start is.
    fn moved(&self, start: Shift, moment: usize) -> Option<Point> {
        let parts = start.0.iter().zip(&self.turns);
        let mut parts = parts.filter(|(by, _)| **by != 0.0);
        parts.try_fold(Point::default(), |sum, (by, turn)| {
            Some(sum + *turn.get(moment)? * *by)
        })
    }
}

impl<'a> Errors<'a> {
    /// Nothing if it cannot be told, or not in time.
    fn of(
        analysis: &'a Analysis,
        (model, case, motion): (&Model, &Case, &Motion),
        source: Option<&Row>,
    ) -> Option<Self> {
        let shared = analysis.shared_errors()?;
        let Some(source) = source else {
            return Some(Self {
                analysis,
                shared,
                from: None,
            });
        };
        if motion.work > LIGHT {
            return None;
        }
        let row = analysis.rows.iter().position(|row| row == source)?;
        let own = analysis.own_error(source);
        let times: Vec<f64> = motion.moments.iter().map(|m| m.time).collect();
        let turn = |k: usize| {
            // Moved by its whole error, in case the motion is not in proportion to it.
            let errors = shared.iter().map(|shifts| shifts[row]).chain([own]);
            let by = errors.map(|e| e.0[k].powi(2)).sum::<f64>().sqrt();
            if by == 0.0 {
                return Vec::new();
            }
            let mut moved = case.clone();
            let Start {
                place, velocity, ..
            } = &mut moved.start;
            *[&mut place.x, &mut place.y, &mut velocity.x, &mut velocity.y][k] += by;
            // If this one stops sooner, nothing is known about the times after that.
            let moved = model.run(&moved, &times).moments;
            let pairs = moved.iter().zip(&motion.moments);
            pairs
                .map(|(a, b)| (a.place - b.place) * by.recip())
                .collect()
        };
        let turns = std::array::from_fn(turn);
        Some(Self {
            analysis,
            shared,
            from: Some(Source { row, turns }),
        })
    }

    /// The standard uncertainty of how far the model is from a point.
    fn apart(&self, row: usize, moment: usize) -> Option<[f64; 2]> {
        let place = |shift: Shift| Point::new(shift.0[0], shift.0[1]);
        let mut parts = apiece(self.analysis.own_error(&self.analysis.rows[row]))[..2]
            .iter()
            .map(|own| place(*own))
            .collect::<Vec<_>>();
        match &self.from {
            // It cannot miss that one.
            Some(from) if from.row == row => return Some([0.0; 2]),
            Some(from) => {
                parts.extend(self.of_start(from, moment)?);
                for shifts in &self.shared {
                    parts.push(from.moved(shifts[from.row], moment)? - place(shifts[row]));
                }
            }
            None => parts.extend(self.shared.iter().map(|shifts| place(shifts[row]))),
        }
        Some(sizes(&parts))
    }

    /// What each error that only the start has does to the model.
    fn of_start(&self, from: &Source, moment: usize) -> Option<Vec<Point>> {
        let own = self.analysis.own_error(&self.analysis.rows[from.row]);
        let own = apiece(own).into_iter();
        own.map(|only| from.moved(only, moment)).collect()
    }

    /// How far the whole ± of the start moves the end of the model.
    fn reach(&self, moments: usize) -> Option<f64> {
        let from = self.from.as_ref()?;
        let end = moments.checked_sub(1)?;
        let mut parts = self.of_start(from, end)?;
        for shifts in &self.shared {
            parts.push(from.moved(shifts[from.row], end)?);
        }
        let [x, y] = sizes(&parts);
        Some(HALF * x.hypot(y)).filter(|reach| *reach > 0.0)
    }
}

/// Errors that have nothing to do with each other, one by one.
fn apiece(errors: Shift) -> [Shift; 4] {
    std::array::from_fn(|k| {
        let mut only = Shift::default();
        only.0[k] = errors.0[k];
        only
    })
}

/// How large separate errors are together, across and up.
fn sizes(parts: &[Point]) -> [f64; 2] {
    let along = |of: fn(&Point) -> f64| parts.iter().map(|p| of(p).powi(2)).sum::<f64>().sqrt();
    [along(|p| p.x), along(|p| p.y)]
}
