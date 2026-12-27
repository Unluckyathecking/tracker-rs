//! Following one object from picture to picture.
//!
//! Predict, search by normalised cross-correlation, refine by least squares
//! (Lucas and Kanade 1981; Baker and Matthews 2004), and refuse when unsure.

mod apart;
mod both;
mod crop;
mod find;
mod kernel;
mod look;
mod outline;
mod pattern;
mod same;
mod shape;
mod view;

pub use both::Both;
pub use find::{Guess, MAX_RADIUS, MIN_RADIUS, Object};
pub use shape::Block;

use crate::geom::{Cov2, Point};
use crate::image::Yuv;
use apart::Start;
use crop::{Crop, Region};
use look::{Look, Sight, TOO_CLOSE};
use same::Seen;
use shape::Shape;
use std::fmt;
use std::sync::Arc;
use view::Pose;

/// Stop after this many frames in a row without the object.
pub const GIVE_UP: usize = 10;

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
    /// Two places are equally like it. Only a click can say which.
    Tied,
    /// It may be something else that looks the same.
    Ambiguous,
    /// The outline has reached the edge. An outline taken too big does so while the
    /// object is still inside, so nothing is said of the object.
    Edge,
    /// The same, but the outline was already past the edge at the click.
    Outline,
    Vague,
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unlike => "Nothing here looks enough like the object.",
            Self::Tied => "Two places look equally like the object.",
            Self::Ambiguous => "This could be something else that looks like the object.",
            Self::Edge => "The outline has reached the edge of the picture.",
            Self::Outline => "The outline reaches past the edge of the picture.",
            Self::Vague => "The object is too faint to place within a pixel.",
        })
    }
}

/// Whether the circle is known to have stayed on the same part of the object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Nothing speaks against the last place found.
    Firm,
    /// Something does, but too little to say so.
    Unsure,
    /// It may have slid since it was last [`Firm`](Self::Firm), or goes on by a recent view
    /// alone. This is said in one picture only, and not looked for again.
    Slid,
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
/// may have been learnt. Below that it counts only as in [`Tracker::is_steady`], and the
/// places are to be checked.
const STILL_THE_OBJECT: f64 = 0.6;

/// Fastest change of size believed, as a fraction per picture, beyond one that goes on as in
/// the pictures before. Something hiding part of the object can look like a faster one.
const RESIZING: f64 = 0.05;

/// Below half the clicked size, or above twice, too little of the first look is left to tell
/// the whole object from a part of it, so the circle may have slid. This is the logarithm.
const OTHER_SIZE: f64 = std::f64::consts::LN_2;

/// Another place explaining this many times more of what has changed means that the circle
/// may have slid. Up to `BORNE_OUT` nothing is wrong.
const MOVED_APART: f64 = 1.5;
const BORNE_OUT: f64 = 1.0;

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
    rates: Option<Rates>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Rates {
    velocity: Point,
    spin: f64,
    /// Of the logarithm of the size, steadied over the last few pictures.
    growth: f64,
}

pub struct Tracker {
    object: Object,
    /// What it is cut to, unless it is the circle.
    block: Option<Block>,
    /// How large it is at the click, however it is cut.
    radius: f64,
    anchor: Arc<Look>,
    recent: Option<Arc<Look>>,
    known: Known,
    /// The picture it was last found in.
    last: Yuv,
    misses: usize,
    /// Two places were equally like it, so from then on either could be the object.
    tied: bool,
    /// Kept while the circle can still be found to have slid.
    start: Option<Start>,
    hold: Hold,
    /// Said once, so not to be said again.
    has_slid: bool,
    /// Set if this goes on by recent views alone.
    alone: Option<Alone>,
}

/// What a recent view on its own is held against, so that it learns nothing else bit by bit.
struct Alone {
    /// The picture of the click.
    first: Yuv,
    /// Size of the object when the first view was given up.
    size: f64,
}

impl Tracker {
    /// Follow what is in the circle. `None` if the patch is featureless.
    pub fn new(image: &Yuv, object: Object, time: f64) -> Option<Self> {
        Self::shaped(image, object, None, time)
    }

    /// Follow what is in a rectangle around the object, if one is given.
    pub fn shaped(image: &Yuv, object: Object, block: Option<Block>, time: f64) -> Option<Self> {
        let object = match &block {
            Some(block) => object.cut_to(image, block),
            None => object,
        };
        let fix = Fix {
            centre: object.centre,
            cov: Cov2::default(),
            score: 1.0,
            angle: 0.0,
            size: 1.0,
        };
        Some(Self {
            object,
            block,
            radius: Shape::of(&object, block.as_ref(), 0.0, 1.0).spread(),
            anchor: Arc::new(Look::take(image, &object, block.as_ref(), &fix)?),
            recent: None,
            known: Known {
                time,
                pose: Pose::at(object.centre),
                rates: None,
            },
            last: image.clone(),
            misses: 0,
            tied: false,
            start: Start::new(image, &object, block),
            hold: Hold::Firm,
            has_slid: false,
            alone: None,
        })
    }

    /// The same, but it goes on by a recent view even where the object no longer looks as it
    /// did when it was clicked in picture `first`. Whatever it finds is to be checked. `None`
    /// if there is no recent view.
    fn alone(&self, first: &Yuv) -> Option<Self> {
        Some(Self {
            object: self.object,
            block: self.block,
            radius: self.radius,
            anchor: self.anchor.clone(),
            recent: Some(self.recent.clone()?),
            known: self.known,
            last: self.last.clone(),
            misses: 0,
            tied: false,
            start: None,
            hold: Hold::Firm,
            has_slid: true,
            alone: Some(Alone {
                first: first.clone(),
                size: self.known.pose.size,
            }),
        })
    }

    /// Pictures since the object was last found.
    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Whether the circle is still on the part that was clicked, as of the last picture.
    pub fn hold(&self) -> Hold {
        self.hold
    }

    /// Look for the object in the next picture.
    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        if self.tied {
            self.misses += 1;
            return Err(Miss::Tied);
        }
        let expected = self.expected(time);
        let found = self.seek(&image, expected);
        self.tied = self.misses == 0 && found == Err(Miss::Tied);
        match found {
            Ok(fix) => {
                self.watch(&image, &fix);
                self.accept(image, time, &fix);
            }
            Err(Miss::Unlike) if self.at_edge(&image, expected) => {
                self.misses += 1;
                return Err(self.edge());
            }
            Err(_) => self.misses += 1,
        }
        found
    }

    /// Judge whether the circle has slid. It is followed all the same.
    fn watch(&mut self, image: &Yuv, fix: &Fix) {
        if self.has_slid {
            self.hold = Hold::Firm;
            return;
        }
        let doubt = self.start.as_ref().map(|start| start.doubt(image, fix));
        self.hold = match doubt {
            _ if fix.size.ln().abs() > OTHER_SIZE => Hold::Slid,
            Some(doubt) if doubt > MOVED_APART => Hold::Slid,
            Some(doubt) if doubt > BORNE_OUT => Hold::Unsure,
            _ => Hold::Firm,
        };
        if self.hold == Hold::Slid {
            self.has_slid = true;
            self.start = None;
        }
    }

    fn seek(&self, image: &Yuv, expected: Pose) -> Result<Fix, Miss> {
        let radius = self.radius * self.known.pose.size;
        let moved = expected.centre.distance(self.known.pose.centre);
        let near = 1.5 * radius + 0.5 * moved;
        let surprise = |sight: &Sight| self.apart(sight.fix.centre, expected.centre);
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
        Sight { fix, by, .. }: Sight,
        expected: Pose,
    ) -> Result<Fix, Miss> {
        const ALMOST_AS_GOOD: f64 = 0.1;
        let known = self.known.pose;
        let radius = self.radius * known.size;
        let path = expected.centre - known.centre;
        // A twin may be turned another way, so look for it as it was found too.
        let before = [fix.centre, fix.centre - path].map(|centre| Pose {
            centre,
            ..fix.pose()
        });
        let away = |pose: &Pose| pose.centre.distance(known.centre);
        let is_other = |twin: &Fix| self.apart(twin.centre, known.centre) > radius;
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
            .filter(is_other)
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
        let radius = self.radius * self.known.pose.size;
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
                self.apart(other.centre, fix.centre) > radius
                    && other.score > VERY_ALIKE
                    && off(other.centre) + clearly < off(fix.centre)
            })
    }

    /// How far apart two places of the object are, as [`Shape::apart`] has it.
    fn apart(&self, a: Point, b: Point) -> f64 {
        let Pose { angle, size, .. } = self.known.pose;
        Shape::of(&self.object, self.block.as_ref(), angle, size).apart(a - b)
    }

    fn expected(&self, time: f64) -> Pose {
        let Known {
            time: then,
            pose,
            rates,
        } = self.known;
        let Rates {
            velocity,
            spin,
            growth,
        } = rates.unwrap_or_default();
        let elapsed = time - then;
        let most = RESIZING * (self.misses + 1) as f64;
        // Halfway between no change and the usual one: `look` allows for either.
        let growth = (0.5 * growth * elapsed).clamp(-most, most);
        Pose {
            centre: pose.centre + velocity * elapsed,
            angle: pose.angle + spin * elapsed,
            size: pose.size * growth.exp(),
        }
    }

    fn crops(&self, image: &Yuv, centre: Point, reach: f64) -> Vec<Crop> {
        let away = self.block.map_or(0.0, |block| block.middle.length());
        let region = Region {
            centre,
            half: away + reach + 1.5 * self.radius * self.known.pose.size + 8.0,
        };
        let levels = self
            .recent
            .iter()
            .map(|r| r.view.level_count())
            .fold(self.anchor.view.level_count(), usize::max);
        Crop::pyramid(image, self.object.plane, region, levels)
    }

    fn at_edge(&self, image: &Yuv, pose: Pose) -> bool {
        if let Some(block) = self.block {
            let corners = block.posed(pose.angle, pose.size).corners(pose.centre);
            let is_in = |p: &Point| {
                (0.0..=image.width as f64).contains(&p.x)
                    && (0.0..=image.height as f64).contains(&p.y)
            };
            return !corners.iter().all(is_in);
        }
        let r = self.object.radius * pose.size;
        let Point { x, y } = pose.centre;
        x < r || y < r || x > image.width as f64 - r || y > image.height as f64 - r
    }

    /// Every place accepted has the whole outline inside, so it can only have been past
    /// the edge where it was last seen if that was the click.
    fn edge(&self) -> Miss {
        if self.at_edge(&self.last, self.known.pose) {
            Miss::Outline
        } else {
            Miss::Edge
        }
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
            first: fix.score,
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
        let pose = fix.pose();
        let pictures = (self.misses + 1) as f64;
        let foreseen = (expected.size / self.known.pose.size).ln().abs();
        let sudden = foreseen + (RESIZING * pictures).min(0.25);
        let resized = (fix.size / expected.size).ln().abs() > sudden;
        let is_it = || {
            if sight.first <= STILL_THE_OBJECT {
                self.is_steady(image, expected, pose)
            } else {
                self.goes_on(expected, pose) || self.is_same(image, pose)
            }
        };
        if fix.score < needed || resized {
            Err(Miss::Unlike)
        } else if self.at_edge(image, pose) {
            Err(self.edge())
        } else if fix.cov.sigma_max() > MAX_SIGMA {
            Err(Miss::Vague)
        } else if !is_it() {
            Err(Miss::Unlike)
        } else {
            Ok(sight)
        }
    }

    /// Whether it was found where its movement was taking it. Scenery stands still.
    fn goes_on(&self, expected: Pose, found: Pose) -> bool {
        const MOVING: f64 = 0.1;
        let path = expected.centre.distance(self.known.pose.centre);
        let radius = self.radius * self.known.pose.size;
        path > MOVING * radius && found.centre.distance(expected.centre) < 0.5 * path
    }

    /// Whether a recent view can be believed on its own: it was found in the picture before,
    /// is about where it was to be expected, and has neither changed at once, nor crept to
    /// another size, nor taken in scenery.
    fn is_steady(&self, image: &Yuv, expected: Pose, found: Pose) -> bool {
        const NEAR: f64 = 0.1;
        /// A circle that drifts most often grows or shrinks as well. Of the logarithm.
        const CREPT: f64 = 0.1;
        let Some(Alone { first, size }) = &self.alone else {
            return false;
        };
        let path = expected.centre.distance(self.known.pose.centre);
        let radius = self.radius * self.known.pose.size;
        let off = found.centre.distance(expected.centre);
        let click = Seen {
            image: first,
            pose: Pose::at(self.object.centre),
        };
        let now = Seen { image, pose: found };
        self.misses == 0
            && off < (0.5 * path).max(NEAR * radius)
            && (found.size / size).ln().abs() < CREPT
            && self.is_same(image, found)
            && !same::holds_scenery(&self.object, self.block.as_ref(), &click, &now)
    }

    /// Whether this is what was followed, and not scenery that it has just left.
    fn is_same(&self, image: &Yuv, pose: Pose) -> bool {
        let before = Seen {
            image: &self.last,
            pose: self.known.pose,
        };
        let now = Seen { image, pose };
        same::is_same(&self.object, self.block.as_ref(), &before, &now)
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
        let first = likeness.map_or(0.0, |m| m.score);
        let same = first > STILL_THE_OBJECT || self.alone.is_some();
        Ok((better && same).then_some(Sight {
            fix,
            by: recent,
            first,
        }))
    }

    fn accept(&mut self, image: Yuv, time: f64, fix: &Fix) {
        let pose = fix.pose();
        let elapsed = time - self.known.time;
        // Less than zero when following backwards.
        let rates = (elapsed != 0.0).then(|| {
            let moved = pose.centre - self.known.pose.centre;
            let turned = pose.angle - self.known.pose.angle;
            let grown = (pose.size / self.known.pose.size).ln();
            let before = self.known.rates.map_or(0.0, |rates| rates.growth);
            Rates {
                velocity: moved * (1.0 / elapsed),
                spin: turned / elapsed,
                growth: 0.5 * (before + grown / elapsed),
            }
        });
        self.known = Known {
            time,
            pose,
            rates: rates.or(self.known.rates),
        };
        self.misses = 0;
        if (VERY_ALIKE..CHANGING).contains(&fix.score) {
            self.recent = Look::take(&image, &self.object, self.block.as_ref(), fix)
                .map(Arc::new)
                .or(self.recent.take());
        }
        self.last = image;
    }
}
