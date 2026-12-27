//! Things in a picture that are worth following as fixed points.
//!
//! Whether they stand still cannot be seen in one picture. They only have a pattern of their
//! own, which can be found again in the next one.

use crate::geom::Point;
use crate::image::Yuv;

/// Radius to follow such a place with, as a part of the longer side of the picture. A smaller
/// one is often lost, as compressed videos leave too little that is sharp in it.
const RADIUS: f64 = 1.0 / 40.0;

/// Smaller than this, in pixels, noise is too much of what is there.
const SMALLEST: f64 = 14.0;

/// Pictures are looked at with about this many pixels across a radius.
const ACROSS: f64 = 8.0;

/// This far from the edge in radii, so that a shake does not take it out of sight at once.
const MARGIN: f64 = 3.0;

/// This far from each other, as a part of the longer side.
const APART: f64 = 0.2;

/// The mean square of the slope of brightness, in every direction, that stands out from noise
/// and from what a compressed video makes of a plain wall. In levels a pixel looked at.
const CLEAR: f64 = 6.0;

/// And this part of the slope the other way, or it is an edge, along which a circle slides.
const LEAST_ACROSS: f64 = 0.1;

/// The same pattern beside itself has to differ by this part of how much it varies, or
/// following could jump from one to the other, as on tiles or bricks.
const OWN: f64 = 0.5;

/// How large to take a fixed point in a picture of this size, in pixels.
pub fn radius(width: usize, height: usize) -> f64 {
    (width.max(height) as f64 * RADIUS).max(SMALLEST)
}

/// Brightness, each the mean of a square of `step` pixels.
struct Small {
    light: Vec<f64>,
    width: usize,
    height: usize,
}

impl Small {
    fn new(image: &Yuv, step: usize) -> Self {
        let (light, across, down) = image.plane(0);
        let (width, height) = (across / step, down / step);
        let mean = |place: usize| {
            let (x, y) = (place % width * step, place / width * step);
            let rows = (y..y + step).map(|y| &light[y * across + x..][..step]);
            let sum: u32 = rows.flatten().map(|level| u32::from(*level)).sum();
            f64::from(sum) / (step * step) as f64
        };
        Self {
            light: (0..width * height).map(mean).collect(),
            width,
            height,
        }
    }

    fn at(&self, x: usize, y: usize) -> f64 {
        self.light[y * self.width + x]
    }

    /// The mean square slope around here in the direction where there is least of it. A long
    /// edge has none along itself, so there it counts as none.
    fn slope(&self, (x, y): (usize, usize), reach: usize) -> f64 {
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for j in y - reach..=y + reach {
            for i in x - reach..=x + reach {
                let across = (self.at(i + 1, j) - self.at(i - 1, j)) / 2.0;
                let down = (self.at(i, j + 1) - self.at(i, j - 1)) / 2.0;
                xx += across * across;
                xy += across * down;
                yy += down * down;
            }
        }
        let count = (2 * reach + 1).pow(2) as f64;
        let (middle, half) = ((xx + yy) / 2.0, ((xx - yy) / 2.0).hypot(xy));
        let (least, most) = (middle - half, middle + half);
        if least > LEAST_ACROSS * most {
            least / count
        } else {
            0.0
        }
    }

    /// Whether nothing beside this place looks like it.
    fn is_alone(&self, (x, y): (usize, usize), reach: usize) -> bool {
        let far = 2 * reach as isize;
        let around = |by: (isize, isize)| {
            let side = 2 * reach + 1;
            (0..side * side).map(move |k| {
                let x = (x + k % side - reach).checked_add_signed(by.0);
                let y = (y + k / side - reach).checked_add_signed(by.1);
                x.zip(y)
                    .filter(|(x, y)| *x < self.width && *y < self.height)
                    .map(|(x, y)| self.at(x, y))
            })
        };
        let here: Vec<f64> = around((0, 0)).flatten().collect();
        let mean = here.iter().sum::<f64>() / here.len() as f64;
        let spread: f64 = here.iter().map(|level| (level - mean).powi(2)).sum();
        let shifts = (-far..=far).flat_map(|j| (-far..=far).map(move |i| (i, j)));
        let mut others = shifts.filter(|(i, j)| (*i as f64).hypot(*j as f64) > reach as f64 * 0.8);
        others.all(|by| {
            let there: Option<Vec<f64>> = around(by).collect();
            let Some(there) = there else {
                return true;
            };
            let mean_there = there.iter().sum::<f64>() / there.len() as f64;
            let differs = here.iter().zip(&there);
            let differs: f64 = differs
                .map(|(a, b)| (a - mean - b + mean_there).powi(2))
                .sum();
            differs > OWN * spread
        })
    }
}

/// Looking for the same pattern nearby takes long, so only this many places are tried.
const TRIES: usize = 300;

/// Up to `most` places with a clear pattern of their own, well apart, the clearest first.
/// `avoid` is where something that moves is or will be.
pub fn propose(image: &Yuv, avoid: &[Point], most: usize) -> Vec<Point> {
    let radius = radius(image.width, image.height);
    let step = (radius / ACROSS).round().max(1.0) as usize;
    let small = Small::new(image, step);
    let reach = (radius / step as f64).round() as usize;
    let margin = (MARGIN * reach as f64) as usize;
    let size = |place: usize| place as f64 * step as f64 + step as f64 / 2.0;
    let apart = APART * image.width.max(image.height) as f64;

    let within = |side: usize| (margin..side.saturating_sub(margin)).step_by((reach / 3).max(1));
    let places = within(small.height).flat_map(|y| within(small.width).map(move |x| (x, y)));
    let mut places: Vec<(f64, (usize, usize))> = places
        .map(|place| (small.slope(place, reach), place))
        .filter(|(slope, _)| *slope > CLEAR)
        .collect();
    places.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut found: Vec<Point> = Vec::new();
    let mut tries = 0;
    for (_, place) in places {
        let at = Point::new(size(place.0), size(place.1));
        let is_free = found.iter().all(|other| other.distance(at) > apart)
            && avoid.iter().all(|other| other.distance(at) > 4.0 * radius);
        if !is_free {
            continue;
        }
        if found.len() == most || tries == TRIES {
            break;
        }
        tries += 1;
        if small.is_alone(place, reach) {
            found.push(at);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    fn picture(light: impl Fn(f64, f64) -> f64) -> Yuv {
        let (width, height) = (640, 360);
        let mut noise = Noise::new(4310);
        let places = (0..width * height).map(|k| ((k % width) as f64, (k / width) as f64));
        let mut data: Vec<u8> = places
            .map(|(x, y)| (light(x, y) + 2.0 * noise.gaussian()).clamp(0.0, 255.0) as u8)
            .collect();
        data.resize(Yuv::byte_len(width, height), 128);
        Yuv::new(width, height, data).unwrap()
    }

    /// Dark discs, which are the only things on a wall.
    fn discs(at: &'static [(f64, f64)]) -> impl Fn(f64, f64) -> f64 {
        |x, y| {
            let is_on = |(a, b): &(f64, f64)| (x - a).hypot(y - b) < 7.0;
            if at.iter().any(is_on) { 60.0 } else { 160.0 }
        }
    }

    const DISCS: [(f64, f64); 3] = [(100.0, 80.0), (500.0, 100.0), (300.0, 290.0)];

    #[test]
    fn things_on_a_wall_are_found() {
        let found = propose(&picture(discs(&DISCS)), &[], 6);
        assert_eq!(found.len(), 3, "{found:?}");
        for (x, y) in DISCS {
            let near = |p: &Point| p.distance(Point::new(x, y)) < 12.0;
            assert!(found.iter().any(near), "{found:?}");
        }
    }

    #[test]
    fn what_moves_is_not_proposed() {
        let object = [Point::new(505.0, 110.0)];
        let found = propose(&picture(discs(&DISCS)), &object, 6);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(propose(&picture(discs(&DISCS)), &object, 1).len(), 1);
    }

    #[test]
    fn a_plain_wall_an_edge_and_tiles_have_nothing_to_go_by() {
        assert!(propose(&picture(|_, _| 128.0), &[], 6).is_empty());
        // Lenses never draw one as a row of stairs.
        let edge = |x: f64, y: f64| 125.0 + 75.0 * ((x + 0.3 * y - 300.0) / 1.5).tanh();
        assert!(propose(&picture(edge), &[], 6).is_empty());
        let tiles = |x: f64, y: f64| {
            let is_gap = |at: f64| at.rem_euclid(16.0) < 3.0;
            if is_gap(x) || is_gap(y) { 60.0 } else { 180.0 }
        };
        assert!(propose(&picture(tiles), &[], 6).is_empty());
    }

    #[test]
    fn tiny_pictures_are_no_problem() {
        for (width, height) in [(1, 1), (2, 300), (17, 16), (50, 50)] {
            let data = vec![100; Yuv::byte_len(width, height)];
            let image = Yuv::new(width, height, data).unwrap();
            assert!(propose(&image, &[], 6).is_empty());
        }
    }
}
