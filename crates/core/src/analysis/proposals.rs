//! Moments when an object may have bounced or been knocked, for the user to accept or not.
//!
//! Around each moment, two parabolas that need not meet are compared with one smooth curve
//! with just as many numbers in it. A swing or a turn is smooth, and the one curve fits better.
//! At a bounce only the two parabolas fit. What is left is worked out just as it would be if
//! it were marked, and kept only if the velocity jumps by much more than its uncertainty.

use super::bounces;
use super::runs::{Point, used};
use crate::calibration::CalibrationError;
use crate::geom::Measured;
use crate::measure::Ruler;
use crate::project::{Bounce, MOST_BOUNCES, Project, TrackedObject, part_of};
use std::ops::Range;

/// Most points to use on each side, and fewest.
const SIDE: usize = 7;
const LEAST_SIDE: usize = 4;
/// Numbers in two parabolas, and in the one curve.
const NUMBERS: usize = 6;
/// Points that the object may be touching something in.
const LONGEST: usize = 2;
/// Seconds that it may last at most, if there are points in it. A push of a hand takes longer,
/// and with few frames it could be over within as many points.
const QUICK: f64 = 0.06;
/// How rarely chance alone may make two parabolas fit so much better.
const BY_CHANCE: f64 = 1e-4;
/// A bounce between two points is taken over a longer one, unless that fits this much better.
const BETTER: f64 = 3.0;
/// No track is free of error, even one that never moves.
const LEAST: f64 = 0.1;
/// Two parabolas that leave this many times more than usual are not right either. Something
/// else happened as well, such as another bounce.
const POOR: f64 = 10.0;
/// How many points a mark can be off for the right place to be told.
const OFF: usize = 3;
/// How many times its 95 % uncertainty the jump in velocity must be.
const MUCH: f64 = 3.0;

/// A moment to look at. Nothing is changed by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proposal {
    pub bounce: Bounce,
    /// How much the velocity changes there.
    pub jump: Measured,
    /// The mark that is a little off, if this is where it should be.
    pub instead_of: Option<Bounce>,
}

impl Project {
    /// Where an object may have bounced or been knocked, in order of time, besides where it is
    /// already marked. This takes a while for a long clip, so don't ask at every picture that
    /// is drawn.
    ///
    /// If a mark is a few points off, the right place is proposed instead of it. A gentle
    /// bounce can be missed, and so can one with fewer than four points on a side.
    pub fn propose_bounces(
        &self,
        object: &TrackedObject,
    ) -> Result<Vec<Proposal>, CalibrationError> {
        let mapping = self.mapping()?;
        let points = used(self, object, &mapping).points;
        let room = MOST_BOUNCES.saturating_sub(object.bounces.len());
        let mut search = Search::new(&points, &object.bounces);
        let new = search.run(room);
        let moved: Vec<(Bounce, Bounce)> = object
            .bounces
            .iter()
            .filter_map(|mark| Some((*mark, search.moved(*mark, &object.bounces)?)))
            .collect();
        let instead_of = |bounce: &Bounce| {
            let mut moved = moved.iter();
            moved.find(|(_, to)| to == bounce).map(|(from, _)| *from)
        };
        let mut trial = object.clone();
        trial
            .bounces
            .retain(|mark| moved.iter().all(|(from, _)| from != mark));
        for bounce in new.iter().chain(moved.iter().map(|(_, to)| to)) {
            if trial.bounces.iter().all(|other| bounce.is_clear_of(*other)) {
                trial.bounces.push(*bounce);
            }
        }
        trial.bounces.sort_unstable();
        let found = bounces::of(self, &trial, &mapping);
        let proposal = |(bounce, found): (&Bounce, bounces::Found)| {
            let jump = found.jump()?;
            let is_large = jump.value - found.gradual() > MUCH * 1.96 * jump.sigma;
            // If the place jumps as well, something else was followed from there on.
            let is_one = is_large && !found.is_apart && !object.bounces.contains(bounce);
            is_one.then_some(Proposal {
                bounce: *bounce,
                jump,
                instead_of: instead_of(bounce),
            })
        };
        let all = trial.bounces.iter().zip(found);
        let mut proposals: Vec<Proposal> = all.filter_map(proposal).collect();
        self.widen_by_scale(&mut proposals, &trial)?;
        Ok(proposals)
    }
}

impl Project {
    /// Add the error of the scale. It says nothing about whether there was a bounce, so this
    /// comes after that is decided.
    fn widen_by_scale(
        &self,
        proposals: &mut [Proposal],
        trial: &TrackedObject,
    ) -> Result<(), CalibrationError> {
        if proposals.is_empty() {
            return Ok(());
        }
        if let Some(part) = self.calibration.scale_uncertainty() {
            for Proposal { jump, .. } in proposals {
                jump.sigma = jump.sigma.hypot(part * jump.value);
            }
            return Ok(());
        }
        let ruler = Ruler::new(self)?;
        let (nudged, share) = ruler.doubts();
        for pair in nudged {
            let [up, down] = pair
                .each_ref()
                .map(|mapping| bounces::of(self, trial, mapping));
            for Proposal { bounce, jump, .. } in &mut *proposals {
                let Some(k) = trial.bounces.iter().position(|mark| mark == bounce) else {
                    continue;
                };
                // Without a jump when the marks move, it could be anything.
                let moved = up[k].jump().zip(down[k].jump());
                let by = moved.map_or(jump.value, |(a, b)| (a.value - b.value) * share);
                jump.sigma = jump.sigma.hypot(by);
            }
        }
        Ok(())
    }
}

/// How well both kinds of curve fit about a moment, for each number to spare.
#[derive(Clone, Copy)]
struct Match {
    /// Points on the two sides next to it.
    sides: (usize, usize),
    parted: f64,
    smooth: f64,
    spare: f64,
}

struct Search<'a> {
    points: &'a [Point],
    /// The part of the motion that each point is in, then the bounces found before it.
    parts: Vec<(usize, usize)>,
    /// What a good fit leaves.
    usual: f64,
}

impl<'a> Search<'a> {
    fn new(points: &'a [Point], bounces: &[Bounce]) -> Self {
        let part = |p: &Point| (part_of(bounces, p.frame), 0);
        Self {
            points,
            parts: points.iter().map(part).collect(),
            usual: LEAST * LEAST,
        }
    }

    fn run(&mut self, most: usize) -> Vec<Bounce> {
        let n = self.points.len();
        let mut all: Vec<Option<Match>> = (0..n).map(|k| self.between(k, 0)).collect();
        let mut left: Vec<f64> = all
            .iter()
            .flatten()
            .map(|m| m.parted.min(m.smooth))
            .collect();
        left.sort_by(f64::total_cmp);
        // Not the median: quick bounces can spoil more than half.
        if let Some(usual) = left.get(left.len() / 4) {
            self.usual = usual.max(self.usual);
        }
        for (k, best) in all.iter_mut().enumerate() {
            *best = self.best(k);
        }
        let mut found = Vec::new();
        while found.len() < most {
            let clearest = all.iter().flatten().max_by(|a, b| {
                let clear = |m: &Match| self.gain(m);
                clear(a).total_cmp(&clear(b))
            });
            let Some(chosen) = clearest.map(|m| self.shortest(*m)) else {
                break;
            };
            let (a, b) = chosen.sides;
            found.push(Bounce {
                before: self.points[a].frame,
                after: self.points[b].frame,
            });
            for (_, part) in &mut self.parts[a + 1..b] {
                *part += 1;
            }
            for (_, part) in &mut self.parts[b..] {
                *part += 2;
            }
            let near = 2 * SIDE + LONGEST + 1;
            let from = a.saturating_sub(near);
            for (k, best) in all[..(b + near).min(n)].iter_mut().enumerate().skip(from) {
                *best = self.best(k);
            }
        }
        found
    }

    /// Where a mark should be instead, if it is a few points off.
    fn moved(&self, mark: Bounce, bounces: &[Bounce]) -> Option<Bounce> {
        let k = self
            .points
            .partition_point(|p| p.frame <= mark.before)
            .checked_sub(1)?;
        let next = self.points.partition_point(|p| p.frame < mark.after);
        let near = SIDE + OFF;
        let from = k.saturating_sub(near);
        let points = &self.points[from..(next + near).min(self.points.len())];
        let others: Vec<Bounce> = bounces.iter().copied().filter(|b| *b != mark).collect();
        let about = Self {
            usual: self.usual,
            ..Self::new(points, &others)
        };
        let here = about.between(k - from, next - k - 1)?;
        let right = (k - from).saturating_sub(OFF)..(next - from + OFF).min(points.len());
        let right = right.filter_map(|k| about.between(k, 0));
        let right = right
            .filter(|m| about.is_clear(m))
            .min_by(|x, y| x.parted.total_cmp(&y.parted))?;
        let is_off = here.parted > POOR * self.usual.max(right.parted);
        let (a, b) = right.sides;
        is_off.then(|| Bounce {
            before: points[a].frame,
            after: points[b].frame,
        })
    }

    /// How many times worse the smooth curve fits.
    fn gain(&self, m: &Match) -> f64 {
        m.smooth / m.parted.max(self.usual)
    }

    fn is_clear(&self, m: &Match) -> bool {
        m.parted < POOR * self.usual && self.gain(m) > BY_CHANCE.powf(-2.0 / m.spare)
    }

    /// The clearest bounce that starts after a point, if any is clear.
    fn best(&self, k: usize) -> Option<Match> {
        let all = (0..=LONGEST).filter_map(|within| self.between(k, within));
        all.filter(|m| self.is_clear(m))
            .max_by(|a, b| self.gain(a).total_cmp(&self.gain(b)))
    }

    /// The shortest bounce about there that fits as well, and of those the one that fits best.
    /// The clearest can be one point off.
    fn shortest(&self, clearest: Match) -> Match {
        let (a, b) = clearest.sides;
        let left = |m: &Match| m.parted;
        for within in 0..b - a {
            let about = a.saturating_sub(1)..(b + 1 - within).min(self.points.len());
            let about = about.filter_map(|k| self.between(k, within));
            let best = about
                .filter(|m| self.is_clear(m))
                .min_by(|x, y| left(x).total_cmp(&left(y)));
            let enough = BETTER * left(&clearest).max(self.usual);
            if let Some(best) = best.filter(|m| left(m) < enough) {
                return best;
            }
        }
        clearest
    }

    /// Both kinds of curve about a moment after a point, with so many points in it.
    fn between(&self, k: usize, within: usize) -> Option<Match> {
        let next = k + 1 + within;
        let last = self.points.get(next)?;
        if within > 0 && last.sample.time - self.points[k].sample.time > QUICK {
            return None;
        }
        // Nothing marked or found already may lie in between.
        if self.parts[k] != self.parts[next] {
            return None;
        }
        let alike =
            |i: usize, to: &Point, part| self.points[i].run == to.run && self.parts[i] == part;
        let first = &self.points[k];
        let from = (0..=k).rev().take(SIDE);
        let from = from
            .take_while(|i| alike(*i, first, self.parts[k]))
            .last()?;
        let to = (next..self.points.len()).take(SIDE);
        let to = to
            .take_while(|i| alike(*i, last, self.parts[next]))
            .last()?;
        let (before, after) = (from..k + 1, next..to + 1);
        if before.len().min(after.len()) < LEAST_SIDE {
            return None;
        }
        let spare = (2 * (before.len() + after.len() - NUMBERS)) as f64;
        let parted = self.left_over(std::slice::from_ref(&before), NUMBERS / 2)
            + self.left_over(std::slice::from_ref(&after), NUMBERS / 2);
        Some(Match {
            sides: (k, next),
            parted: parted / spare,
            smooth: self.left_over(&[before, after], NUMBERS) / spare,
            spare,
        })
    }

    /// Sum of squares that a polynomial with so many numbers leaves of these points, in their
    /// stated errors, along both axes. Its powers of time are made to share nothing one by one
    /// (Gram and Schmidt), so nothing has to be solved.
    fn left_over(&self, ranges: &[Range<usize>], numbers: usize) -> f64 {
        const MOST: usize = 2 * SIDE;
        let points = || {
            ranges
                .iter()
                .cloned()
                .flatten()
                .map(|i| &self.points[i].sample)
        };
        let n = points().count();
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in points() {
            (low, high) = (low.min(p.time), high.max(p.time));
        }
        let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0);
        let (mut time, mut weight) = ([0.0; MOST], [0.0; MOST]);
        let mut left = [[0.0; MOST]; 2];
        let base = points().next().map(|p| p.position).unwrap_or_default();
        for (i, p) in points().enumerate() {
            time[i] = (p.time - middle) / half;
            weight[i] = p.cov.sigma_max().max(f64::MIN_POSITIVE).recip();
            left[0][i] = (p.position.x - base.x) * weight[i];
            left[1][i] = (p.position.y - base.y) * weight[i];
        }
        let dot = |a: &[f64; MOST], b: &[f64; MOST]| -> f64 {
            a[..n].iter().zip(&b[..n]).map(|(a, b)| a * b).sum()
        };
        let mut powers: Vec<[f64; MOST]> = Vec::with_capacity(numbers);
        for power in 0..numbers {
            let mut now = [0.0; MOST];
            for i in 0..n {
                now[i] = weight[i] * time[i].powi(power as i32);
            }
            // Twice, as rounding leaves a little the first time.
            for earlier in powers.iter().chain(&powers) {
                let share = dot(&now, earlier);
                for i in 0..n {
                    now[i] -= share * earlier[i];
                }
            }
            let size = dot(&now, &now).sqrt();
            now[..n].iter_mut().for_each(|value| *value /= size);
            for along in &mut left {
                let share = dot(along, &now);
                for i in 0..n {
                    along[i] -= share * now[i];
                }
            }
            powers.push(now);
        }
        left.iter().map(|along| dot(along, along)).sum()
    }
}
