//! Closed edges around a click.
//!
//! The mean step across a circle (Daugman 1993) is large wherever one strong line
//! passes. So ask instead for the step that most directions reach: a line fills
//! only a few of them, and an object's own edge nearly all. The step must also beat
//! the steps along the inside of the circle, or it is only the pattern of a wall.

use super::crop::Crop;
use super::find::{FAINT, MIN_RADIUS};
use crate::geom::Point;
use std::f64::consts::TAU;

/// Directions looked at from the centre.
const AROUND: usize = 32;

/// Directions that may miss the edge, for a string, a finger or a marking that
/// reaches it.
const SPARE: usize = AROUND / 4;

/// How far from the middle a click may be, as a share of the radius.
const HOLDS: f64 = 0.9;

/// Distance either side of the circle at which the step is taken, as a share of
/// the radius. The first is wide enough for the gaps between the circles tried.
const WIDE: f64 = 0.2;
const USUAL: f64 = 0.12;

/// The smallest circle tried can settle on something smaller still, such as a glint
/// on a ball, so a size below this only says that something small is there.
pub const MEASURED: f64 = 1.25 * MIN_RADIUS;

/// A circle that an edge follows.
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    pub centre: Point,
    pub radius: f64,
    /// Step across it in grey levels that three quarters of the directions reach,
    /// less the step along it that as many stay below.
    pub edge: f64,
    /// Middle value along the inside of it.
    pub inside: f64,
    /// Share of all directions in which it lies right on an edge.
    pub whole: f64,
}

impl Outline {
    /// `None` unless its edge is stronger than `beat`.
    fn at(crop: &Crop, centre: Point, radius: f64, gap: f64, beat: f64) -> Option<Self> {
        // Neighbouring directions one after another would share one weak place, and
        // spreading them out rejects a poor circle sooner.
        const STRIDE: usize = 11;
        let (mut across, mut inside) = ([0.0; AROUND], [0.0; AROUND]);
        let mut weak = 0;
        for k in (0..AROUND).map(|n| n * STRIDE % AROUND) {
            (inside[k], across[k]) = step(crop, centre, radius, gap, k);
            weak += usize::from(across[k] <= beat);
            if weak > SPARE {
                return None;
            }
        }
        let mut along: [f64; AROUND] =
            std::array::from_fn(|k| (inside[k] - inside[(k + 1) % AROUND]).abs());
        across.sort_unstable_by(f64::total_cmp);
        along.sort_unstable_by(f64::total_cmp);
        inside.sort_unstable_by(f64::total_cmp);
        let edge = across[SPARE] - along[AROUND - 1 - SPARE];
        (edge > beat).then_some(Self {
            centre,
            radius,
            edge,
            inside: inside[AROUND / 2],
            whole: 0.0,
        })
    }

    /// Whether the place clicked looks like the inside of this. If not, it could be a
    /// glint or a marking, but also a small ball passing in front.
    pub fn is_like(&self, crop: &Crop, click: Point) -> bool {
        let (x, y) = crop.inside(click);
        (f64::from(crop.linear(x, y)) - self.inside).abs() < 0.5 * self.edge
    }

    /// Whether the place clicked differs from what is around it in most directions, as
    /// something in front would even when it is too smeared to have an outline. Shading
    /// changes a ball towards one side only. Give it a crop with the noise averaged out.
    ///
    /// Something large is as likely to be a board. What passes in front can then be close
    /// to the rim, or its smear run out past it, so look nearer the rim and ask sooner.
    pub fn has_in_front(&self, crop: &Crop, click: Point) -> bool {
        const NEAR: i32 = 4;
        const LARGE: f64 = 40.0;
        let (within, enough) = if self.radius < LARGE {
            (0.8, AROUND - SPARE)
        } else {
            (0.85, AROUND * 5 / 8)
        };
        let value = |place: Point| {
            let (x, y) = crop.inside(place);
            f64::from(crop.linear(x, y))
        };
        let here = value(click);
        let differs = |k: &usize| {
            (NEAR..)
                .map(|distance| click + towards(*k) * f64::from(distance))
                .take_while(|p| p.distance(self.centre) < within * self.radius)
                .any(|p| (value(p) - here).abs() > FAINT)
        };
        (0..AROUND).filter(differs).count() >= enough
    }

    /// Move and resize to the strongest edge nearby.
    fn settled(self, crop: &Crop, click: Point) -> Option<Self> {
        let edge = |centre, radius, beat| {
            Self::at(crop, centre, radius, USUAL, beat).map_or(0.0, |o| o.edge)
        };
        let (centre, radius) = climb(self.centre, self.radius, USUAL, click, edge);
        Self::at(crop, centre, radius, USUAL, 0.0)
    }

    /// Fit it to the edge in every direction. The spare ones could be on something
    /// else, and any circle within the gap of an edge sees all of the step, so count
    /// them all and look ever closer. No direction counts for more than the edge as a
    /// whole, or a strong line would pull the circle over.
    fn fitted(self, crop: &Crop, click: Point) -> Option<Self> {
        let (mut centre, mut radius) = (self.centre, self.radius);
        let (mut gap, mut whole) = (USUAL, 0.0);
        loop {
            let reached = |centre, radius, _| {
                let steps = (0..AROUND).map(|k| step(crop, centre, radius, gap, k).1);
                steps.map(|s| s.min(self.edge)).sum::<f64>() / AROUND as f64
            };
            let closer = climb(centre, radius, gap, click, reached);
            // An edge too soft or uneven for this gap has been placed well enough.
            if gap < USUAL && reached(closer.0, closer.1, 0.0) < 0.5 * self.edge {
                break;
            }
            (centre, radius) = closer;
            let on_edge = (0..AROUND)
                .filter(|k| step(crop, centre, radius, gap, *k).1 > 0.5 * self.edge)
                .count();
            whole = on_edge as f64 / AROUND as f64;
            if gap * radius <= 1.0 {
                break;
            }
            gap /= 2.0;
        }
        Some(Self {
            whole,
            ..Self::at(crop, centre, radius, USUAL, 0.0)?
        })
    }
}

fn towards(direction: usize) -> Point {
    Point::new(1.0, 0.0).rotated(TAU * direction as f64 / AROUND as f64)
}

/// The value just inside a circle in one direction, and the size of the step across
/// it. What is behind an object may be darker in one place and lighter in another,
/// so its sign does not matter.
fn step(crop: &Crop, centre: Point, radius: f64, gap: f64, direction: usize) -> (f64, f64) {
    let gap = (gap * radius).max(1.0);
    let out = towards(direction);
    let value = |distance: f64| {
        let (x, y) = crop.inside(centre + out * distance);
        f64::from(crop.linear(x, y))
    };
    let inside = value(radius - gap);
    (inside, (value(radius + gap) - inside).abs())
}

/// Move and resize a circle in ever smaller steps while the score rises. It goes on
/// holding the click. The score is also told what it has to beat.
fn climb(
    mut centre: Point,
    mut radius: f64,
    gap: f64,
    click: Point,
    score: impl Fn(Point, f64, f64) -> f64,
) -> (Point, f64) {
    let mut best = score(centre, radius, 0.0);
    let mut step = (gap * radius).max(0.5);
    while step > 0.05 {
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
            .map(|m| (centre + Point::new(m.0, m.1), radius + m.2))
            .filter(|(c, r)| *r >= MIN_RADIUS && c.distance(click) <= HOLDS * r)
            .map(|(c, r)| (c, r, score(c, r, best)))
            .max_by(|a, b| a.2.total_cmp(&b.2));
        match better {
            Some((c, r, score)) if score > best => (centre, radius, best) = (c, r, score),
            _ => step /= 2.0,
        }
    }
    (centre, radius)
}

/// Whether what is in the middle of a circle goes on past its rim. Then it holds only
/// part of something. A pattern on the object can hide this.
pub fn goes_on(crop: &Crop, centre: Point, radius: f64) -> bool {
    /// Places looked at from the middle to the rim, and how far past it to look.
    const PLACES: usize = 20;
    const PAST: usize = 3;
    /// Fewer directions could be a string, or a line behind the object.
    const FEW: usize = 2;
    let value = |out: Point| {
        let (x, y) = crop.inside(centre + out);
        f64::from(crop.linear(x, y))
    };
    let middle = (0..AROUND).map(|k| value(towards(k) * (0.08 * radius)));
    let middle = middle.sum::<f64>() / AROUND as f64;
    let same = |k: usize| {
        let step = radius / PLACES as f64;
        let mut places = (1..=PLACES + PAST).map(|n| towards(k) * (step * n as f64));
        places.all(|out| (value(out) - middle).abs() < FAINT)
    };
    (0..AROUND).filter(|k| same(*k)).count() >= FEW
}

/// Whether a circle chosen by the user lies on an edge that goes all the way round, or
/// nearly does.
pub fn has_edge(crop: &Crop, centre: Point, radius: f64) -> bool {
    let near = Outline::at(crop, centre, radius, WIDE, 0.0);
    let settled = near.and_then(|o| o.settled(crop, centre));
    settled.is_some_and(|o| {
        let grown = o.radius / radius;
        o.edge >= FAINT && (0.75..1.33).contains(&grown) && o.centre.distance(centre) < 0.3 * radius
    })
}

/// The best circle of every size that holds the click and has an edge of at least
/// `faint`. Several can be the same thing.
pub fn closed(crop: &Crop, click: Point, biggest: f64, faint: f64) -> Vec<Outline> {
    const GROWTH: f64 = 1.12;
    let sizes = std::iter::successors(Some(MIN_RADIUS), |r| Some(r * GROWTH));
    sizes
        .take_while(|r| *r <= biggest)
        .filter_map(|radius| best_of_size(crop, click, radius)?.settled(crop, click))
        .filter(|o| o.edge >= faint)
        .filter_map(|o| o.fitted(crop, click))
        .filter(|o| o.edge >= faint)
        .collect()
}

/// The strongest edge at one size, tried on a grid of centres.
fn best_of_size(crop: &Crop, click: Point, radius: f64) -> Option<Outline> {
    let step = (0.1 * radius).max(0.5);
    let reach = (HOLDS * radius / step).floor() as i32;
    let mut best: Option<Outline> = None;
    for j in -reach..=reach {
        for i in -reach..=reach {
            let away = Point::new(f64::from(i), f64::from(j)) * step;
            if away.length() <= HOLDS * radius {
                let beat = best.map_or(0.0, |b| b.edge);
                best = Outline::at(crop, click + away, radius, WIDE, beat).or(best);
            }
        }
    }
    best
}
