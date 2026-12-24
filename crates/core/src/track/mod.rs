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

/// A find, and the view that made it.
struct Sight<'a> {
    fix: Fix,
    by: &'a Look,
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
        let found = self.seek(&image, expected);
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

    fn seek(&self, image: &Yuv, expected: Pose) -> Result<Fix, Miss> {
        let radius = self.object.radius * self.known.pose.size;
        let moved = expected.centre.distance(self.known.pose.centre);
        let near = 1.5 * radius + 0.5 * moved;
        let surprise = |sight: &Sight| sight.fix.centre.distance(expected.centre);
        if self.misses > 0 {
            // Something else may have come along unseen, so only the expected place
            // will do.
            let sight = self.look(image, expected, near, VERY_ALIKE)?;
            if surprise(&sight) > radius + 0.5 * moved {
                return Err(Miss::Ambiguous);
            }
            return self.unless_twin(sight, expected);
        }
        match self.look(image, expected, near, ALIKE) {
            Ok(sight) if surprise(&sight) <= 0.5 * radius => Ok(sight.fix),
            Ok(sight) => self.unless_twin(sight, expected),
            Err(Miss::Unlike) => {
                let far = match self.known.rates {
                    Some(_) => 4.0 * radius + 3.0 * moved,
                    // Nothing is known of its speed yet.
                    None => 8.0 * radius,
                };
                let sight = self.look(image, expected, far, VERY_ALIKE)?;
                self.unless_twin(sight, expected)
            }
            Err(why) => Err(why),
        }
    }

    /// Doubt a surprising find if it could be something else that looked like the
    /// object and was already there when the object was last seen.
    fn unless_twin(&self, Sight { fix, by }: Sight, expected: Pose) -> Result<Fix, Miss> {
        const ALMOST_AS_GOOD: f64 = 0.1;
        let known = self.known.pose;
        let radius = self.object.radius * known.size;
        let moved = expected.centre - known.centre;
        // The twin may have stayed put or moved along with the object, and may be
        // turned another way.
        let before = [fix.centre, fix.centre - moved].map(|centre| Pose {
            centre,
            ..fix.pose()
        });
        let away = |pose: &Pose| pose.centre.distance(known.centre);
        let reach = away(&before[0]) + 4.0 * radius;
        let half = reach.max(away(&before[1]) + 4.0 * radius);
        let crops = self.crops(&self.last, known.centre, half);
        let alike = before
            .into_iter()
            .flat_map(|pose| by.matches(&crops, pose, radius))
            .chain(by.matches(&crops, known, reach));
        // Our own prediction must explain the find clearly better than a twin.
        let surprise = fix.centre.distance(expected.centre);
        let twin = alike.into_iter().any(|f| {
            let off = |p: Point| fix.centre.distance(p);
            f.centre.distance(known.centre) > radius
                && f.score > fix.score - ALMOST_AS_GOOD
                && off(f.centre).min(off(f.centre + moved)) < 2.0 * surprise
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

    fn look(
        &self,
        image: &Yuv,
        expected: Pose,
        reach: f64,
        needed: f64,
    ) -> Result<Sight<'_>, Miss> {
        let crops = self.crops(image, expected.centre, reach);
        let first = self.anchor.find(&crops, expected, reach);
        let by_anchor = first.map(|fix| Sight {
            fix,
            by: &self.anchor,
        });
        let sight = match (&self.recent, first) {
            (Some(recent), Ok(f)) if f.score < CLOSE_TO_ANCHOR => self
                .newer(recent, &crops, expected, reach, f.score)
                .map_or(by_anchor, Ok)?,
            (Some(recent), Err(Miss::Unlike)) => self
                .newer(recent, &crops, expected, reach, 0.0)
                .ok_or(Miss::Unlike)?,
            _ => by_anchor?,
        };
        let fix = sight.fix;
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
            Ok(sight)
        }
    }

    /// A better match to the recent view, if it is still the same object.
    fn newer<'a>(
        &self,
        recent: &'a Look,
        crops: &[Crop],
        near: Pose,
        reach: f64,
        beat: f64,
    ) -> Option<Sight<'a>> {
        let fix = recent.find(crops, near, reach).ok()?;
        let pose = fix.pose();
        let likeness = self.anchor.view.refine(crops, self.anchor.posed(pose))?;
        let better = fix.score > beat + TOO_CLOSE && fix.score > VERY_ALIKE;
        (better && likeness.score > STILL_THE_OBJECT).then_some(Sight { fix, by: recent })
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
