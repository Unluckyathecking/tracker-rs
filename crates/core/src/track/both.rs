//! The circle that was drawn, followed beside the rectangle that was found for it.
//!
//! Something that is neither round nor a block can lie before a plate that is. In the first
//! picture nothing tells which of the two was meant. Later the object goes and the plate
//! stays, so the circle is followed as well until the rectangle has moved away.
//!
//! An object can be so blurred by its movement that its size seems to jump. Where it is lost for
//! that, a second tracker goes on alone until the first one finds the object again.

use super::shape::Block;
use super::{Fix, Hold, Miss, Object, Tracker};
use crate::follow::GIVE_UP;
use crate::image::Yuv;

/// Follows the object in the shape that turns out to fit it.
pub struct Both {
    tracker: Tracker,
    block: Option<Block>,
    /// The circle, while the rectangle can still be something behind the object.
    circle: Option<Circle>,
    /// The picture of the click.
    first: Yuv,
    /// What goes on alone, while the object is lost to the tracker.
    alone: Option<Tracker>,
    /// It was said that all places since then are to be checked.
    is_told: bool,
    hold: Hold,
}

struct Circle {
    tracker: Tracker,
    /// As both began.
    object: Object,
    block: Block,
    /// It may have slid along a block, so where it is says nothing about the rectangle.
    has_slid: bool,
}

impl Both {
    /// `None` if the patch is featureless.
    pub fn new(image: &Yuv, object: Object, block: Option<Block>, time: f64) -> Option<Self> {
        let beside = |block: Block| {
            Some(Circle {
                tracker: Tracker::new(image, object, time)?,
                object,
                block,
                has_slid: false,
            })
        };
        Some(Self {
            tracker: Tracker::shaped(image, object, block, time)?,
            block,
            circle: block.and_then(beside),
            first: image.clone(),
            alone: None,
            is_told: false,
            hold: Hold::Firm,
        })
    }

    /// The rectangle, as at the click, if that is what is followed.
    pub fn block(&self) -> Option<Block> {
        self.block
    }

    /// Whether it is still on the same part, and the rectangle not drawn to a plate.
    pub fn hold(&self) -> Hold {
        self.hold
    }

    pub fn misses(&self) -> usize {
        let misses = self.tracker.misses();
        let alone = self.alone.as_ref().map_or(misses, Tracker::misses);
        misses.min(alone)
    }

    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        let is_given_up = self.alone.is_some() && self.tracker.misses() >= GIVE_UP;
        let found = if is_given_up {
            Err(Miss::Unlike)
        } else {
            self.known(image.clone(), time)
        };
        if found.is_ok() {
            self.alone = None;
            return found;
        }
        let is_first_miss = found == Err(Miss::Unlike) && self.tracker.misses() == 1;
        let alone = if is_first_miss {
            Some(self.tracker.alone(&self.first))
        } else {
            self.alone.take()
        };
        let Some(mut alone) = alone else {
            return found;
        };
        let by_alone = alone.step(image, time);
        if by_alone.is_ok() {
            self.hold = if self.is_told { Hold::Firm } else { Hold::Slid };
            self.is_told = true;
        } else if is_first_miss {
            return found;
        }
        self.alone = Some(alone);
        by_alone.or(found)
    }

    /// Follow it by what is known to be the object.
    fn known(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        let Some(mut circle) = self.circle.take() else {
            let found = self.tracker.step(image, time);
            self.hold = self.tracker.hold();
            return found;
        };
        let beside = circle.tracker.step(image.clone(), time);
        circle.has_slid |= circle.tracker.hold() == Hold::Slid;
        let found = self.tracker.step(image.clone(), time);
        self.hold = self.tracker.hold();
        match circle.compare(&image, &found, &beside) {
            Meant::Rectangle => found,
            Meant::Unknown => {
                if self.hold == Hold::Firm && circle.has_parted(&found, &beside) {
                    self.hold = Hold::Unsure;
                }
                self.circle = Some(circle);
                found
            }
            Meant::Circle => {
                // The places since the two parted are between the object and the plate.
                circle.tracker.has_slid = true;
                self.tracker = circle.tracker;
                self.block = None;
                self.hold = Hold::Slid;
                beside
            }
        }
    }
}

enum Meant {
    Rectangle,
    Circle,
    Unknown,
}

/// Movement that is no longer noise, in pixels.
const LEAST: f64 = 1.0;

impl Circle {
    /// Whether the two are at different places. It is too early to say which is right.
    fn has_parted(&self, rectangle: &Result<Fix, Miss>, circle: &Result<Fix, Miss>) -> bool {
        const PARTED: f64 = 0.05;
        let (Ok(rectangle), Ok(circle)) = (rectangle, circle) else {
            return false;
        };
        let apart = rectangle.centre.distance(circle.centre);
        !self.has_slid && apart > (PARTED * self.object.radius).max(LEAST)
    }

    fn compare(
        &self,
        image: &Yuv,
        rectangle: &Result<Fix, Miss>,
        circle: &Result<Fix, Miss>,
    ) -> Meant {
        /// The same in radii of the circle.
        const MOVED: f64 = 0.1;
        /// The plate can be drawn along a little by what leaves it.
        const STAYED: f64 = 0.5;
        let moved = |fix: &Fix| fix.centre.distance(self.object.centre);
        let clear = (MOVED * self.object.radius).max(LEAST);
        let circle = circle.as_ref().map_or(0.0, moved);
        let is_plate = match rectangle {
            Ok(fix) => !self.has_slid && moved(fix) < STAYED * circle,
            // Lost, though what it was drawn round is still there.
            Err(_) => self.block.is_still_there(image, &self.object),
        };
        if circle > clear && is_plate {
            return Meant::Circle;
        }
        match rectangle {
            // A plate would have been left behind by now.
            Ok(fix) if moved(fix) > self.block.half.length() => Meant::Rectangle,
            _ => Meant::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Cov2, Point};
    use crate::synth::Slide;

    /// In films of a book at rest, a small circle slid along it and was taken for the object.
    #[test]
    fn a_circle_that_has_slid_says_nothing_against_the_rectangle() {
        let slide = Slide::new(1000);
        let image = slide.picture(0);
        let (off, radius) = slide.drag;
        let object = Object::sized(&image, slide.at(0.0) + off, radius);
        let block = Block::around(&image, &object).expect("a rectangle");
        let at = |moved: f64| {
            Ok(Fix {
                centre: object.centre + Point::new(moved * object.radius, 0.0),
                cov: Cov2::default(),
                score: 1.0,
                angle: 0.0,
                size: 1.0,
            })
        };
        let is_circle = |has_slid| {
            let circle = Circle {
                tracker: Tracker::new(&image, object, 0.0).unwrap(),
                object,
                block,
                has_slid,
            };
            let meant = circle.compare(&image, &at(0.0), &at(0.5));
            matches!(meant, Meant::Circle)
        };
        assert!(is_circle(false));
        assert!(!is_circle(true));
    }
}
