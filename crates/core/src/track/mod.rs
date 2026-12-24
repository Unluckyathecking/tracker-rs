//! Following one object from picture to picture.
//!
//! Predict, search by normalised cross-correlation, refine by least squares
//! (Lucas and Kanade 1981; Baker and Matthews 2004), and refuse when unsure.

mod crop;
mod find;
mod kernel;
mod pattern;
mod view;

pub use find::{MAX_RADIUS, MIN_RADIUS, Object};

use crate::geom::{Cov2, Point};
use crate::image::Yuv;
use crop::{Crop, Region};
use std::fmt;
use view::{Match, Pose, View};

/// Where the object was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    pub centre: Point,
    /// From how well the two pictures match. It tends to be low by a factor of two
    /// or three, because scenery behind the rim misleads evenly, so derivatives
    /// and fits rescale it to the scatter they see. It leaves out errors shared by
    /// the whole track, such as scenery in the clicked view (about 0.02 px in
    /// tests) or a click off the centre of something that turns.
    pub cov: Cov2,
    /// Likeness to what was clicked or seen lately. 1 is identical.
    pub score: f64,
    /// Turn since the click in radians, clockwise as seen.
    pub angle: f64,
    /// Size compared with the click.
    pub size: f64,
}

impl Fix {
    fn pose(&self) -> Pose {
        Pose {
            centre: self.centre,
            angle: self.angle,
            size: self.size,
        }
    }
}

/// Why no position is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    Unlike,
    Ambiguous,
    Edge,
    Vague,
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unlike => "Nothing here looks enough like the object.",
            Self::Ambiguous => "Two places look equally like the object.",
            Self::Edge => "The object is at the edge of the picture.",
            Self::Vague => "The object is too faint to place within a pixel.",
        })
    }
}

/// Likeness needed close to where the object should be, and anywhere else.
const ALIKE: f64 = 0.75;
const VERY_ALIKE: f64 = 0.85;

/// Above this the first view is trusted without asking the recent one.
const CLOSE_TO_ANCHOR: f64 = 0.9;

/// Below this the look has begun to change, so take a new view while the match is
/// still good.
const CHANGING: f64 = 0.95;

/// A recent view must still be this much like the first one, or something else
/// may have been learnt.
const STILL_THE_OBJECT: f64 = 0.6;

/// Two places closer in score than this cannot be told apart.
const TOO_CLOSE: f64 = 0.03;

/// Fastest change of size believed, as a fraction per picture. Something hiding
/// part of the object can look like a faster one.
const RESIZING: f64 = 0.05;

/// Worst standard uncertainty accepted, in pixels.
const MAX_SIGMA: f64 = 1.0;

/// A view, and how the followed point sits in it.
struct Look {
    view: View,
    /// From the middle of the view to the point.
    offset: Point,
    angle: f64,
    size: f64,
    cov: Cov2,
}

impl Look {
    fn take(image: &Yuv, object: &Object, fix: &Fix) -> Option<Self> {
        let radius = object.radius * fix.size;
        let view = View::new(image, object.plane, fix.centre, radius)?;
        Some(Self {
            offset: fix.centre - view.middle(),
            view,
            angle: fix.angle,
            size: fix.size,
            cov: fix.cov,
        })
    }

    /// How the view would be posed with the object as given.
    fn posed(&self, object: Pose) -> Pose {
        let (angle, size) = (object.angle - self.angle, object.size / self.size);
        Pose {
            centre: object.centre - self.offset.rotated(angle) * size,
            angle,
            size,
        }
    }

    fn read(&self, found: Match) -> Fix {
        Fix {
            centre: found.pose.place(self.offset),
            cov: found.cov + self.cov,
            score: found.score,
            angle: self.angle + found.pose.angle,
            size: self.size * found.pose.size,
        }
    }

    /// Good matches near where the object should be, in no order.
    fn matches(&self, crops: &[Crop], near: Pose, reach: f64) -> Vec<Fix> {
        // Correlation on coarse pixels is only a guide, so refine any close rival.
        const RIVAL: f64 = 0.2;
        let from = self.posed(near);
        let candidates = self.view.search(crops, from, reach);
        let best = candidates.first().map_or(0.0, |c| c.score);
        candidates
            .iter()
            .filter(|c| c.score > best - RIVAL)
            .filter_map(|c| {
                let centre = c.centre;
                self.view.refine(crops, Pose { centre, ..from })
            })
            .map(|m| self.read(m))
            .collect()
    }

    /// The best match, preferring near to far, unless another is as good.
    fn find(&self, crops: &[Crop], near: Pose, reach: f64) -> Result<Fix, Miss> {
        const FAR_COST: f64 = 0.1;
        let worth = |f: &Fix| {
            let far = (f.centre.distance(near.centre) / reach).min(1.0);
            f.score - FAR_COST * far * far
        };
        let mut fixes = self.matches(crops, near, reach);
        fixes.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
        let first = *fixes.first().ok_or(Miss::Unlike)?;
        let apart = 0.5 * self.view.radius();
        let rival = fixes
            .iter()
            .find(|f| f.centre.distance(first.centre) > apart);
        match rival {
            Some(r) if worth(&first) - worth(r) < TOO_CLOSE && r.score > ALIKE => {
                Err(Miss::Ambiguous)
            }
            _ => Ok(first),
        }
    }
}

/// The object's last known state.
#[derive(Clone, Copy, Debug)]
struct Known {
    time: f64,
    pose: Pose,
    /// Changes per second, once two positions are known.
    rates: Option<(Point, f64)>,
}

pub struct Tracker {
    object: Object,
    anchor: Look,
    recent: Option<Look>,
    known: Known,
    /// The picture it was last found in.
    last: Yuv,
    misses: usize,
}

impl Tracker {
    /// `None` if the patch is featureless.
    pub fn new(image: &Yuv, object: Object, time: f64) -> Option<Self> {
        let fix = Fix {
            centre: object.centre,
            cov: Cov2::default(),
            score: 1.0,
            angle: 0.0,
            size: 1.0,
        };
        Some(Self {
            object,
            anchor: Look::take(image, &object, &fix)?,
            recent: None,
            known: Known {
                time,
                pose: Pose::at(object.centre),
                rates: None,
            },
            last: image.clone(),
            misses: 0,
        })
    }

    /// Pictures since the object was last found.
    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Look for the object in the next picture.
    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        let expected = self.expected(time);
        let (near, far) = self.reaches(time);
        let found = match self.look(&image, expected, near) {
            Ok(fix) if self.misses == 0 => Ok(fix),
            Ok(fix) => self.unless_twin(fix, expected),
            Err(Miss::Unlike) => self
                .look(&image, expected, far)
                .and_then(|fix| self.unless_twin(fix, expected)),
            Err(why) => Err(why),
        };
        match found {
            Ok(fix) => self.accept(image, time, &fix),
            Err(Miss::Unlike) if self.at_edge(&image, expected) => {
                self.misses += 1;
                return Err(Miss::Edge);
            }
            Err(_) => self.misses += 1,
        }
        found
    }

    /// Doubt a surprising find if it could be something else that looked like the
    /// object and was already there when the object was last seen.
    fn unless_twin(&self, fix: Fix, expected: Pose) -> Result<Fix, Miss> {
        const ALMOST_AS_GOOD: f64 = 0.1;
        let known = self.known.pose;
        let radius = self.object.radius * known.size;
        let reach = fix.centre.distance(known.centre) + 4.0 * radius;
        let crops = self.crops(&self.last, known.centre, reach);
        let look = match &self.recent {
            Some(recent) if fix.score < CLOSE_TO_ANCHOR => recent,
            _ => &self.anchor,
        };
        // The twin may have stayed put or moved along with the object. Either way
        // our own prediction must explain the find clearly better.
        let moved = expected.centre - known.centre;
        let surprise = fix.centre.distance(expected.centre);
        let twin = look.matches(&crops, known, reach).into_iter().any(|f| {
            let away = |p: Point| fix.centre.distance(p);
            f.centre.distance(known.centre) > radius
                && f.score > fix.score - ALMOST_AS_GOOD
                && away(f.centre).min(away(f.centre + moved)) < 2.0 * surprise
        });
        if twin { Err(Miss::Ambiguous) } else { Ok(fix) }
    }

    fn expected(&self, time: f64) -> Pose {
        let Known {
            time: then,
            pose,
            rates,
        } = self.known;
        let (velocity, spin) = rates.unwrap_or_default();
        Pose {
            centre: pose.centre + velocity * (time - then),
            angle: pose.angle + spin * (time - then),
            size: pose.size,
        }
    }

    /// How far to look at first, and then if that fails.
    fn reaches(&self, time: f64) -> (f64, f64) {
        let radius = self.object.radius * self.known.pose.size;
        let pictures = (self.misses + 1) as f64;
        match self.known.rates {
            Some((velocity, _)) => {
                let moved = velocity.length() * (time - self.known.time).max(0.0);
                (
                    1.5 * radius + 0.5 * moved,
                    4.0 * radius * pictures + 3.0 * moved,
                )
            }
            // Nothing is known of its speed yet.
            None => (1.5 * radius, 8.0 * radius * pictures),
        }
    }

    fn crops(&self, image: &Yuv, centre: Point, reach: f64) -> Vec<Crop> {
        let region = Region {
            centre,
            half: reach + 1.5 * self.object.radius * self.known.pose.size + 8.0,
        };
        let levels = self
            .recent
            .iter()
            .map(|r| r.view.level_count())
            .fold(self.anchor.view.level_count(), usize::max);
        Crop::pyramid(image, self.object.plane, region, levels)
    }

    fn at_edge(&self, image: &Yuv, pose: Pose) -> bool {
        let r = self.object.radius * pose.size;
        let Point { x, y } = pose.centre;
        x < r || y < r || x > image.width as f64 - r || y > image.height as f64 - r
    }

    fn look(&self, image: &Yuv, expected: Pose, reach: f64) -> Result<Fix, Miss> {
        let radius = self.object.radius * expected.size;
        let near = self.misses == 0
            && reach <= 1.5 * radius + 0.5 * expected.centre.distance(self.known.pose.centre);
        let needed = if near { ALIKE } else { VERY_ALIKE };
        let crops = self.crops(image, expected.centre, reach);
        let first = self.anchor.find(&crops, expected, reach);
        let fix = match (&self.recent, first) {
            (Some(recent), Ok(f)) if f.score < CLOSE_TO_ANCHOR => self
                .newer(recent, &crops, expected, reach, f.score)
                .unwrap_or(f),
            (Some(recent), Err(Miss::Unlike)) => self
                .newer(recent, &crops, expected, reach, 0.0)
                .ok_or(Miss::Unlike)?,
            (_, other) => other?,
        };
        let pose = fix.pose();
        let pictures = (self.misses + 1) as f64;
        let resized = (fix.size / expected.size).ln().abs() > (RESIZING * pictures).min(0.25);
        if fix.score < needed || resized {
            Err(Miss::Unlike)
        } else if self.at_edge(image, pose) {
            Err(Miss::Edge)
        } else if fix.cov.sigma_max() > MAX_SIGMA {
            Err(Miss::Vague)
        } else {
            Ok(fix)
        }
    }

    /// A better match to the recent view, if it is still the same object.
    fn newer(
        &self,
        recent: &Look,
        crops: &[Crop],
        near: Pose,
        reach: f64,
        beat: f64,
    ) -> Option<Fix> {
        let fix = recent.find(crops, near, reach).ok()?;
        let pose = fix.pose();
        let likeness = self.anchor.view.refine(crops, self.anchor.posed(pose))?;
        let better = fix.score > beat + TOO_CLOSE && fix.score > VERY_ALIKE;
        (better && likeness.score > STILL_THE_OBJECT).then_some(fix)
    }

    fn accept(&mut self, image: Yuv, time: f64, fix: &Fix) {
        let pose = fix.pose();
        let elapsed = time - self.known.time;
        let rates = (elapsed > 0.0).then(|| {
            let moved = pose.centre - self.known.pose.centre;
            let turned = pose.angle - self.known.pose.angle;
            (moved * (1.0 / elapsed), turned / elapsed)
        });
        self.known = Known {
            time,
            pose,
            rates: rates.or(self.known.rates),
        };
        self.misses = 0;
        if (VERY_ALIKE..CHANGING).contains(&fix.score) {
            self.recent = Look::take(&image, &self.object, fix).or(self.recent.take());
        }
        self.last = image;
    }
}
