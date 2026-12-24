//! Following one object from picture to picture.
//!
//! Predict, search by normalised cross-correlation, refine by least squares
//! (Lucas and Kanade 1981; Baker and Matthews 2004), and refuse when unsure.

mod apart;
mod crop;
mod find;
mod kernel;
pub mod lab;
mod look;
mod outline;
mod pattern;
mod view;

pub use find::{Guess, MAX_RADIUS, MIN_RADIUS, Object};

use crate::geom::{Cov2, Point};
use crate::image::Yuv;
use apart::Start;
use crop::{Crop, Region};
use look::{Look, Sight, TOO_CLOSE};
use std::fmt;
use view::Pose;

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
    pub said: lab::Said,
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
    /// Two places are equally like it. Only a click can say which.
    Tied,
    /// It may be something else that looks the same.
    Ambiguous,
    Edge,
    Vague,
    /// Part of what is in the circle has moved without the rest. The places given for
    /// this many pictures just before cannot be trusted either.
    Apart {
        back: usize,
    },
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unlike => "Nothing here looks enough like the object.",
            Self::Tied => "Two places look equally like the object.",
            Self::Ambiguous => "This could be something else that looks like the object.",
            Self::Edge => "The object is at the edge of the picture.",
            Self::Vague => "The object is too faint to place within a pixel.",
            Self::Apart { .. } => {
                "Part of what is in the circle has moved without the rest. Draw the circle so that it holds the whole object, or mark this one by hand."
            }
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

/// Fastest change of size believed, as a fraction per picture. Something hiding
/// part of the object can look like a faster one.
const RESIZING: f64 = 0.05;

/// Another place explaining this many times more of what has changed means that
/// something in the circle has left the rest behind.
const MOVED_APART: f64 = 1.5;

/// Worst standard uncertainty accepted, in pixels.
const MAX_SIGMA: f64 = 1.0;

/// How far a place is from where something may have got to since it was seen at
/// `from`: anywhere between staying put and moving as the followed object did. An
/// object struck by its twin gives it part of that movement.
fn off_path(place: Point, from: Point, path: Point) -> f64 {
    let d = place - from;
    let share = (d.x * path.x + d.y * path.y) / path.length().powi(2).max(f64::MIN_POSITIVE);
    d.distance(path * share.clamp(0.0, 1.0))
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
    /// Why it cannot be known any more which is the object, or where. Two places were
    /// equally like it, or something inside the circle went off by itself.
    lost: Option<Miss>,
    /// Kept if the circle could hold more than one thing.
    start: Option<Start>,
    /// Pictures since the last place that `start` clearly bears out.
    unproven: usize,
}

impl Tracker {
    /// `None` if the patch is featureless.
    pub fn new(image: &Yuv, object: Object, time: f64) -> Option<Self> {
        lab::STREAK.set(lab::streak(
            image,
            object.plane,
            object.centre,
            object.radius,
        ));
        let fix = Fix {
            centre: object.centre,
            cov: Cov2::default(),
            score: 1.0,
            angle: 0.0,
            size: 1.0,
            said: lab::Said::default(),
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
            lost: None,
            start: Start::new(image, &object),
            unproven: 0,
        })
    }

    /// Pictures since the object was last found.
    /// How like itself the clicked view is when moved by a share of its radius, in the
    /// direction where that shows least.
    pub fn alike_moved(&self, share: f64) -> f64 {
        let crops = self.crops(&self.last, self.object.centre, self.object.radius);
        let view = &self.anchor.view;
        (0..32)
            .filter_map(|k| {
                let away = Point::new(share * self.object.radius, 0.0)
                    .rotated(std::f64::consts::TAU * f64::from(k) / 32.0);
                view.likeness(&crops, Pose::at(view.middle() + away))
            })
            .fold(-1.0, f64::max)
    }

    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Look for the object in the next picture.
    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        if let Some(why) = self.lost {
            self.misses += 1;
            return Err(why);
        }
        let expected = self.expected(time);
        let found = self.seek(&image, expected);
        if self.misses == 0 && found == Err(Miss::Tied) {
            self.lost = Some(Miss::Tied);
        }
        if let (Ok(fix), Some(start)) = (&found, &self.start) {
            let doubt = start.doubt(&image, fix);
            if doubt > MOVED_APART {
                self.misses += 1;
                self.lost = Some(Miss::Apart { back: 0 });
                let back = self.unproven;
                return Err(Miss::Apart { back });
            }
            if doubt <= 1.0 {
                self.unproven = 0;
            } else {
                self.unproven += 1;
            }
        } else if self.unproven > 0 {
            self.unproven += 1;
        }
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
            return self.unless_twin(image, sight, expected);
        }
        match self.look(image, expected, near, ALIKE) {
            Ok(sight) if surprise(&sight) <= 0.5 * radius => Ok(sight.fix),
            Ok(sight) => self.unless_twin(image, sight, expected),
            Err(Miss::Unlike) => {
                let far = match self.known.rates {
                    Some(_) => 4.0 * radius + 3.0 * moved,
                    // Nothing is known of its speed yet.
                    None => 8.0 * radius,
                };
                let sight = self.look(image, expected, far, VERY_ALIKE)?;
                self.unless_twin(image, sight, expected)
            }
            Err(why) => Err(why),
        }
    }

    /// Doubt a surprising find if it could be something else that looked like the
    /// object and was already there when the object was last seen.
    fn unless_twin(
        &self,
        image: &Yuv,
        Sight { fix, by }: Sight,
        expected: Pose,
    ) -> Result<Fix, Miss> {
        const ALMOST_AS_GOOD: f64 = 0.1;
        let known = self.known.pose;
        let radius = self.object.radius * known.size;
        let path = expected.centre - known.centre;
        // A twin may be turned another way, so look for it as it was found too.
        let before = [fix.centre, fix.centre - path].map(|centre| Pose {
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
        let doubtful = alike
            .into_iter()
            .filter(|twin| away(&twin.pose()) > radius)
            .filter(|twin| twin.score > fix.score - ALMOST_AS_GOOD)
            .filter(|twin| off_path(fix.centre, twin.centre, path) < 2.0 * surprise)
            .any(|twin| self.misses > 0 || !self.seen_elsewhere(image, by, &twin, &fix, path));
        if doubtful {
            Err(Miss::Ambiguous)
        } else {
            Ok(fix)
        }
    }

    /// Whether something in this picture other than the find accounts for the twin
    /// better, as when two equal balls collide in full view.
    fn seen_elsewhere(&self, image: &Yuv, by: &Look, twin: &Fix, fix: &Fix, path: Point) -> bool {
        let radius = self.object.radius * self.known.pose.size;
        let near = Pose {
            centre: twin.centre + path * 0.5,
            ..twin.pose()
        };
        let reach = 2.0 * radius + 0.5 * path.length();
        let off = |place: Point| off_path(place, twin.centre, path);
        // Both can be close to the path, so ask for more than a hair's difference.
        let clearly = 0.5 * radius;
        by.matches(&self.crops(image, near.centre, reach), near, reach)
            .iter()
            .any(|other| {
                other.centre.distance(fix.centre) > radius
                    && other.score > VERY_ALIKE
                    && off(other.centre) + clearly < off(fix.centre)
            })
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
        let mut search = lab::Search {
            anchor: lab::FIND.get(),
            ..Default::default()
        };
        lab::SEARCH.set(search);
        let by_anchor = first.map(|fix| Sight {
            fix,
            by: &self.anchor,
        });
        let sight = match (&self.recent, first) {
            (Some(recent), Ok(f)) if f.score < CLOSE_TO_ANCHOR => {
                match self.newer(recent, &crops, expected, reach, f.score)? {
                    Some(sight) => sight,
                    None => by_anchor?,
                }
            }
            (Some(recent), Err(Miss::Unlike)) => self
                .newer(recent, &crops, expected, reach, 0.0)?
                .ok_or(Miss::Unlike)?,
            _ => by_anchor?,
        };
        let fix = sight.fix;
        search.by_recent = !std::ptr::eq(sight.by, &self.anchor);
        search.recent = lab::FIND.get();
        lab::SEARCH.set(search);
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

    /// A better match to the recent view, if it is still the same object. A tie
    /// there is a tie, whatever the first view made of it.
    fn newer<'a>(
        &self,
        recent: &'a Look,
        crops: &[Crop],
        near: Pose,
        reach: f64,
        beat: f64,
    ) -> Result<Option<Sight<'a>>, Miss> {
        let fix = match recent.find(crops, near, reach) {
            Ok(fix) => fix,
            Err(Miss::Tied) => return Err(Miss::Tied),
            Err(_) => return Ok(None),
        };
        let better = fix.score > beat + TOO_CLOSE && fix.score > VERY_ALIKE;
        let pose = self.anchor.posed(fix.pose());
        let likeness = self.anchor.view.refine(crops, pose);
        let same = likeness.is_some_and(|m| m.score > STILL_THE_OBJECT);
        Ok((better && same).then_some(Sight { fix, by: recent }))
    }

    fn accept(&mut self, image: Yuv, time: f64, fix: &Fix) {
        let pose = fix.pose();
        let elapsed = time - self.known.time;
        lab::LAST.set((fix.said, fix.score));
        let r = self.object.radius * fix.size;
        lab::STREAK.set(lab::streak(&image, self.object.plane, fix.centre, r));
        // Less than zero when following backwards.
        let rates = (elapsed != 0.0).then(|| {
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
        if (VERY_ALIKE..CHANGING).contains(&fix.score) && !lab::SWITCHES.get().no_renew {
            self.recent = Look::take(&image, &self.object, fix).or(self.recent.take());
        }
        self.last = image;
    }
}
