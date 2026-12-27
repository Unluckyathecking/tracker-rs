//! Whether what was found is the object, and not scenery that it has just left.
//!
//! The outline also holds some of what is beside and behind the object. That stays where it is
//! when the object goes, and can then be the best match. A match forgives any change of light,
//! so it does not mind that the object is missing. The last picture shows it: the inside of an
//! object does not change its brightness all at once, unless the light does.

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

/// What is farther out than this was not covered by the object, in narrow radii.
const OUTSIDE: f64 = 1.1;

/// Largest change inside from one picture to the next, as a share of the contrast (variance).
const JUMP: f64 = 0.4;

/// Places from the middle to the nearest part of the outline.
const APART: f64 = 8.0;

/// Nothing gets brighter than this, whatever the light.
const WHITE: f64 = 250.0;

/// Where the object is, or is thought to be, in one picture.
pub struct Seen<'a> {
    pub image: &'a Yuv,
    pub pose: Pose,
}

impl Seen<'_> {
    /// The values of a plane at places that are found from the pose.
    fn values(&self, plane: usize, region: Region, step: f64, places: &[Point]) -> Vec<f64> {
        let mut crop = Crop::cut(self.image, plane, region);
        while f64::from(2 * crop.step) <= step {
            crop = crop.halved();
        }
        let value = |place: &Point| {
            let (x, y) = crop.inside(*place);
            f64::from(crop.linear(x, y))
        };
        places.iter().map(value).collect()
    }
}

/// Whether the outline holds the same thing in both pictures, or something that has come there
/// from elsewhere. A change of light is taken out first.
pub fn is_same(object: &Object, block: Option<&Block>, before: &Seen, now: &Seen) -> bool {
    let plane = object.plane;
    let shape = Shape::of(object, block, 0.0, 1.0);
    let middle = block.map_or(Point::default(), |block| block.middle);
    let values = |seen: &Seen, posed: &Pose, places: &[Point]| {
        let region = Region {
            centre: posed.place(middle),
            half: shape.reach(AROUND) * posed.size + 8.0,
        };
        let places: Vec<Point> = places.iter().map(|p| posed.place(middle + *p)).collect();
        // No finer than the places are apart.
        let step = AROUND * shape.narrow() * posed.size / APART;
        seen.values(plane, region, step, &places)
    };
    let around = values(before, &before.pose, &shape.spots(AROUND));
    let average = mean(around.iter().copied());
    let contrast = mean(around.iter().map(|v| (v - average).powi(2)));

    let inside = shape.spots(INSIDE);
    let [old, new] = [before, now].map(|seen| values(seen, &seen.pose, &inside));
    // Scenery stood there already, which shows where the object did not cover it.
    let covered = before.pose.place(middle);
    let seen_before: Vec<Point> = inside
        .into_iter()
        .filter(|place| {
            let from_middle = now.pose.place(middle + *place) - covered;
            shape.share(from_middle, before.pose) > OUTSIDE
        })
        .collect();
    let [there, here] = [before, now].map(|seen| values(seen, &now.pose, &seen_before));
    Light::on(&shape, middle, before, now).iter().any(|light| {
        let most = JUMP * contrast.max(1.0) + light.unsure(plane, &old);
        light.change(plane, &old, &new) <= most || light.change(plane, &there, &here) > most
    })
}

/// How the light around the object has changed, as when a lamp flickers or the camera sets its
/// exposure.
struct Light {
    /// How many times brighter it has become.
    gain: f64,
    /// How much that differs from place to place.
    spread: f64,
}

impl Light {
    /// Scenery shows it. Light can come from one side, and a shutter that rolls makes bands of
    /// it, so only what is near counts. What moves there covers less than half of it, so the
    /// median leaves it out. What is white in one of the pictures says only that the light has
    /// changed at least so much, so this is told without it and with it.
    fn on(shape: &Shape, middle: Point, before: &Seen, now: &Seen) -> [Self; 2] {
        /// How far out scenery is looked at, in narrow radii.
        const NEAR: f64 = 3.0;
        /// Between two places, in narrow radii.
        const APART: f64 = 1.0 / 3.0;
        let centre = before.pose.place(middle);
        let step = APART * shape.narrow() * before.pose.size;
        let half = shape.reach(NEAR) * before.pose.size;
        let is_scenery = |place: &Point| {
            let is_in = |v: f64, size: usize| (0.0..size as f64).contains(&v);
            is_in(place.x, before.image.width)
                && is_in(place.y, before.image.height)
                && [before, now].iter().all(|seen| {
                    let from_middle = *place - seen.pose.place(middle);
                    shape.share(from_middle, seen.pose) > AROUND
                })
        };
        let across = || {
            let steps = (half / step).ceil() as i32;
            (-steps..=steps).map(|k| step * f64::from(k))
        };
        let places: Vec<Point> = across()
            .flat_map(|y| across().map(move |x| centre + Point::new(x, y)))
            .filter(is_scenery)
            .collect();
        let region = Region {
            centre,
            half: half + 8.0,
        };
        let [old, new] = [before, now].map(|seen| seen.values(0, region, step, &places));
        let gains = |is_known: fn(f64, f64) -> bool| -> Vec<f64> {
            let both = old.iter().zip(&new);
            both.filter(|(old, new)| is_known(**old, **new))
                .map(|(old, new)| new.max(1.0) / old.max(1.0))
                .collect()
        };
        [
            gains(|old, new| old.max(new) < WHITE),
            gains(|old, new| old.min(new) < WHITE),
        ]
        .map(Self::from_gains)
    }

    fn from_gains(mut gains: Vec<f64>) -> Self {
        let gain = median(&mut gains).unwrap_or(1.0);
        gains.iter_mut().for_each(|v| *v = (*v - gain).abs());
        let spread = median(&mut gains).unwrap_or(0.0);
        Self { gain, spread }
    }

    /// Mean squared change between two pictures that the light does not account for.
    fn change(&self, plane: usize, old: &[f64], new: &[f64]) -> f64 {
        mean(old.iter().zip(new).map(|(old, new)| {
            let dark = dark(plane);
            let expected = (dark + (old - dark) * self.gain).min(255.0);
            // How bright something white really was is not known.
            let can_be = plane == 0 && *old >= WHITE && *new > expected;
            if can_be {
                0.0
            } else {
                (new - expected).powi(2)
            }
        }))
    }

    /// The same that the light can account for, because it is not the same everywhere.
    fn unsure(&self, plane: usize, old: &[f64]) -> f64 {
        const SPREADS: f64 = 2.0;
        mean(
            old.iter()
                .map(|v| (SPREADS * self.spread * (v - dark(plane))).powi(2)),
        )
    }
}

/// The value without light. Without colour the other two planes are at 128 in any light.
fn dark(plane: usize) -> f64 {
    if plane == 0 { 0.0 } else { 128.0 }
}

fn median(values: &mut [f64]) -> Option<f64> {
    let middle = values.len() / 2;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(middle, f64::total_cmp).1)
}

fn mean(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1);
    values.sum::<f64>() / count as f64
}
