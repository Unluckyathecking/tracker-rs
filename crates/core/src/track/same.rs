//! Whether what was found is the object, and not scenery that it has just left.
//!
//! The outline also holds some of what is beside and behind the object. That stays where it is
//! when the object goes, and can then be the best match. A match forgives any change of light,
//! so it does not mind that the object is missing. The last picture shows it: the inside of an
//! object does not change its brightness all at once.

use super::Object;
use super::crop::{Crop, Region};
use super::shape::{Block, Shape};
use super::view::Pose;
use crate::geom::Point;
use crate::image::Yuv;

/// How far around the object counts for how strongly it stands out, in narrow radii.
const AROUND: f64 = 1.3;

/// The part inside the outline that is sure to be the object, in narrow radii.
const INSIDE: f64 = 0.7;

/// Largest change inside from one picture to the next, as a share of the contrast (variance).
const JUMP: f64 = 0.4;

/// Places from the middle to the nearest part of the outline.
const APART: f64 = 8.0;

/// Where the object is, or is thought to be, in one picture.
pub struct Seen<'a> {
    pub image: &'a Yuv,
    pub pose: Pose,
}

/// Whether the outline holds the same thing in both pictures.
pub fn is_same(object: &Object, block: Option<&Block>, before: &Seen, now: &Seen) -> bool {
    let shape = Shape::of(object, block, 0.0, 1.0);
    let middle = block.map_or(Point::default(), |block| block.middle);
    let values = |seen: &Seen, places: &[Point]| -> Vec<f64> {
        let size = seen.pose.size;
        let region = Region {
            centre: seen.pose.place(middle),
            half: shape.reach(AROUND) * size + 8.0,
        };
        // No finer than the places are apart.
        let mut crop = Crop::cut(seen.image, object.plane, region);
        while f64::from(2 * crop.step) * APART <= AROUND * shape.narrow() * size {
            crop = crop.halved();
        }
        let value = |place: &Point| {
            let (x, y) = crop.inside(seen.pose.place(middle + *place));
            f64::from(crop.linear(x, y))
        };
        places.iter().map(value).collect()
    };
    let old = values(before, &shape.spots(AROUND));
    let average = mean(&old);
    let contrast = mean(
        &old.iter()
            .map(|v| (v - average).powi(2))
            .collect::<Vec<_>>(),
    );
    let inside = shape.spots(INSIDE);
    let changes: Vec<f64> = values(before, &inside)
        .iter()
        .zip(values(now, &inside))
        .map(|(old, new)| (new - old).powi(2))
        .collect();
    mean(&changes) <= JUMP * contrast.max(1.0)
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}
