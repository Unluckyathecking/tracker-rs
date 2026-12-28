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

/// How long a whole turn took, on average over whole turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub period: Measured,
    pub frequency: Measured,
    /// How many were timed.
    pub turns: usize,
    /// Whether they all took as long. Not known from one.
    pub is_steady: Option<bool>,
}

/// One angle, and how fast it changes there if that is known.
struct Seen {
    time: f64,
    angle: Measured,
    velocity: Option<Measured>,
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
    /// Which clicks both were followed from, and which sides of a marked bounce they are on.
    /// The speed is not worked out across a new click or a bounce.
    runs: [(Option<u32>, usize); 2],
    /// Between the two sides of a bounce, where there is no speed.
    is_inside: bool,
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
                runs: [(at.run, at.part), (middle.run, middle.part)],
                is_inside: at.is_inside_bounce() || middle.is_inside,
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
            ends.push(Seen {
                time: pair.sample.time,
                angle,
                velocity,
            });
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
    part: usize,
    is_inside: bool,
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
                part: 0,
                is_inside: false,
                is_shared: true,
            }),
            Self::Moving(rows) => {
                let k = rows.binary_search_by_key(&row.frame, |r| r.frame).ok()?;
                let position = &rows[k].state.position;
                Some(Middle {
                    place: place(position),
                    cov: scatter(position),
                    run: rows[k].run,
                    part: rows[k].part,
                    is_inside: rows[k].is_inside_bounce(),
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
/// along the whole track, and speeds only between the same clicks and bounces.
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
        // Mostly there is one click, and nothing to work out again.
        let rates = if part[0].is_inside {
            Vec::new()
        } else if part.len() == pairs.len() {
            whole.turns.clone()
        } else {
            find(part).map_or_else(Vec::new, |found| found.turns)
        };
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

/// Times whole turns, from when the object is at the first angle to when it is there again.
/// A part of a turn is left out: where the turning is uneven, as in a circle that stands
/// upright, it takes more or less than its share of the time.
///
/// Nothing if there is no whole turn, or if it clearly turned back or stood still.
fn round(seen: &[Seen]) -> Option<Round> {
    let (first, last) = (seen.first()?, seen.last()?);
    let way = (last.angle.value - first.angle.value).signum();
    let gone = |at: &Seen| (at.angle.value - first.angle.value) * way;
    let turns = (gone(last) / TAU).floor() as usize;
    if turns == 0 {
        return None;
    }
    let mut furthest = first;
    for at in seen {
        let back = gone(furthest) - gone(at);
        if back <= 0.0 {
            furthest = at;
        } else if back > 3.0 * at.angle.sigma.hypot(furthest.angle.sigma) {
            return None;
        }
    }
    let mut times = vec![Measured::new(
        first.time,
        first.angle.sigma / speed(seen, 0)?,
    )];
    let mut k = 1;
    for turn in 1..=turns {
        let goal = turn as f64 * TAU;
        while gone(&seen[k]) < goal {
            k += 1;
        }
        times.push(passing(seen, k, |at| goal - gone(at))?);
    }
    let took = |from: usize, to: usize| {
        let (from, to) = (times[from], times[to]);
        Measured::new(to.value - from.value, from.sigma.hypot(to.sigma))
    };
    let is_as_long =
        |a: Measured, b: Measured| (a.value - b.value).abs() <= 3.0 * a.sigma.hypot(b.sigma);
    // Turn with turn, and the first half of them with the last for a slow change.
    let half = turns / 2;
    let is_steady = (turns > 1).then(|| {
        (1..turns).all(|k| is_as_long(took(k - 1, k), took(k, k + 1)))
            && is_as_long(took(0, half), took(turns - half, turns))
    });
    let all = took(0, turns);
    let part = all.sigma / all.value;
    let period = all.value / turns as f64;
    Some(Round {
        period: Measured::new(period, period * part),
        frequency: Measured::new(1.0 / period, part / period),
        turns,
        is_steady,
    })
}

/// When the object passed an angle between the points `k - 1` and `k`. `left` is how far it
/// still had to go at a point.
fn passing(seen: &[Seen], k: usize, left: impl Fn(&Seen) -> f64) -> Option<Measured> {
    let (a, b) = (&seen[k - 1], &seen[k]);
    let (to_go, over) = (left(a), -left(b));
    let part = to_go / (to_go + over);
    let gap = b.time - a.time;
    let (before, after) = (speed(seen, k - 1)?, speed(seen, k)?);
    let speed = f64::midpoint(before, after);
    // A straight line between two points misses the bend between them by up to this.
    let bend = (after - before).abs() * gap / 8.0;
    let sigma = a.angle.sigma.max(b.angle.sigma).hypot(bend);
    Some(Measured::new(a.time + part * gap, sigma / speed))
}

/// In radians a second, whichever way. Nothing where it may as well stand still.
fn speed(seen: &[Seen], k: usize) -> Option<f64> {
    let (a, b) = (
        &seen[k.saturating_sub(1)],
        &seen[(k + 1).min(seen.len() - 1)],
    );
    let time = b.time - a.time;
    let beside = Measured::new(
        (b.angle.value - a.angle.value) / time,
        a.angle.sigma.hypot(b.angle.sigma) / time,
    );
    // At the ends of a track, the fitted speed can be less sure than the points beside it.
    let fitted = seen[k].velocity.filter(|fit| fit.sigma < beside.sigma);
    let speed = fitted.unwrap_or(beside);
    (speed.value.abs() > 3.0 * speed.sigma).then_some(speed.value.abs())
}
