//! How fast an object was just before and just after each bounce or knock that was marked.
//!
//! Each side has its own curve through its own points, carried on to the moment of the bounce.
//! That moment is where the two curves meet, as an object can change its speed at once but not
//! its place.

use super::runs::{Motion, Point, motions, used};
use super::{Analysis, UNLIKELY, click_error};
use crate::calibration::Mapping;
use crate::geom::Measured;
use crate::kinematics::Vector;
use crate::project::{Bounce, Project, TrackedObject, is_inside, part_of};
use thiserror::Error;

/// A speed has to be this many standard errors from zero for a ratio with it.
const CLEAR: f64 = 4.0;
/// In a vertical bounce the sideways velocity changes by no more than this part of what the
/// vertical one does. Friction with the ground seldom changes it by more than half.
const SIDEWAYS: f64 = 0.6;
/// Times to look again where the curves meet, each time nearer to it.
const LOOKS: usize = 3;

/// One marked bounce or knock.
#[derive(Clone, Debug, PartialEq)]
pub struct AtBounce {
    pub mark: Bounce,
    /// When it was, counted as [`Row::state`](super::Row::state) is. None if no points show it.
    pub time: Option<Measured>,
    /// The velocity just before and just after, with the whole of its uncertainty. None for a
    /// side with too few points near the bounce.
    pub before: Result<Vector, NoSpeed>,
    pub after: Result<Vector, NoSpeed>,
    /// How fast it was just before and just after. The error of the scale stretches both parts
    /// of a velocity together, so this has to be asked for and not worked out from them.
    pub speeds: [Option<Measured>; 2],
    /// The same without the error of the scale, for a sum that gets it as a whole.
    pub speeds_without_scale: [Option<Measured>; 2],
    /// The vertical speed after a vertical bounce over that before it. The error of a scale
    /// that is one length cancels in it.
    pub ratio: Result<Measured, NoRatio>,
    /// The curves of both sides are not in one place at any time between the two frames, so
    /// the mark may be in the wrong place.
    pub is_apart: bool,
    /// Points between the two sides. With any, the object may have touched something for a
    /// while, so the bounce could have been at any moment of the mark.
    pub inside: usize,
}

/// Why there is no speed on a side of a bounce.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum NoSpeed {
    #[error("not known, with fewer than 3 points on that side.")]
    TooFew,
    #[error("not known, as the points on that side are too far from the bounce.")]
    TooFar,
}

/// Why a bounce has no ratio of speeds.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum NoRatio {
    #[error("The ratio of the speeds needs a speed on both sides.")]
    OneSide,
    #[error("The ratio is only for a vertical bounce, where y turns round.")]
    NotVertical,
    #[error("The vertical speeds are too uncertain for a ratio.")]
    TooUncertain,
}

/// The motion of one side at the bounce. The velocity has only the error of its points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    velocity: Vector,
    acceleration: Vector,
    /// Standard error of the moment that this is for.
    late: f64,
}

/// A bounce in real units, without the error of the scale.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Found {
    pub mark: Bounce,
    time: Option<Measured>,
    sides: [Option<Side>; 2],
    /// Whether each side has points enough for a speed, if not here.
    has_curve: [bool; 2],
    inside: usize,
    /// One moment serves both sides, so its error moves both.
    is_one_moment: bool,
    /// Time from the last frame before it to the first after it.
    lasts: f64,
    pub is_apart: bool,
}

impl Side {
    /// The velocity with the error that the moment gives it.
    fn whole(&self) -> Vector {
        let with =
            |v: Measured, a: Measured| Measured::new(v.value, v.sigma.hypot(a.value * self.late));
        Vector {
            x: with(self.velocity.x, self.acceleration.x),
            y: with(self.velocity.y, self.acceleration.y),
        }
    }
}

impl Found {
    /// How much the velocity changes.
    pub fn jump(&self) -> Option<Measured> {
        let [Some(before), Some(after)] = self.sides.map(|side| side.map(|side| side.whole()))
        else {
            return None;
        };
        let change =
            |a: Measured, b: Measured| Measured::new(b.value - a.value, a.sigma.hypot(b.sigma));
        let change = Vector {
            x: change(before.x, after.x),
            y: change(before.y, after.y),
        };
        Some(change.magnitude())
    }

    /// How much of a jump could be a change of acceleration somewhere between the points beside
    /// it, as when something is let go.
    pub fn gradual(&self) -> f64 {
        let [Some(before), Some(after)] = self.sides else {
            return 0.0;
        };
        let change = |a: Measured, b: Measured| {
            let chance = 2.0 * a.sigma.hypot(b.sigma);
            ((b.value - a.value).abs() - chance).max(0.0)
        };
        let x = change(before.acceleration.x, after.acceleration.x);
        let y = change(before.acceleration.y, after.acceleration.y);
        x.hypot(y) * self.lasts
    }

    /// With only the errors of the points and the moment.
    fn ratio(&self) -> Result<Measured, NoRatio> {
        let [Some(before), Some(after)] = self.sides else {
            return Err(NoRatio::OneSide);
        };
        let (from, to) = (before.whole(), after.whole());
        let turns = from.y.value * to.y.value < 0.0;
        let sideways = (to.x.value - from.x.value).abs();
        let error = UNLIKELY * from.x.sigma.hypot(to.x.sigma);
        if !turns || sideways > SIDEWAYS * (to.y.value - from.y.value).abs() + error {
            return Err(NoRatio::NotVertical);
        }
        if [from.y, to.y]
            .iter()
            .any(|v| v.value.abs() < CLEAR * v.sigma)
        {
            return Err(NoRatio::TooUncertain);
        }
        let ratio = -to.y.value / from.y.value;
        // The speed may be nearer to zero than was found, and its error a larger part of it then.
        let least = |v: Measured| (v.value.abs() - v.sigma) * v.value.signum();
        let own = |side: &Side| side.velocity.y.sigma / least(side.whole().y);
        // How much a later moment would change each speed, as a part of it. In a fall it makes
        // one larger and the other smaller, so the errors add up in the ratio.
        let late = |side: &Side| side.acceleration.y.value * side.late / least(side.whole().y);
        let late = if self.is_one_moment {
            late(&after) - late(&before)
        } else {
            // The two moments can be any in the mark, and in the worst case both errors go
            // the same way.
            late(&after).abs() + late(&before).abs()
        };
        let error = own(&before).hypot(own(&after)).hypot(late);
        Ok(Measured::new(ratio, ratio * error))
    }
}

/// What each bounce of an object shows, in order.
pub(super) fn found(
    object: &TrackedObject,
    points: &[Point],
    motions: &[Motion],
    mapping: &Mapping,
) -> Vec<Found> {
    let bounces = object.bounces.iter();
    let sides = |mark: &Bounce| [mark.before, mark.after].map(|f| part_of(&object.bounces, f));
    bounces
        .map(|mark| at(*mark, sides(mark), points, motions, mapping))
        .collect()
}

/// As [`found`], for an object of a project as it might be.
pub(super) fn of(project: &Project, object: &TrackedObject, mapping: &Mapping) -> Vec<Found> {
    let used = used(project, object, mapping);
    let motions = motions(project, object, &used.points);
    found(object, &used.points, &motions, mapping)
}

fn at(
    mark: Bounce,
    parts: [usize; 2],
    points: &[Point],
    motions: &[Motion],
    mapping: &Mapping,
) -> Found {
    let nothing = Found {
        mark,
        time: None,
        sides: [None, None],
        has_curve: parts.map(|part| motions.iter().any(|motion| motion.has_curve(part))),
        inside: 0,
        is_one_moment: true,
        lasts: 0.0,
        is_apart: false,
    };
    let times = [mark.before, mark.after].map(|frame| time_of(points, frame));
    let [Some(from), Some(to)] = times else {
        return nothing;
    };
    let side = |k: usize, time: f64| {
        let found = motions
            .iter()
            .filter_map(|motion| motion.beyond(parts[k], time));
        let away = |point: &Point| (point.sample.time - time).abs();
        found.min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
    };
    let inside = points.partition_point(|p| p.frame <= mark.before)
        ..points.partition_point(|p| p.frame < mark.after);
    if !inside.is_empty() {
        // It may have touched something for a while, and nobody knows when that began or ended,
        // so each side ends at any moment of the mark.
        let (middle, late) = somewhere((from, to));
        let sides = [0, 1].map(|k| {
            let ([_, velocity, acceleration], _) = side(k, middle)?;
            Some(Side {
                velocity,
                acceleration,
                late,
            })
        });
        return Found {
            time: Some(Measured::new(middle, late)),
            sides,
            inside: inside.len(),
            is_one_moment: false,
            lasts: to - from,
            ..nothing
        };
    }
    let (middle, widest) = somewhere((from, to));
    let mut moment = Measured::new(middle, widest);
    let mut is_apart = false;
    for _ in 0..LOOKS {
        let (Some(before), Some(after)) = (side(0, moment.value), side(1, moment.value)) else {
            break;
        };
        let shares_click = before.1.run.is_some() && before.1.run == after.1.run;
        let clicks = [before.1, after.1].map(|point| match point.run {
            Some(_) if !shares_click => click_error(mapping, &point.mark),
            _ => Vector::default(),
        });
        let along = |of: fn(Vector) -> Measured| {
            let [place, speed] = [0, 1].map(|k| (of(before.0[k]), of(after.0[k])));
            let clicks = of(clicks[0]).sigma.hypot(of(clicks[1]).sigma);
            // What could be chance in the change of speed says nothing about when.
            let change = speed.1.value - speed.0.value;
            let chance = speed.0.sigma.hypot(speed.1.sigma);
            let clear = (1.0 - (chance / change).powi(2)).max(0.0);
            let weight = place.0.sigma.hypot(place.1.sigma).hypot(clicks).powi(-2);
            let weight = if weight.is_finite() && clear > 0.0 {
                weight * clear
            } else {
                0.0
            };
            let apart = place.1.value - place.0.value;
            [-apart * change * weight, change * change * weight]
        };
        let (x, y) = (along(|v| v.x), along(|v| v.y));
        let [later, sure] = [x[0] + y[0], x[1] + y[1]];
        if !(sure > 0.0 && later.is_finite() && sure.is_finite()) {
            break;
        }
        let meet = moment.value + later / sure;
        let error = sure.sqrt().recip();
        is_apart = (meet - middle).abs() > (to - from) / 2.0 + UNLIKELY * error;
        if is_apart {
            moment = Measured::new(middle, widest);
            break;
        }
        // It is known to lie between the frames too.
        let known = widest.powi(-2);
        let both = sure + known;
        let best = (sure * meet + known * middle) / both;
        moment = Measured::new(best.clamp(from, to), both.sqrt().recip());
    }
    let sides = [0, 1].map(|k| {
        let ([_, velocity, acceleration], _) = side(k, moment.value)?;
        Some(Side {
            velocity,
            acceleration,
            late: moment.sigma,
        })
    });
    Found {
        time: Some(moment),
        sides,
        lasts: to - from,
        is_apart,
        ..nothing
    }
}

/// The middle of a stretch of time, and the standard error if it could be anywhere in it.
fn somewhere((from, to): (f64, f64)) -> (f64, f64) {
    ((from + to) / 2.0, (to - from) / 12f64.sqrt())
}

/// The time of a frame, by the points around it if it has none. None outside of them.
fn time_of(points: &[Point], frame: usize) -> Option<f64> {
    let next = points.partition_point(|p| p.frame < frame);
    let b = points.get(next)?;
    if b.frame == frame {
        return Some(b.sample.time);
    }
    let a = points.get(next.checked_sub(1)?)?;
    let part = (frame - a.frame) as f64 / (b.frame - a.frame) as f64;
    Some(a.sample.time + part * (b.sample.time - a.sample.time))
}

/// Of the frames before a contact and of those after it, the ones next to it that no marked
/// bounce of either object parts from it. Those inside a mark belong to neither side.
pub fn beside_contact<'a>(
    objects: [&Analysis; 2],
    [before, after]: [&'a [usize]; 2],
) -> [&'a [usize]; 2] {
    let parts = |frame: &usize| {
        objects.map(|object| {
            let rows = &object.rows;
            let at = rows.binary_search_by_key(frame, |row| row.frame);
            at.map_or(0, |at| rows[at].part)
        })
    };
    let is_on_a_side = |frame: &usize| !parts(frame).into_iter().any(is_inside);
    let last = before.iter().rposition(is_on_a_side);
    let before = last.map_or(&[][..], |last| {
        let near = parts(&before[last]);
        let from = before.partition_point(|frame| parts(frame) < near);
        &before[from..=last]
    });
    let first = after.iter().position(is_on_a_side);
    let after = first.map_or(&[][..], |first| {
        let near = parts(&after[first]);
        let after = &after[first..];
        &after[..after.partition_point(|frame| parts(frame) == near)]
    });
    [before, after]
}

impl Analysis {
    /// What each marked bounce shows, in order. With no point between the two sides it assumes
    /// that the bounce took no time. It always assumes the object moved smoothly on each side right up to it.
    pub fn bounces(&self) -> Vec<AtBounce> {
        let bounces = self.bounces.iter().enumerate();
        bounces.map(|(k, found)| self.at_bounce(k, found)).collect()
    }

    fn at_bounce(&self, k: usize, found: &Found) -> AtBounce {
        let own = |side: usize, of: fn(Vector) -> Measured| Some(of(found.sides[side]?.whole()));
        let speed = |side: usize, of: fn(Vector) -> Measured| {
            let own = own(side, of)?;
            let moved =
                |moved: &Analysis| Some(of(moved.bounces.get(k)?.sides[side]?.velocity).value);
            Some(self.with_scale(own, 1, &self.marked.each(moved)?))
        };
        let side = |side: usize| {
            let (x, y) = (speed(side, |v| v.x), speed(side, |v| v.y));
            let velocity = x.zip(y).map(|(x, y)| Vector { x, y });
            velocity.ok_or(match found.has_curve[side] {
                true => NoSpeed::TooFar,
                false => NoSpeed::TooFew,
            })
        };
        let ratio = found.ratio().and_then(|own| {
            let moved = |moved: &Analysis| Some(moved.bounces.get(k)?.ratio().ok()?.value);
            let moved = self.marked.each(moved).ok_or(NoRatio::TooUncertain)?;
            // It has no length in it, so one scale for all cancels.
            Ok(self.with_scale(own, 0, &moved))
        });
        AtBounce {
            mark: found.mark,
            time: found.time,
            before: side(0),
            after: side(1),
            speeds: [0, 1].map(|side| speed(side, Vector::magnitude)),
            speeds_without_scale: [0, 1].map(|side| own(side, Vector::magnitude)),
            ratio,
            is_apart: found.is_apart,
            inside: found.inside,
        }
    }
}
