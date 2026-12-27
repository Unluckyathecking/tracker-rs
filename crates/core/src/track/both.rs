//! The circle that was drawn, followed beside the rectangle that was found for it.
//!
//! Something that is neither round nor a block can lie before a plate that is. In the first
//! picture nothing tells which of the two was meant. Later the object goes and the plate
//! stays, so the circle is followed as well until the rectangle has moved away.

use super::shape::Block;
use super::{Fix, Hold, Miss, Object, Tracker};
use crate::image::Yuv;

/// Follows the object in the shape that turns out to fit it.
pub struct Both {
    tracker: Tracker,
    block: Option<Block>,
    /// The circle, while the rectangle can still be something behind the object.
    circle: Option<Circle>,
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
        })
    }

    /// The rectangle, as at the click, if that is what is followed.
    pub fn block(&self) -> Option<Block> {
        self.block
    }

    pub fn hold(&self) -> Hold {
        self.tracker.hold()
    }

    pub fn misses(&self) -> usize {
        self.tracker.misses()
    }

    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Fix, Miss> {
        let Some(mut circle) = self.circle.take() else {
            return self.tracker.step(image, time);
        };
        let beside = circle.tracker.step(image.clone(), time);
        circle.has_slid |= circle.tracker.hold() == Hold::Slid;
        let found = self.tracker.step(image.clone(), time);
        match circle.compare(&image, &found, &beside) {
            Meant::Rectangle => found,
            Meant::Unknown => {
                self.circle = Some(circle);
                found
            }
            Meant::Circle => {
                self.tracker = circle.tracker;
                self.block = None;
                if circle.has_slid {
                    self.tracker.hold = Hold::Slid;
                }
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

impl Circle {
    fn compare(
        &self,
        image: &Yuv,
        rectangle: &Result<Fix, Miss>,
        circle: &Result<Fix, Miss>,
    ) -> Meant {
        /// Movement that is no longer noise, in radii of the circle and in pixels.
        const MOVED: f64 = 0.1;
        const LEAST: f64 = 1.0;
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
