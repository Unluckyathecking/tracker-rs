//! Angles and how sure they are.
//!
//! The core gives the scatter from frame to frame. Three errors are added to it that all
//! frames share, and that no scatter shows: the click on the point, the click that the
//! object was followed from, and what the scale's rectangle or marks do to a direction.

use super::model::{About, centre_in};
use crate::model::Session;
use std::f64::consts::TAU;
use tracker_core::analysis::Row;
use tracker_core::bodies::{Body, Reference, Turn, Turning, turning, turning_followed};
use tracker_core::calibration::Mapping;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, Vector, place_widening};
use tracker_core::measure::{Place, Ruler};

/// Nearer to the point than this many standard errors, its direction is not known.
const CLEAR: f64 = 4.0;

/// In radians and seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub angle: Measured,
    pub velocity: Option<Measured>,
    pub acceleration: Option<Measured>,
}

/// Why a frame with the object has no angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    TooClose,
    /// The other object was not found there.
    NoCentre,
    /// There are too few points.
    TooFew,
}

/// How long a whole turn took, on average.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub period: Measured,
    pub frequency: Measured,
    pub turns: f64,
    pub is_steady: bool,
}

#[derive(Debug, Default)]
pub struct Work {
    /// One for each row of the analysis.
    pub rows: Vec<Result<At, Why>>,
    pub round: Option<Round>,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
    /// Whether something was followed, and not only clicked frame by frame.
    pub is_followed: bool,
}

/// A frame in which both are known.
struct Pair {
    /// Of the analysis.
    row: usize,
    sample: Sample,
    /// Which clicks both were followed from. The speed is not worked out across a new click.
    runs: [Option<u32>; 2],
    /// Standard error of the direction from the scale.
    scale: f64,
}

/// What one way of placing the point gives, by row.
type Turns = Vec<Option<Turn>>;

impl Work {
    pub fn of(session: &Session, about: About) -> Result<Self, String> {
        let project = session.project();
        let mapping = project.mapping().map_err(|why| why.to_string())?;
        let ruler = Ruler::new(project).map_err(|why| why.to_string())?;
        let click = project.calibration.click_error();
        let centre = Centre::of(session, about, &mapping)?;
        let rows = &session.analysis().rows;
        let mut work = Self::default();
        let mut pairs = Vec::new();
        let mut shared: f64 = 0.0;
        for (row, at) in rows.iter().enumerate() {
            let Some(middle) = centre.at(at) else {
                work.rows.push(Err(Why::NoCentre));
                continue;
            };
            let pixels = mark_of(session, at.frame).zip(centre_in(session, about, at.frame));
            let error = |pixel| mapping.covariance(pixel, Cov2::round(click)).sigma_max();
            let errors = pixels.map_or([0.0; 2], |(object, point)| [error(object), error(point)]);
            // The scatter of places put one by one already has the errors of their clicks.
            let own = if at.run.is_some() { errors[0] } else { 0.0 };
            let clicks = own.hypot(if middle.is_shared { errors[1] } else { 0.0 });
            let position = place(&at.state.position) - middle.place;
            let cov = scatter(&at.state.position) + middle.cov;
            let is_followed = at.run.is_some() || middle.run.is_some();
            let more = if is_followed { place_widening() } else { 1.0 };
            let least = clicks.hypot(more * cov.sigma_max());
            if position.length() <= 1.001 * CLEAR * least {
                work.rows.push(Err(Why::TooClose));
                continue;
            }
            work.rows.push(Err(Why::TooFew));
            work.is_followed |= is_followed;
            shared = shared.max(clicks);
            let scale = pixels.and_then(|(object, point)| {
                let exact = |pixel| Place {
                    pixel,
                    cov: Cov2::default(),
                };
                Some(ruler.tape(exact(point), exact(object)).ok()?.angle?.scale)
            });
            pairs.push(Pair {
                row,
                sample: Sample {
                    time: at.state.time,
                    position,
                    cov,
                },
                runs: [at.run, middle.run],
                scale: scale.unwrap_or(0.0),
            });
        }
        work.work_out(&pairs, shared, project.window);
        let close = work.rows.iter().filter(|row| **row == Err(Why::TooClose));
        let close = close.count();
        if close > 0 {
            let frames = if close == 1 {
                "frame has"
            } else {
                "frames have"
            };
            work.notes.insert(
                0,
                format!(
                    "{close} {frames} no angle, because the object is too close to the point \
                     to tell its direction."
                ),
            );
        }
        Ok(work)
    }

    /// `shared` is how far out the point may be from the object in every frame alike.
    fn work_out(&mut self, pairs: &[Pair], shared: f64, window: usize) {
        let solve = |by: Point| solve(pairs, by, window, self.is_followed);
        let Some((turns, whole)) = solve(Point::default()) else {
            return;
        };
        let moved = [Point::new(shared, 0.0), Point::new(0.0, shared)]
            .map(|by| solve(by).map_or_else(Vec::new, |(turns, _)| turns));
        let mut ends = Vec::new();
        for (k, pair) in pairs.iter().enumerate() {
            let Some(turn) = turns[k] else {
                continue;
            };
            let others = || moved.iter().filter_map(|turns| *turns.get(k)?);
            let wider = |now: Measured, off: &dyn Fn(&Turn) -> Option<f64>| {
                let off = others().filter_map(|other| off(&other)).map(|d| d * d);
                Measured::new(now.value, now.sigma.hypot(off.sum::<f64>().sqrt()))
            };
            let mut angle = wider(turn.angle, &|other| {
                let off = other.angle.value - turn.angle.value;
                Some(off - TAU * (off / TAU).round())
            });
            angle.sigma = angle.sigma.hypot(pair.scale);
            let velocity = turn.angular_velocity.map(|now| {
                wider(now, &|other| {
                    Some(other.angular_velocity?.value - now.value)
                })
            });
            let acceleration = turn.angular_acceleration.map(|now| {
                wider(now, &|other| {
                    Some(other.angular_acceleration?.value - now.value)
                })
            });
            ends.push((pair.sample.time, angle));
            self.rows[pair.row] = Ok(At {
                angle,
                velocity,
                acceleration,
            });
        }
        if whole.is_counted {
            self.round = round(&ends);
        }
        self.notes.extend(whole.notes);
    }
}

/// Where the point is, and how sure that is.
struct Middle {
    place: Point,
    cov: Cov2,
    run: Option<u32>,
    /// Whether its error is that of one click, the same in many frames.
    is_shared: bool,
}

enum Centre<'a> {
    Fixed(Point),
    Moving(&'a [Row]),
}

impl<'a> Centre<'a> {
    fn of(session: &'a Session, about: About, mapping: &Mapping) -> Result<Self, String> {
        let number = match about {
            About::Origin => return Ok(Self::Fixed(Point::default())),
            About::Place { at } => {
                let place = mapping.to_world(at);
                return if place.is_finite() {
                    Ok(Self::Fixed(place))
                } else {
                    Err("Nothing can be measured at this point. Choose another.".into())
                };
            }
            About::Object { number } => number,
        };
        if number == session.chosen_object().number {
            return Err("An object cannot turn about itself. Choose another point.".into());
        }
        let mut others = session.other_analyses();
        let other = others.find(|(object, _)| object.number == number);
        let (_, analysis) = other
            .ok_or("The object to turn about is gone or has no points. Choose another point.")?;
        Ok(Self::Moving(&analysis.rows))
    }

    fn at(&self, row: &Row) -> Option<Middle> {
        match self {
            Self::Fixed(place) => Some(Middle {
                place: *place,
                cov: Cov2::default(),
                run: None,
                is_shared: true,
            }),
            Self::Moving(rows) => {
                let k = rows.binary_search_by_key(&row.frame, |r| r.frame).ok()?;
                let position = &rows[k].state.position;
                Some(Middle {
                    place: place(position),
                    cov: scatter(position),
                    run: rows[k].run,
                    is_shared: rows[k].run.is_some(),
                })
            }
        }
    }
}

fn place(at: &Vector) -> Point {
    Point::new(at.x.value, at.y.value)
}

fn scatter(at: &Vector) -> Cov2 {
    Cov2 {
        xx: at.x.sigma.powi(2),
        xy: 0.0,
        yy: at.y.sigma.powi(2),
    }
}

fn mark_of(session: &Session, frame: usize) -> Option<Point> {
    super::model::mark(session, session.chosen_object().place, frame)
}

/// One entry for each pair, and what was found of all together. Whole turns are counted
/// along the whole track, and speeds only between the same clicks.
fn solve(pairs: &[Pair], by: Point, window: usize, followed: bool) -> Option<(Turns, Turning)> {
    let find = |pairs: &[Pair]| {
        let track = pairs.iter().map(|pair| Sample {
            position: pair.sample.position - by,
            ..pair.sample
        });
        // The mass does nothing to an angle.
        let body = Body::new("The object", Measured::new(1.0, 0.0), track.collect());
        let turning = if followed { turning_followed } else { turning };
        turning(&[body], 0, Reference::Place(Point::default()), window, 0.0).ok()
    };
    let whole = find(pairs)?;
    let mut turns = Turns::new();
    for part in pairs.chunk_by(|a, b| a.runs == b.runs) {
        let rates = find(part).map_or_else(Vec::new, |found| found.turns);
        turns.extend(part.iter().map(|pair| {
            let turn = at_time(&whole.turns, pair.sample.time)?;
            let rate = at_time(&rates, pair.sample.time);
            Some(Turn {
                angular_velocity: rate.and_then(|rate| rate.angular_velocity),
                angular_acceleration: rate.and_then(|rate| rate.angular_acceleration),
                ..*turn
            })
        }));
    }
    Some((turns, whole))
}

fn at_time(turns: &[Turn], time: f64) -> Option<&Turn> {
    let k = turns.binary_search_by(|turn| turn.time.total_cmp(&time));
    k.ok().map(|k| &turns[k])
}

/// From the first angle to the last, if there is a whole turn between them and it never
/// clearly turned back.
fn round(angles: &[(f64, Measured)]) -> Option<Round> {
    let (first, last) = (angles.first()?, angles.last()?);
    let turned = last.1.value - first.1.value;
    if turned.abs() < TAU {
        return None;
    }
    let mut furthest = first.1;
    for (_, angle) in angles {
        let on = (angle.value - furthest.value) * turned.signum();
        if on > 0.0 {
            furthest = *angle;
        } else if -on > 3.0 * angle.sigma.hypot(furthest.sigma) {
            return None;
        }
    }
    let rate = |from: &(f64, Measured), to: &(f64, Measured)| {
        let time = to.0 - from.0;
        Measured::new(
            (to.1.value - from.1.value).abs() / time,
            from.1.sigma.hypot(to.1.sigma) / time,
        )
    };
    let all = rate(first, last);
    let half = f64::midpoint(first.0, last.0);
    let middle = angles.partition_point(|(time, _)| *time < half);
    let middle = angles
        .get(middle)
        .filter(|at| at.0 > first.0 && at.0 < last.0)?;
    let halves = [rate(first, middle), rate(middle, last)];
    let changed = (halves[1].value - halves[0].value).abs();
    let is_steady = changed <= 3.0 * halves[0].sigma.hypot(halves[1].sigma);
    let part = all.sigma / all.value;
    let (period, frequency) = (TAU / all.value, all.value / TAU);
    Some(Round {
        period: Measured::new(period, period * part),
        frequency: Measured::new(frequency, frequency * part),
        turns: turned.abs() / TAU,
        is_steady,
    })
}
