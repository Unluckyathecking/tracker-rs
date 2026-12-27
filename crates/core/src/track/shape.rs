//! The shape of what is followed: a circle, or a turned rectangle that fits a block.
//!
//! A circle round a block on a ramp also holds the ramp and the wall, which stay where they
//! are, so the best match can stay with them. This is the only part that knows the two
//! shapes apart. The rest asks how far a place is from the middle, where the outline is at
//! one [`narrow`](Shape::narrow) radius all the way round.

use super::crop::{Crop, Region};
use super::outline::has_edge;
use super::view::Pose;
use super::{MIN_RADIUS, Object};
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// A turned rectangle around an object.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// From the place followed to its middle.
    pub middle: Point,
    /// Half its length and half its height.
    pub half: Point,
    /// Of its length, in radians, clockwise as seen.
    pub angle: f64,
}

/// What a view of the object is cut to, about its own middle.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Disc(f64),
    Block(Block),
}

impl Block {
    /// Its corners in order, for an object followed at `at`.
    pub fn corners(&self, at: Point) -> [Point; 4] {
        let Point { x, y } = self.half;
        [(-x, -y), (x, -y), (x, y), (-x, y)]
            .map(|(x, y)| at + self.middle + Point::new(x, y).rotated(self.angle))
    }

    /// As it is once the object has turned and grown.
    pub fn posed(&self, angle: f64, size: f64) -> Self {
        Self {
            middle: self.middle.rotated(angle) * size,
            half: self.half * size,
            angle: self.angle + angle,
        }
    }

    /// Distance from its outline, less than zero inside.
    fn beyond(&self, from_middle: Point) -> f64 {
        let p = from_middle.rotated(-self.angle);
        let (x, y) = (p.x.abs() - self.half.x, p.y.abs() - self.half.y);
        x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0)
    }

    /// The rectangle that a circle drawn on an object was meant for: from about its middle
    /// to about its edge, in any direction. `None` if the circle lies on an outline of its
    /// own, as round a ball, or if no four edges are there.
    pub fn around(image: &Yuv, object: &Object) -> Option<Self> {
        let Object { centre, radius, .. } = *object;
        let around = |plane, half| Crop::cut(image, plane, Region { centre, half });
        if (0..3).any(|plane| has_edge(&around(plane, 2.0 * radius + 8.0), centre, radius)) {
            return None;
        }
        Search::new(around(object.plane, LONGEST * radius * 1.5 + 8.0), object).best()
    }

    /// Whether another picture shows such a rectangle where this one was found. One side can
    /// be hidden. Where a block has left a ramp, only the side on the ramp is still an edge.
    pub fn is_still_there(&self, image: &Yuv, object: &Object) -> bool {
        const SIDES: usize = 3;
        let region = Region {
            centre: object.centre,
            half: self.middle.length() + 1.5 * self.half.length() + 8.0,
        };
        let search = Search::new(Crop::cut(image, object.plane, region), object);
        let Point { x, y } = self.middle.rotated(-self.angle);
        let sides = Sides {
            angle: self.angle,
            ends: [
                self.half.x - x,
                self.half.x + x,
                self.half.y - y,
                self.half.y + y,
            ],
        };
        let steps = search.sides(&sides, Ends::Square, GAPS[2], CLEAR);
        steps.iter().filter(|side| **side >= EACH * CLEAR).count() >= SIDES
    }
}

impl Shape {
    /// Of the object as a view shows it, turned and grown since the click.
    pub fn of(object: &Object, block: Option<&Block>, angle: f64, size: f64) -> Self {
        match block {
            None => Self::Disc(object.radius * size),
            Some(block) => Self::Block(block.posed(angle, size)),
        }
    }

    /// From the middle to the nearest part of the outline.
    pub fn narrow(&self) -> f64 {
        match self {
            Self::Disc(radius) => *radius,
            Self::Block(block) => block.half.x.min(block.half.y),
        }
    }

    /// Radius of a disc that is as easy to find in a coarse picture.
    pub fn coarse(&self) -> f64 {
        match self {
            Self::Disc(radius) => *radius,
            Self::Block(block) => (block.half.x * block.half.y).sqrt(),
        }
    }

    /// Radius of a disc whose parts are as far from its middle, taken together.
    pub fn spread(&self) -> f64 {
        match self {
            Self::Disc(radius) => *radius,
            Self::Block(block) => block.half.length() * (2.0f64 / 3.0).sqrt(),
        }
    }

    /// How far apart two of them are, for telling one object from its twin beside it. A block
    /// is clear of a twin above it sooner than of one in front, so for a rectangle this is
    /// more than the distance across it. One [`spread`](Self::spread) is half its length or
    /// half its height.
    pub fn apart(&self, from_other: Point) -> f64 {
        match self {
            Self::Disc(_) => from_other.length(),
            Self::Block(block) => {
                let p = from_other.rotated(-block.angle);
                (p.x / block.half.x).hypot(p.y / block.half.y) * self.spread()
            }
        }
    }

    /// The farthest that a place can be from the middle and still count, if that ends at so
    /// many narrow radii.
    pub fn reach(&self, none: f64) -> f64 {
        match self {
            Self::Disc(radius) => none * radius,
            Self::Block(block) => block.half.length() + (none - 1.0) * self.narrow(),
        }
    }

    /// How far out a place is: one narrow radius on the outline, and less inside.
    pub fn out(&self, from_middle: Point) -> f64 {
        match self {
            Self::Disc(_) => from_middle.length(),
            Self::Block(block) => self.narrow() + block.beyond(from_middle),
        }
    }

    /// The same in narrow radii, where the object is turned and resized as in `look`.
    pub fn share(&self, from_middle: Point, look: Pose) -> f64 {
        let reach = self.narrow() * look.size;
        match self {
            Self::Disc(_) => from_middle.length() / reach,
            Self::Block(block) => {
                let posed = Self::Block(block.posed(look.angle, look.size));
                posed.out(from_middle) / reach
            }
        }
    }

    /// Places spread evenly over it, from its middle, as far as so many narrow radii.
    pub fn spots(&self, reach: f64) -> Vec<Point> {
        /// From the middle to the outline.
        const FINE: i32 = 8;
        let (half, angle) = match self {
            Self::Disc(radius) => (Point::new(*radius, *radius), 0.0),
            Self::Block(block) => (block.half, block.angle),
        };
        let line =
            |half: f64| (-2 * FINE..=2 * FINE).map(move |k| half * f64::from(k) / f64::from(FINE));
        line(half.y)
            .flat_map(|y| line(half.x).map(move |x| Point::new(x, y).rotated(angle)))
            .filter(|place| self.share(*place, Pose::at(Point::default())) <= reach)
            .collect()
    }
}

/// Longest half side, in radii of the circle drawn. Longer things are not told from a ramp.
const LONGEST: f64 = 8.0;

/// Places looked at along each side.
const ALONG: usize = 12;

/// Distance from a side at which the step over it is taken, as a share of half the height.
const GAPS: [f64; 3] = [0.25, 0.12, 0.06];

/// Step over an edge, in grey levels, that counts in full.
const CLEAR: f64 = 12.0;

/// Least share of its full strength for all the sides together, and for each.
const ALL: f64 = 0.8;
const EACH: f64 = 0.6;

/// Step over the outline without corners, as a share of that with them, that says it has
/// none: 1.0 to 1.8 on made-up balls and 0.74 to 0.86 on blocks.
const ROUND: f64 = 0.87;

/// The same for something more than [`LONG`] times as long as it is high. No ball is, unless
/// it is badly smeared, and the ends of a real block can be worn or seen from the side.
const ROUNDED: f64 = 1.03;
const LONG: f64 = 3.0;

/// A circle this many times wider than such a thing is high was not drawn round a ball, so
/// it need have no corners.
const BEYOND: f64 = 1.8;

/// Looks for the rectangle in the first picture.
struct Search {
    crop: Crop,
    centre: Point,
    radius: f64,
}

/// Turn, and how far the back, front, top and bottom are from the centre.
#[derive(Clone, Copy, Debug)]
struct Sides {
    angle: f64,
    ends: [f64; 4],
}

/// How the outline goes from one side to the next.
#[derive(Clone, Copy, Debug)]
enum Ends {
    Square,
    /// Without corners, so that one as long as it is high is a circle.
    Round,
}

impl Search {
    fn new(crop: Crop, object: &Object) -> Self {
        /// Finer detail than this many pixels in a radius adds only time.
        const FINE: f64 = 48.0;
        let mut crop = crop;
        while object.radius / f64::from(crop.step) > FINE {
            crop = crop.halved();
        }
        Self {
            crop,
            centre: object.centre,
            radius: object.radius,
        }
    }

    fn value(&self, place: Point) -> f64 {
        let (x, y) = self.crop.inside(place);
        f64::from(self.crop.linear(x, y))
    }

    /// The step over each side at one distance from it, in grey levels up to `most`. Steps up
    /// and down cancel, as on a pattern.
    fn sides(&self, s: &Sides, ends: Ends, gap: f64, most: f64) -> [f64; 4] {
        let [back, front, top, bottom] = s.ends;
        let (long, high) = (0.5 * (back + front), 0.5 * (top + bottom));
        let gap = (gap * long.min(high)).max(f64::from(self.crop.step));
        let middle = Point::new(0.5 * (front - back), 0.5 * (bottom - top));
        let (sin, cos) = s.angle.sin_cos();
        let value = |p: Point| {
            let p = p + middle;
            self.value(self.centre + Point::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y))
        };
        // How much of a corner is an arc, and how much of a side that leaves on each half.
        let arc = match ends {
            Ends::Square => 0.0,
            Ends::Round => long.min(high),
        };
        std::array::from_fn(|side| {
            let (half, away) = if side < 2 { (high, long) } else { (long, high) };
            let straight = half - arc;
            let sum: f64 = (0..ALONG)
                .map(|k| {
                    let t = (2 * k + 1) as f64 / ALONG as f64 - 1.0;
                    let run = t.abs() * (straight + arc * FRAC_PI_4);
                    let (sin, cos) = ((run - straight).max(0.0) / arc.max(1e-9)).sin_cos();
                    let along = run.min(straight) + arc * sin;
                    // Along the side and out from it, then turned to where the side is.
                    let place = Point::new(along * t.signum(), away - arc + arc * cos);
                    let out = Point::new(sin * t.signum(), cos) * gap;
                    let turned = |p: Point| match side {
                        0 => Point::new(-p.y, p.x),
                        1 => Point::new(p.y, p.x),
                        2 => Point::new(p.x, -p.y),
                        _ => p,
                    };
                    let step = value(turned(place + out)) - value(turned(place - out));
                    step.clamp(-most, most)
                })
                .sum();
            sum.abs() / ALONG as f64
        })
    }

    /// How clear an edge the sides lie on, from 0 to 1.
    fn score(&self, s: &Sides, gap: f64) -> f64 {
        self.sides(s, Ends::Square, gap, CLEAR).iter().sum::<f64>() / (4.0 * CLEAR)
    }

    /// The step over the whole outline, once it is moved to where that is largest.
    fn step(&self, s: Sides, ends: Ends) -> f64 {
        let step = |s: &Sides| {
            self.sides(s, ends, GAPS[1], f64::INFINITY)
                .iter()
                .sum::<f64>()
        };
        self.climb(s, GAPS[1], step).1
    }

    /// Whether the circle can have been drawn for this one.
    fn is_meant(&self, s: &Sides) -> bool {
        /// How far off the middle the circle may be, as a share of half a side.
        const OFF: f64 = 0.4;
        let [back, front, top, bottom] = s.ends;
        let (long, high) = (0.5 * (back + front), 0.5 * (top + bottom));
        let is_middle = |a: f64, b: f64| (a - b).abs() <= OFF * (a + b);
        let (narrow, corner) = (long.min(high), long.hypot(high));
        s.ends.iter().all(|end| *end > 0.0)
            && is_middle(back, front)
            && is_middle(top, bottom)
            && narrow >= MIN_RADIUS
            && long.max(high) <= LONGEST * self.radius
            && (0.8 * narrow..=1.15 * corner).contains(&self.radius)
    }

    /// Move each side and turn the whole in ever smaller steps while the score rises.
    fn climb(&self, mut s: Sides, gap: f64, score: impl Fn(&Sides) -> f64) -> (Sides, f64) {
        let mut best = score(&s);
        let mut step = gap;
        let least = 0.25 * f64::from(self.crop.step) / self.radius;
        while step > least {
            let size =
                0.5 * s.ends.iter().fold(f64::INFINITY, |a, b| a.min(*b)) + 0.5 * self.radius;
            let mut moves = Vec::with_capacity(10);
            for sign in [-1.0, 1.0] {
                for k in 0..4 {
                    let mut moved = s;
                    moved.ends[k] += sign * step * size;
                    moves.push(moved);
                }
                moves.push(Sides {
                    angle: s.angle + 0.5 * sign * step,
                    ..s
                });
            }
            let scored = moves
                .into_iter()
                .filter(|m| self.is_meant(m))
                .map(|m| (m, score(&m)));
            match scored.max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((moved, score)) if score > best => (s, best) = (moved, score),
                _ => step /= 2.0,
            }
        }
        (s, best)
    }

    fn best(&self) -> Option<Block> {
        const TURNS: usize = 60;
        const KEPT: usize = 12;
        /// Half its length and half its height, in radii of the circle.
        const SIZES: [(f64, f64); 17] = [
            (1.0, 0.8),
            (1.0, 0.55),
            (1.0, 0.38),
            (1.0, 0.26),
            (1.0, 0.18),
            (0.75, 0.75),
            (0.9, 0.45),
            (1.4, 1.0),
            (1.4, 0.6),
            (1.4, 0.4),
            (2.0, 1.0),
            (2.0, 0.6),
            (2.8, 1.0),
            (2.8, 0.7),
            (4.0, 1.0),
            (5.5, 1.0),
            (7.0, 1.0),
        ];
        let turns = (0..TURNS).map(|k| k as f64 * PI / TURNS as f64);
        let mut tried: Vec<(Sides, f64)> = turns
            .flat_map(|angle| SIZES.map(|size| (angle, size)))
            .map(|(angle, (long, high))| Sides {
                angle,
                ends: [long, long, high, high].map(|end| end * self.radius),
            })
            .filter(|s| self.is_meant(s))
            .map(|s| (s, self.score(&s, GAPS[0])))
            .collect();
        tried.sort_by(|a, b| b.1.total_cmp(&a.1));
        let climbed = tried.into_iter().take(KEPT).map(|(s, _)| {
            GAPS.iter().fold((s, 0.0), |(s, _), gap| {
                self.climb(s, *gap, |s| self.score(s, *gap))
            })
        });
        let (s, all) = climbed.max_by(|a, b| a.1.total_cmp(&b.1))?;
        let each = self.sides(&s, Ends::Square, GAPS[2], CLEAR);
        let is_clear = all >= ALL && each.iter().all(|side| *side >= EACH * CLEAR);
        if !is_clear {
            return None;
        }
        // A ball fills most of a square, so ask whether the corners are there as well.
        let block = s.block();
        let most = if block.half.x <= LONG * block.half.y {
            ROUND
        } else if self.radius <= BEYOND * block.half.y {
            ROUNDED
        } else {
            return Some(block);
        };
        let has_corners = self.step(s, Ends::Round) < most * self.step(s, Ends::Square);
        has_corners.then_some(block)
    }
}

impl Sides {
    fn block(&self) -> Block {
        let [back, front, top, bottom] = self.ends;
        let half = Point::new(0.5 * (back + front), 0.5 * (top + bottom));
        let middle = Point::new(0.5 * (front - back), 0.5 * (bottom - top)).rotated(self.angle);
        // Along its longer side, the way that turns it least.
        let is_long = half.x >= half.y;
        let turned = if is_long {
            self.angle
        } else {
            self.angle + FRAC_PI_2
        };
        Block {
            middle,
            half: if is_long {
                half
            } else {
                Point::new(half.y, half.x)
            },
            angle: (turned + FRAC_PI_2).rem_euclid(PI) - FRAC_PI_2,
        }
    }
}
