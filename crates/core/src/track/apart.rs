//! Whether the circle may have slid along the object.
//!
//! A circle drawn round part of a block on a ramp also holds the ramp, and perhaps the
//! hand that lets go. If those say more about the place than the block does, the best
//! match stays with them. What has changed in the picture hints at that: it is
//! explained better by the object being somewhere else than by its being here.
//!
//! This only says from when to look. It cannot tell a circle that has slid from one that
//! is still right.

use super::crop::{Crop, Region};
use super::outline::has_edge;
use super::{Fix, Object};
use crate::geom::Point;
use crate::image::Yuv;

/// Samples from the middle of the circle to its rim.
const FINE: i32 = 10;

/// How far away the object is looked for, in radii. Nearer than this it is where it
/// was found.
const NEAR: f64 = 0.15;
const FAR: f64 = 1.02;

/// Change that noise and blur can make, as a share of the object's own contrast.
const NOISE: f64 = 0.02;

/// The picture in which the object was clicked.
pub struct Start {
    image: Yuv,
    object: Object,
}

/// What the object shows at places spread evenly over it, and how strong that is.
struct Shown {
    samples: Vec<(Point, f64)>,
    contrast: f64,
}

impl Start {
    /// `None` if the circle lies on an outline of its own. Then it holds one thing.
    pub fn new(image: &Yuv, object: &Object) -> Option<Self> {
        let around = Region {
            centre: object.centre,
            half: 2.0 * object.radius + 8.0,
        };
        let crop = Crop::cut(image, object.plane, around);
        (!has_edge(&crop, object.centre, object.radius)).then(|| Self {
            image: image.clone(),
            object: *object,
        })
    }

    /// How many times more of what has changed is explained by the object being in some
    /// other place than by its being where it was found.
    pub fn doubt(&self, image: &Yuv, fix: &Fix) -> f64 {
        let radius = self.object.radius * fix.size;
        let now = self.cut(image, fix.centre, radius);
        let shown = self.shown(&now, fix);
        let before = self.cut(&self.image, fix.centre, radius);
        // The change that goes away if the object is here, and all else stood still.
        let explained = |away: Point| {
            let gone = shown.samples.iter().map(|(offset, value)| {
                let place = fix.pose().place(*offset) + away;
                let seen = value_at(&now, place);
                let stood = seen - value_at(&before, place);
                (stood * stood - (seen - value).powi(2)).max(0.0)
            });
            gone.sum::<f64>() / shown.samples.len() as f64 / shown.contrast
        };
        let elsewhere = disc(radius)
            .map(|away| away * FAR)
            .filter(|away| away.length() > NEAR * radius)
            .map(explained)
            .fold(0.0, f64::max);
        elsewhere / (explained(Point::default()) + NOISE)
    }

    /// The object as first seen, in the light of the picture it was found in.
    fn shown(&self, now: &Crop, fix: &Fix) -> Shown {
        let Object { centre, radius, .. } = self.object;
        let first = self.cut(&self.image, centre, radius);
        let offsets: Vec<Point> = disc(radius).collect();
        let pairs: Vec<(f64, f64)> = offsets
            .iter()
            .map(|o| {
                (
                    value_at(&first, centre + *o),
                    value_at(now, fix.pose().place(*o)),
                )
            })
            .collect();
        let (gain, base) = light(&pairs);
        let values: Vec<f64> = pairs.iter().map(|(v, _)| gain * v + base).collect();
        let count = values.len() as f64;
        let mean = values.iter().sum::<f64>() / count;
        let contrast = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / count;
        Shown {
            samples: offsets.into_iter().zip(values).collect(),
            contrast: contrast.max(1.0),
        }
    }

    /// As much of a picture as is needed around a place, no finer than is needed.
    fn cut(&self, image: &Yuv, centre: Point, radius: f64) -> Crop {
        let region = Region {
            centre,
            half: (1.0 + FAR) * radius + 8.0,
        };
        let mut crop = Crop::cut(image, self.object.plane, region);
        while f64::from(2 * crop.step) * f64::from(FINE) <= radius {
            crop = crop.halved();
        }
        crop
    }
}

fn value_at(crop: &Crop, place: Point) -> f64 {
    let (x, y) = crop.inside(place);
    f64::from(crop.linear(x, y))
}

/// Places spread evenly over a disc.
fn disc(radius: f64) -> impl Iterator<Item = Point> {
    let step = radius / f64::from(FINE);
    let line = -FINE..=FINE;
    line.clone()
        .flat_map(move |j| line.clone().map(move |i| (i, j)))
        .map(move |(i, j)| Point::new(f64::from(i), f64::from(j)) * step)
        .filter(move |o| o.length() < radius)
}

/// Contrast and brightness that turn the first of each pair into the second, going by
/// those that agree (Cauchy weights, as when matching).
fn light(pairs: &[(f64, f64)]) -> (f64, f64) {
    const ROUNDS: usize = 8;
    let (mut gain, mut base) = (1.0, 0.0);
    let mut weights = vec![1.0; pairs.len()];
    for _ in 0..ROUNDS {
        let sum = |f: &dyn Fn(f64, f64) -> f64| -> f64 {
            let terms = pairs.iter().zip(&weights);
            terms.map(|((a, b), w)| w * f(*a, *b)).sum()
        };
        let count = sum(&|_, _| 1.0);
        let (a0, b0) = (sum(&|a, _| a) / count, sum(&|_, b| b) / count);
        let spread = sum(&|a, _| (a - a0).powi(2)).max(1e-9);
        gain = (sum(&|a, b| (a - a0) * (b - b0)) / spread).clamp(0.3, 3.0);
        base = b0 - gain * a0;
        let left: Vec<f64> = pairs.iter().map(|(a, b)| b - gain * a - base).collect();
        let mut sizes: Vec<f64> = left.iter().map(|e| e.abs()).collect();
        sizes.sort_unstable_by(f64::total_cmp);
        let scale = 3.5 * sizes[sizes.len() / 2].max(0.5);
        weights = left
            .iter()
            .map(|e| 1.0 / (1.0 + (e / scale).powi(2)))
            .collect();
    }
    (gain, base)
}
