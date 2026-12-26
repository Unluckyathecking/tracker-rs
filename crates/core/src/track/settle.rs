//! Settling a circle on the edge it was chosen for.
//!
//! The outline that is offered may miss the edge in some directions, so on a ball that looks
//! longer than wide it can sit towards one end. Edges at both ends of a line are balanced.

use super::crop::{Crop, Region};
use super::find::{FAINT, MIN_RADIUS, Object};
use crate::geom::Point;
use crate::image::Yuv;
use std::f64::consts::TAU;

/// Directions looked at from the centre.
const AROUND: usize = 32;

/// Finest step in pixels.
const FINEST: f64 = 0.1;

/// How far the middle may end from where it was, as a share of the radius, and how many times
/// larger or smaller the circle may get. Beyond that it is no longer what was chosen. Close to
/// something with a stronger edge a circle is pulled over and grows, so it may grow less.
const AWAY: f64 = 0.2;
const GROWN: f64 = 1.1;
const SHRUNK: f64 = 1.15;

/// How many times larger than its outline a settled object is followed. Chosen because the
/// acceleration of made-up falls came out better with it, not derived.
const RIM: f64 = 1.1;

/// Smallest radius in pixels to settle. Those falls had balls from 14 to 24 px, and others from
/// 4.5 to 8 px that were followed to the wrong place more often when settled. In between nothing
/// is known.
const SMALLEST: f64 = 14.0;

impl Object {
    /// Move and resize so that the edge is as far away in opposite directions. `None` if it is
    /// small, if too few directions have an edge at both ends, or if that leads to something
    /// else, since what was chosen must never become another object.
    pub fn settled(self, image: &Yuv) -> Option<Self> {
        const ROUNDS: usize = 12;
        if self.radius < SMALLEST {
            return None;
        }
        let region = Region {
            centre: self.centre,
            half: 2.0 * self.radius + 8.0,
        };
        let crop = Crop::cut(image, self.plane, region);
        let mut best = self;
        for _ in 0..ROUNDS {
            let next = halfway(&crop, best)?;
            if !self.is_near(&next) {
                return None;
            }
            let moved = next.centre.distance(best.centre);
            best = next;
            if moved < 0.5 * FINEST {
                break;
            }
        }
        Some(best)
    }

    /// The circle to compare with the next pictures, for one that lies on its outline.
    pub fn with_rim(self) -> Self {
        Self {
            radius: RIM * self.radius,
            ..self
        }
    }

    fn is_near(&self, other: &Self) -> bool {
        self.centre.distance(other.centre) <= AWAY * self.radius
            && other.radius <= GROWN * self.radius
            && self.radius <= SHRUNK * other.radius
    }
}

/// The circle through the middle values of what each line through the centre says. A line
/// counts only if it has an edge at both ends.
fn halfway(crop: &Crop, from: Object) -> Option<Object> {
    const LINES: usize = AROUND / 2;
    let (mut x, mut y, mut sizes) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..LINES {
        let out = Point::new(1.0, 0.0).rotated(TAU * k as f64 / AROUND as f64);
        let (Some(there), Some(back)) = (edge(crop, from, out), edge(crop, from, out * -1.0))
        else {
            continue;
        };
        // Seen from beside the middle, a line of a circle has its own middle only part of the
        // way there, so this is done again until nothing moves.
        let middle = out * (0.5 * (there - back));
        x.push(middle.x);
        y.push(middle.y);
        sizes.push(0.5 * (there + back));
    }
    if sizes.len() < LINES / 2 {
        return None;
    }
    Some(Object {
        centre: from.centre + Point::new(median(x), median(y)),
        radius: median(sizes),
        ..from
    })
}

/// Distance to the strongest edge in one direction, if there is one worth trusting.
fn edge(crop: &Crop, from: Object, out: Point) -> Option<f64> {
    const REACH: f64 = 0.35;
    let gap = (0.06 * from.radius).max(1.0);
    let value = |away: f64| {
        let (x, y) = crop.inside(from.centre + out * away);
        f64::from(crop.linear(x, y))
    };
    let tries = (2.0 * REACH * from.radius / FINEST) as usize;
    let (away, step) = (0..=tries)
        .map(|n| (1.0 - REACH) * from.radius + n as f64 * FINEST)
        .map(|away| (away, (value(away + gap) - value(away - gap)).abs()))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (step >= FAINT).then_some(away)
}

fn median(mut all: Vec<f64>) -> f64 {
    all.sort_unstable_by(f64::total_cmp);
    let n = all.len();
    0.5 * (all[n / 2] + all[(n - 1) / 2])
}

impl Object {
    pub fn by_step(self, image: &Yuv) -> Option<Self> {
        let region = Region {
            centre: self.centre,
            half: 2.0 * self.radius + 8.0,
        };
        let crop = Crop::cut(image, self.plane, region);
        let (mut best, mut most) = (self, merit(&crop, &self));
        let mut step = (self.radius / 5.0).max(1.0);
        while step > FINEST {
            let better = neighbours(best, step)
                .into_iter()
                .filter(|one| one.radius >= MIN_RADIUS)
                .map(|one| (one, merit(&crop, &one)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match better {
                Some((one, merit)) if merit > most => (best, most) = (one, merit),
                _ => step /= 2.0,
            }
        }
        near_a(&self, &best).then_some(best)
    }
}

fn near_a(a: &Object, other: &Object) -> bool {
    let (small, big) = (a.radius.min(other.radius), a.radius.max(other.radius));
    a.centre.distance(other.centre) <= AWAY * a.radius && big <= 1.15 * small
}

fn neighbours(one: Object, step: f64) -> [Object; 6] {
    let moved = |x, y, r| Object {
        centre: one.centre + Point::new(x, y),
        radius: one.radius + r,
        ..one
    };
    [
        moved(step, 0.0, 0.0),
        moved(-step, 0.0, 0.0),
        moved(0.0, step, 0.0),
        moved(0.0, -step, 0.0),
        moved(0.0, 0.0, step),
        moved(0.0, 0.0, -step),
    ]
}

/// A marking can have a stronger edge than the object it is on, so let size count too.
fn merit(crop: &Crop, one: &Object) -> f64 {
    let gap = (0.12 * one.radius).max(1.0);
    let step = ring(crop, one.centre, one.radius + gap) - ring(crop, one.centre, one.radius - gap);
    step.abs() * one.radius.sqrt()
}

/// Mean value around a circle.
fn ring(crop: &Crop, centre: Point, radius: f64) -> f64 {
    let sum: f32 = (0..AROUND)
        .map(|k| {
            let out = Point::new(radius, 0.0).rotated(TAU * k as f64 / AROUND as f64);
            let (x, y) = crop.inside(centre + out);
            crop.linear(x, y)
        })
        .sum();
    f64::from(sum) / AROUND as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Pose, Scene};

    fn ball(centre: Point, radius: f64) -> (Scene, Yuv) {
        let scene = Scene {
            radius,
            texture: 0.0,
            ..Scene::default()
        };
        let picture = scene.render(Pose { centre, angle: 0.0 }, 1);
        (scene, picture)
    }

    #[test]
    fn a_circle_a_little_off_settles_on_the_ball() {
        let centre = Point::new(300.0, 200.0);
        let (scene, picture) = ball(centre, 20.0);
        for (off, size) in [(0.0, 1.0), (0.1, 1.0), (0.15, 0.95), (0.1, 1.1)] {
            let from = centre + Point::new(off * scene.radius, 0.0);
            let chosen = Object::sized(&picture, from, size * scene.radius);
            let found = chosen.settled(&picture).expect("near enough");
            assert!(
                found.centre.distance(centre) < 0.3,
                "{off}, {size}: {found:?}"
            );
            assert!(
                (found.radius - scene.radius).abs() < 0.7,
                "{off}, {size}: {found:?}"
            );
        }
    }

    #[test]
    fn it_never_becomes_something_else() {
        let centre = Point::new(300.0, 200.0);
        let (scene, picture) = ball(centre, 20.0);
        // So far off, or so much smaller, that settling on the ball would be a jump.
        for (off, size) in [(0.3, 1.0), (0.0, 0.85), (0.0, 1.2)] {
            let from = centre + Point::new(off * scene.radius, 0.0);
            let chosen = Object::sized(&picture, from, size * scene.radius);
            assert_eq!(chosen.settled(&picture), None, "{off}, {size}");
        }
        let wall = Object::sized(&picture, Point::new(100.0, 100.0), scene.radius);
        assert_eq!(wall.settled(&picture), None);
    }

    #[test]
    fn a_small_one_is_left_alone() {
        let centre = Point::new(300.0, 200.0);
        for (radius, is_settled) in [(8.0, false), (13.9, false), (14.0, true)] {
            let (_, picture) = ball(centre, radius);
            let chosen = Object::sized(&picture, centre, radius);
            assert_eq!(chosen.settled(&picture).is_some(), is_settled, "{radius}");
        }
    }
}
