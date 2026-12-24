//! Drawing a picture whose every place comes from somewhere else in the old one.

use super::{BLACK, Clip, NEUTRAL};
use crate::geom::Point;
use crate::image::Yuv;

/// Where each new value comes from, worked out once for a size of picture.
/// Values between old pixels are mixed from the four nearest.
pub(super) struct Warp {
    /// For brightness and for colour.
    places: [Vec<Place>; 2],
}

/// The upper left of four neighbouring values, and how far to go towards the
/// right and lower ones.
#[derive(Clone, Copy)]
struct Place {
    first: u32,
    right: u16,
    down: u16,
}

/// All the way to the next value.
const WHOLE: u32 = 1 << 11;
const OUTSIDE: u32 = u32::MAX;

/// For every filter that draws with a [`Warp`].
pub(super) const SMALL: &str = "Redrawing the picture makes small objects less exact. The centre of one with a radius of 3 pixels can be out by up to about 0.3 of a pixel going by its colour, or 0.07 going by its brightness. With a radius of 10 or more, it is up to 0.12 or 0.04.";

impl Warp {
    /// What a table for pictures like these takes: one place for every value.
    pub fn bytes(clip: Clip) -> f64 {
        // The two colours share theirs.
        let colour = clip.width.div_ceil(2) as f64 * clip.height.div_ceil(2) as f64;
        (clip.picture_bytes() - colour) * size_of::<Place>() as f64
    }

    /// `back` gives the place in the old picture for one in the new, which has the
    /// same size. Whatever comes from nowhere, or from outside, is black.
    pub fn new(clip: Clip, back: impl Fn(Point) -> Option<Point>) -> Self {
        let (width, height) = (clip.width, clip.height);
        let table = |shrink: usize| {
            let (w, h) = (width.div_ceil(shrink), height.div_ceil(shrink));
            let step = shrink as f64;
            let place = |i: usize| {
                let middle = Point::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
                match back(middle * step) {
                    Some(p) if inside(p, clip) => between(p * (1.0 / step), w, h),
                    _ => Place {
                        first: OUTSIDE,
                        right: 0,
                        down: 0,
                    },
                }
            };
            (0..w * h).map(place).collect()
        };
        Self {
            places: [table(1), table(2)],
        }
    }

    pub fn fill(&self, picture: &Yuv, plane: usize, top: usize, rows: &mut [u8]) {
        let (old, width, height) = picture.plane(plane);
        let nothing = if plane == 0 { BLACK } else { NEUTRAL };
        // A picture one pixel wide or high has no neighbour to mix with.
        let right = usize::from(width > 1);
        let down = if height > 1 { width } else { 0 };
        let places = &self.places[plane.min(1)][top * width..];
        for (new, place) in rows.iter_mut().zip(places) {
            if place.first == OUTSIDE {
                *new = nothing;
                continue;
            }
            let first = place.first as usize;
            let mix =
                |a: u32, b: u32, part: u16| a * (WHOLE - u32::from(part)) + b * u32::from(part);
            let line = |i: usize| mix(u32::from(old[i]), u32::from(old[i + right]), place.right);
            let sum = mix(line(first), line(first + down), place.down);
            *new = ((sum + WHOLE * WHOLE / 2) / (WHOLE * WHOLE)) as u8;
        }
    }
}

fn inside(p: Point, clip: Clip) -> bool {
    let (width, height) = (clip.width as f64, clip.height as f64);
    (0.0..=width).contains(&p.x) && (0.0..=height).contains(&p.y)
}

/// Pixel middles are at halves. In the half pixel along each edge, beyond the last
/// middle, the edge pixel carries on.
fn between(p: Point, width: usize, height: usize) -> Place {
    let split = |along: f64, count: usize| {
        let along = (along - 0.5).clamp(0.0, (count - 1) as f64);
        let first = (along as usize).min(count.saturating_sub(2));
        let part = ((along - first as f64) * f64::from(WHOLE)).round();
        (first, part as u16)
    };
    let ((x, right), (y, down)) = (split(p.x, width), split(p.y, height));
    Place {
        first: (y * width + x) as u32,
        right,
        down,
    }
}
