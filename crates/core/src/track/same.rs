//! Whether what was found is the object, and not scenery that it has just left.
//!
//! The circle also holds some of what is beside and behind the object. That stays where it is
//! when the object goes, and can then be the best match. A match forgives any change of light,
//! so it does not mind that the object is missing. The last picture shows it: the inside of an
//! object does not change its brightness all at once.

use super::crop::{Crop, Region};
use super::view::Pose;
use crate::geom::Point;
use crate::image::Yuv;

/// Samples from the middle of the circle to its rim.
const FINE: i32 = 8;

/// How far around the object counts for how strongly it stands out, in radii.
const AROUND: f64 = 1.3;

/// The part of the circle that is sure to be the object, in radii.
const INSIDE: f64 = 0.7;

/// Largest change inside from one picture to the next, as a share of the contrast (variance).
const JUMP: f64 = 0.4;

/// Where the object is, or is thought to be, in one picture.
pub struct Seen<'a> {
    pub image: &'a Yuv,
    pub pose: Pose,
}

/// Whether the circle, which had this radius at the click, holds the same thing in both
/// pictures.
pub fn is_same(plane: usize, radius: f64, before: &Seen, now: &Seen) -> bool {
    let was = Values::around(before, plane, radius);
    let is = Values::around(now, plane, radius);
    let old: Vec<f64> = spots(AROUND).map(|away| was.at(away)).collect();
    let middle = mean(old.iter().copied());
    let contrast = mean(old.iter().map(|value| (value - middle).powi(2)));
    let change = mean(spots(INSIDE).map(|away| (is.at(away) - was.at(away)).powi(2)));
    change <= JUMP * contrast.max(1.0)
}

/// Places spread evenly over a disc, in radii of the object from its middle.
fn spots(reach: f64) -> impl Iterator<Item = Point> {
    let line = -2 * FINE..=2 * FINE;
    line.clone()
        .flat_map(move |j| line.clone().map(move |i| (i, j)))
        .map(|(i, j)| Point::new(f64::from(i), f64::from(j)) * (1.0 / f64::from(FINE)))
        .filter(move |away| away.length() <= reach)
}

/// One plane of a picture around the object, no finer than is needed.
struct Values {
    crop: Crop,
    pose: Pose,
    radius: f64,
}

impl Values {
    fn around(seen: &Seen, plane: usize, radius: f64) -> Self {
        let pose = seen.pose;
        let reach = AROUND * radius * pose.size;
        let region = Region {
            centre: pose.centre,
            half: reach + 8.0,
        };
        let mut crop = Crop::cut(seen.image, plane, region);
        while f64::from(2 * crop.step) * f64::from(FINE) <= reach {
            crop = crop.halved();
        }
        Self { crop, pose, radius }
    }

    /// The value at a place given in radii from the middle, turned as the object is.
    fn at(&self, away: Point) -> f64 {
        let (x, y) = self.crop.inside(self.pose.place(away * self.radius));
        f64::from(self.crop.linear(x, y))
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (count, sum) = values.fold((0.0, 0.0), |(n, sum), value| (n + 1.0, sum + value));
    sum / count
}
