//! Whether the circle may have slid along the object.
//!
//! A circle drawn round part of a block on a ramp also holds the ramp, and perhaps the
//! hand that lets go. If those say more about the place than the block does, the best
//! match stays with them. What has changed in the picture hints at that: it is
//! explained better by the object being somewhere else than by its being here.
//!
//! This only says from when to look. It cannot tell a circle that has slid from one that
//! is still right. The camera has to stand still.

use super::crop::{Crop, Region};
use super::outline::has_edge;
use super::shape::{Block, Shape};
use super::{Fix, MAX_RADIUS, Object};
use crate::geom::Point;
use crate::image::Yuv;

/// Samples from the middle of the circle to its rim.
const FINE: i32 = 10;

/// Nearer than this, in radii, the object is where it was found.
const NEAR: f64 = 0.15;

/// Change that noise and blur can make, as a share of the object's own contrast.
const NOISE: f64 = 0.02;

/// The picture in which the object was clicked.
pub struct Start {
    image: Yuv,
    object: Object,
    /// From the place followed to the middle of the outline, and the circle that holds it all.
    middle: Point,
    radius: f64,
    /// Places on the object, spread evenly over it.
    spots: Vec<Spot>,
}

/// A place on the object, counted in samples from its middle.
type Spot = (i32, i32);

impl Start {
    /// `None` if the circle lies on an outline of its own, in brightness or in colour. Then it
    /// holds one thing, and a hand that lets go of it is no sign of anything. A circle of the
    /// largest size was most likely cut down to it, and lies inside something larger.
    pub fn new(image: &Yuv, object: &Object, block: Option<Block>) -> Option<Self> {
        let Object { centre, radius, .. } = *object;
        let around = Region {
            centre,
            half: 2.0 * radius + 8.0,
        };
        let is_one = |plane| has_edge(&Crop::cut(image, plane, around), centre, radius);
        // A rectangle lies on edges too, but one of them can be that of the ramp.
        let is_whole = block.is_none() && (radius >= MAX_RADIUS || (0..3).any(is_one));
        (!is_whole).then(|| Self {
            image: image.clone(),
            object: *object,
            middle: block.map_or(Point::default(), |block| block.middle),
            radius: block.map_or(radius, |block| block.half.length()),
            spots: spots(block),
        })
    }

    /// How many times more of what has changed is explained by the object being in some
    /// other place than by its being where it was found.
    pub fn doubt(&self, image: &Yuv, fix: &Fix) -> f64 {
        let radius = self.radius * fix.size;
        let middle = fix.pose().place(self.middle);
        let now = self.cut(image, middle, radius);
        let before = self.cut(&self.image, middle, radius);
        let place = |(i, j): Spot| fix.pose().place(self.offset((i, j)));
        // The object may be as far away as its own radius.
        let wide = -2 * FINE..=2 * FINE;
        let spots = wide.clone().flat_map(|j| wide.clone().map(move |i| (i, j)));
        let seen: Vec<(f64, f64)> = spots
            .map(|spot| (value_at(&now, place(spot)), value_at(&before, place(spot))))
            .collect();
        let row = 4 * FINE + 1;
        let index = |(i, j): Spot| ((j + 2 * FINE) * row + i + 2 * FINE) as usize;

        let (shown, contrast) = self.shown(|spot| seen[index(spot)].0);
        // The change that goes away if the object is here, and all else stood still.
        let explained = |away: Spot| {
            let gone = shown.iter().map(|((i, j), value)| {
                let (now, before) = seen[index((i + away.0, j + away.1))];
                ((now - before).powi(2) - (now - value).powi(2)).max(0.0)
            });
            gone.sum::<f64>() / shown.len() as f64 / contrast
        };
        let elsewhere = disc()
            .filter(|away| length(*away) > NEAR * f64::from(FINE))
            .map(explained)
            .fold(0.0, f64::max);
        elsewhere / (explained((0, 0)) + NOISE)
    }

    /// What the object shows at places spread evenly over it, as first seen but in the light
    /// it is in `now`, and how strong that is.
    fn shown(&self, now: impl Fn(Spot) -> f64) -> (Vec<(Spot, f64)>, f64) {
        let centre = self.object.centre;
        let first = self.cut(&self.image, centre + self.middle, self.radius);
        let pairs: Vec<(f64, f64)> = self
            .spots
            .iter()
            .map(|&spot| (value_at(&first, centre + self.offset(spot)), now(spot)))
            .collect();
        let (gain, base) = light(&pairs);
        let values: Vec<f64> = pairs.iter().map(|(v, _)| gain * v + base).collect();
        let count = values.len() as f64;
        let mean = values.iter().sum::<f64>() / count;
        let contrast = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / count;
        (
            self.spots.iter().copied().zip(values).collect(),
            contrast.max(1.0),
        )
    }

    /// From the place followed as first seen, in pixels.
    fn offset(&self, (i, j): Spot) -> Point {
        self.middle + Point::new(f64::from(i), f64::from(j)) * (self.radius / f64::from(FINE))
    }

    /// As much of a picture as is needed around a place, no finer than is needed.
    fn cut(&self, image: &Yuv, centre: Point, radius: f64) -> Crop {
        let region = Region {
            centre,
            half: 2.0 * radius + 8.0,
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

fn length((i, j): Spot) -> f64 {
    f64::from(i).hypot(f64::from(j))
}

/// The spots inside the outline.
fn spots(block: Option<Block>) -> Vec<Spot> {
    let Some(block) = block else {
        return disc().collect();
    };
    let shape = Shape::Block(block);
    let scale = block.half.length() / f64::from(FINE);
    let is_on = |(i, j): &Spot| {
        shape.out(Point::new(f64::from(*i), f64::from(*j)) * scale) < shape.narrow()
    };
    disc().filter(is_on).collect()
}

/// The spots inside the circle.
fn disc() -> impl Iterator<Item = Spot> {
    let line = -FINE..=FINE;
    line.clone()
        .flat_map(move |j| line.clone().map(move |i| (i, j)))
        .filter(|spot| length(*spot) < f64::from(FINE))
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
