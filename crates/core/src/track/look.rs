//! One remembered look of the object, and finding it again.

use super::crop::Crop;
use super::shape::{Block, Shape};
use super::view::{Match, Pose, View};
use super::{ALIKE, Fix, Miss, Object};
use crate::geom::{Cov2, Point};
use crate::image::Yuv;

/// Two places closer in score than this cannot be told apart.
pub const TOO_CLOSE: f64 = 0.03;

/// A view, and how the followed point sits in it.
pub struct Look {
    pub view: View,
    /// From the middle of the view to the point.
    offset: Point,
    angle: f64,
    size: f64,
    cov: Cov2,
}

impl Look {
    pub fn take(image: &Yuv, object: &Object, block: Option<&Block>, fix: &Fix) -> Option<Self> {
        let shape = Shape::of(object, block, fix.angle, fix.size);
        let middle = match shape {
            Shape::Disc(_) => fix.centre,
            Shape::Block(block) => fix.centre + block.middle,
        };
        let view = View::new(image, object.plane, middle, shape)?;
        Some(Self {
            offset: fix.centre - view.middle(),
            view,
            angle: fix.angle,
            size: fix.size,
            cov: fix.cov,
        })
    }

    /// How the view would be posed with the object as given.
    pub fn posed(&self, object: Pose) -> Pose {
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
            cov: found.cov + found.pose.carry(self.cov),
            score: found.score,
            angle: self.angle + found.pose.angle,
            size: self.size * found.pose.size,
        }
    }

    /// Good matches near where the object should be, in no order.
    pub fn matches(&self, crops: &[Crop], near: Pose, reach: f64) -> Vec<Fix> {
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
    pub fn find(&self, crops: &[Crop], near: Pose, reach: f64) -> Result<Fix, Miss> {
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
            .find(|f| self.view.apart(f.centre - first.centre, self.posed(near)) > apart);
        match rival {
            Some(r) if worth(&first) - worth(r) < TOO_CLOSE && r.score > ALIKE => Err(Miss::Tied),
            _ => Ok(first),
        }
    }
}

/// A find, and the view that made it.
pub struct Sight<'a> {
    pub fix: Fix,
    pub by: &'a Look,
    /// How much it is like the first view there.
    pub first: f64,
}
