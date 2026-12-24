//! Finding the object under a click: the strongest circular edge around it
//! (Daugman 1993).

use super::crop::{Crop, Region};
use crate::geom::Point;
use crate::image::Yuv;
use std::f64::consts::TAU;

/// What to follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub centre: Point,
    pub radius: f64,
    /// Plane it stands out in: 0 for brightness, 1 and 2 for colour.
    pub plane: usize,
}

pub const MIN_RADIUS: f64 = 4.0;
pub const MAX_RADIUS: f64 = 200.0;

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

    /// Centre and size chosen by the user.
    pub fn sized(image: &Yuv, centre: Point, radius: f64) -> Self {
        let radius = radius.clamp(MIN_RADIUS, MAX_RADIUS);
        let region = Region {
            centre,
            half: 1.5 * radius + 8.0,
        };
        let spread = (0..3)
            .map(|plane| {
                (
                    plane,
                    spread(&Crop::cut(image, plane, region), centre, radius),
                )
            })
            .collect::<Vec<_>>();
        Self {
            centre,
            radius,
            plane: stands_out(&spread, |s| *s).0,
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

/// Standard deviation of the values in and just around a disc.
fn spread(crop: &Crop, centre: Point, radius: f64) -> f64 {
    let reach = 1.2 * radius;
    let (mut n, mut sum, mut squares) = (0.0, 0.0, 0.0);
    for j in 0..crop.height {
        for i in 0..crop.width {
            if crop.centre_of(i, j).distance(centre) <= reach {
                let v = f64::from(crop.data[j * crop.width + i]);
                (n, sum, squares) = (n + 1.0, sum + v, squares + v * v);
            }
        }
    }
    if n == 0.0 {
        return 0.0;
    }
    (squares / n - (sum / n).powi(2)).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Pose, Scene};

    fn check(scene: &Scene, centre: Point, click: Point, plane: usize) {
        let image = scene.render(Pose { centre, angle: 0.9 }, 3);
        let found = Object::under(&image, click);
        assert!(
            found.centre.distance(centre) < 0.12 * scene.radius,
            "{found:?}"
        );
        assert!(
            (found.radius / scene.radius - 1.0).abs() < 0.12,
            "{found:?}"
        );
        assert_eq!(found.plane, plane);
    }

    #[test]
    fn a_careless_click_finds_the_whole_ball() {
        let centre = Point::new(300.3, 200.8);
        for radius in [8.0, 14.0, 30.0, 70.0] {
            let scene = Scene {
                radius,
                noise: 5.0,
                ..Scene::default()
            };
            // On the middle, on the marking, and near the rim.
            for away in [
                Point::new(0.0, 0.0),
                Point::new(0.28, 0.35),
                Point::new(-0.5, 0.5),
            ] {
                check(&scene, centre, centre + away * radius, 0);
            }
        }
    }

    #[test]
    fn a_ball_that_differs_only_in_colour_is_found() {
        let scene = Scene {
            ball: [90.0, 90.0, 200.0],
            marking: [90.0, 90.0, 200.0],
            texture: 3.0,
            noise: 3.0,
            ..Scene::default()
        };
        check(
            &scene,
            Point::new(200.0, 150.0),
            Point::new(203.0, 146.0),
            2,
        );
    }

    #[test]
    fn with_nothing_there_the_click_is_kept() {
        let scene = Scene {
            noise: 3.0,
            ..Scene::default()
        };
        let pose = Pose {
            centre: Point::new(500.0, 400.0),
            angle: 0.0,
        };
        let click = Point::new(120.5, 88.0);
        let found = Object::under(&scene.render(pose, 1), click);
        assert_eq!((found.centre, found.radius), (click, USUAL_RADIUS));
    }
}
