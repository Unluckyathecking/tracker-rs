//! Lab: how the circle was found before the program asked. Only for a comparison.

use super::crop::{Crop, Region};
use super::find::{MAX_RADIUS, MIN_RADIUS, Object};
use crate::geom::Point;
use crate::image::Yuv;
use std::f64::consts::TAU;

/// Used when no outline is found, for the user to adjust.
const USUAL_RADIUS: f64 = 15.0;

/// Weakest outline worth trusting, in grey levels.
const FAINT: f64 = 12.0;

/// Colour planes have half the detail, so they must stand out this much more.
const COLOUR_MARGIN: f64 = 2.0;

impl Object {
    /// Centre and size judged from the picture.
    pub fn under(image: &Yuv, click: Point) -> Self {
        let biggest = (image.width.min(image.height) as f64 / 3.0).clamp(MIN_RADIUS, MAX_RADIUS);
        let found = (0..3)
            .map(|plane| {
                let region = Region {
                    centre: click,
                    half: 2.2 * biggest + 8.0,
                };
                let outline = search(&Crop::cut(image, plane, region), click, biggest);
                (plane, outline)
            })
            .collect::<Vec<_>>();
        let (plane, best) = stands_out(&found, |o| o.edge);
        if best.edge < FAINT {
            return Self::sized(image, click, USUAL_RADIUS);
        }
        Self {
            centre: best.centre,
            radius: best.radius,
            plane,
        }
    }
}

/// The brightness plane, unless a colour plane is much clearer.
fn stands_out<T: Copy>(planes: &[(usize, T)], strength: impl Fn(&T) -> f64) -> (usize, T) {
    let colour = if strength(&planes[1].1) > strength(&planes[2].1) {
        planes[1]
    } else {
        planes[2]
    };
    if strength(&colour.1) > COLOUR_MARGIN * strength(&planes[0].1) {
        colour
    } else {
        planes[0]
    }
}

#[derive(Clone, Copy, Debug)]
struct Outline {
    centre: Point,
    radius: f64,
    /// Mean step in grey levels across the circle.
    edge: f64,
}

impl Outline {
    fn at(crop: &Crop, centre: Point, radius: f64) -> Self {
        let gap = (0.12 * radius).max(1.0);
        let step = ring(crop, centre, radius + gap) - ring(crop, centre, radius - gap);
        Self {
            centre,
            radius,
            edge: step.abs(),
        }
    }

    /// A marking can have a stronger edge than the object it is on, so let size
    /// count too.
    fn merit(&self) -> f64 {
        self.edge * self.radius.sqrt()
    }
}

/// Mean value around a circle.
fn ring(crop: &Crop, centre: Point, radius: f64) -> f64 {
    const AROUND: usize = 32;
    let sum: f32 = (0..AROUND)
        .map(|k| {
            let out = Point::new(radius, 0.0).rotated(TAU * k as f64 / AROUND as f64);
            let (x, y) = crop.inside(centre + out);
            crop.linear(x, y)
        })
        .sum();
    f64::from(sum) / AROUND as f64
}

/// Try circles of every size that hold the click, then sharpen the best.
fn search(crop: &Crop, click: Point, biggest: f64) -> Outline {
    const GROWTH: f64 = 1.12;
    let mut best = Outline::at(crop, click, MIN_RADIUS);
    let mut radius = MIN_RADIUS;
    while radius <= biggest {
        let step = (radius / 5.0).max(1.0);
        let reach = (0.9 * radius / step).floor() as i32;
        for j in -reach..=reach {
            for i in -reach..=reach {
                let away = Point::new(f64::from(i), f64::from(j)) * step;
                if away.length() <= 0.9 * radius {
                    let outline = Outline::at(crop, click + away, radius);
                    if outline.merit() > best.merit() {
                        best = outline;
                    }
                }
            }
        }
        radius *= GROWTH;
    }
    let mut step = (best.radius / 5.0).max(1.0);
    while step > 0.1 {
        let moves = [
            (step, 0.0, 0.0),
            (-step, 0.0, 0.0),
            (0.0, step, 0.0),
            (0.0, -step, 0.0),
            (0.0, 0.0, step),
            (0.0, 0.0, -step),
        ];
        let better = moves
            .iter()
            .filter(|m| best.radius + m.2 >= MIN_RADIUS)
            .map(|m| Outline::at(crop, best.centre + Point::new(m.0, m.1), best.radius + m.2))
            .max_by(|a, b| a.merit().total_cmp(&b.merit()));
        match better {
            Some(outline) if outline.merit() > best.merit() => best = outline,
            _ => step /= 2.0,
        }
    }
    best
}
