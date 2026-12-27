//! The sum of several forces, and how sure it is.

use tracker_core::geom::{Measured, Point};

/// What stands after ± for one standard uncertainty, as everywhere in the window.
const HALF: f64 = 1.96;

/// How much further than a single number two together can be out, for the same 95 %.
const BOTH: f64 = 2.4477 / HALF;

/// One force: how large, what stands after its ±, and its direction in radians.
pub type Part = (f64, Option<f64>, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sum {
    /// Along x and along y.
    pub parts: [Measured; 2],
    pub size: Measured,
    /// In degrees from 0 to 360. `None` if there is none, or if the ± does not allow to tell.
    pub direction: Option<Measured>,
}

fn told(value: f64, square: f64) -> Measured {
    Measured::new(value, square.max(0.0).sqrt() / HALF)
}

impl Sum {
    /// Each ± is taken as an error of its own, and every direction as exact. So they go
    /// together as the root of the sum of the squares.
    pub fn of(all: &[Part]) -> Self {
        let mut sum = Point::default();
        // The squares of what stands after ±, and what both parts have in common.
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        let mut whole = 0.0;
        for (size, half, way) in all {
            // Of exactly 90° the cosine is not quite zero.
            let clean = |part: f64| if part.abs() < 1e-12 { 0.0 } else { part };
            let (sin, cos) = (clean(way.sin()), clean(way.cos()));
            let square = half.unwrap_or(0.0).powi(2);
            sum = sum + Point::new(cos, sin) * *size;
            xx += square * cos * cos;
            xy += square * cos * sin;
            yy += square * sin * sin;
            whole += size;
        }
        // Forces that balance leave a few last digits.
        let clean = |part: f64| if part.abs() < 1e-9 * whole { 0.0 } else { part };
        let sum = Point::new(clean(sum.x), clean(sum.y));
        let size = sum.length();
        // The longest and the shortest way across the ellipse of what the sum could be.
        let middle = 0.5 * (xx + yy);
        let off = (0.5 * (xx - yy)).hypot(xy);
        let most = middle + off;
        let least = (middle - off).max(0.0);
        // Whether nothing at all lies inside the ellipse. One without a width is a line.
        let is_flat = least <= 1e-12 * most;
        let across = xx * sum.y.powi(2) - 2.0 * xy * sum.x * sum.y + yy * sum.x.powi(2);
        let holds_nothing = !is_flat && across <= BOTH * BOTH * most * least;
        let half = out(sum, (xx, xy, yy), if holds_nothing { BOTH } else { 1.0 });
        Self {
            parts: [told(sum.x, xx), told(sum.y, yy)],
            size: Measured::new(size, half / HALF),
            direction: direction(sum, (xx, xy, yy)).filter(|_| !holds_nothing),
        }
    }
}

/// How far the size of the sum could be from what it seems: that of the nearest and of the
/// furthest point of the ellipse. An error across a small sum makes it longer, so the share
/// of the errors along it would not do.
fn out(sum: Point, (xx, xy, yy): (f64, f64, f64), scale: f64) -> f64 {
    const PARTS: u32 = 360;
    let side = xx.sqrt();
    let slant = if side > 0.0 { xy / side } else { 0.0 };
    let rest = (yy - slant * slant).max(0.0).sqrt();
    let sizes = (0..PARTS).map(|n| {
        let (sin, cos) = (f64::from(n) / f64::from(PARTS) * std::f64::consts::TAU).sin_cos();
        let by = Point::new(side * cos, slant * cos + rest * sin);
        (sum + by * scale).length() - sum.length()
    });
    sizes.map(f64::abs).fold(0.0, f64::max)
}

/// With the interval of Fieller (1954) for two numbers that are both uncertain. There is
/// none if the sum could as well be nothing along its own line.
fn direction(sum: Point, (xx, xy, yy): (f64, f64, f64)) -> Option<Measured> {
    let size = sum.length();
    if size == 0.0 {
        return None;
    }
    let (cos, sin) = (sum.x / size, sum.y / size);
    let along = cos * cos * xx + 2.0 * sin * cos * xy + sin * sin * yy;
    let across = (sin * sin * xx - 2.0 * sin * cos * xy + cos * cos * yy).max(0.0);
    let both = sin * cos * (yy - xx) + (cos * cos - sin * sin) * xy;
    let rest = size * size - along;
    if rest <= 0.0 {
        return None;
    }
    let root = (both * both + rest * across).sqrt();
    let half = ((both.abs() + root) / rest).atan().to_degrees();
    let angle = sum.y.atan2(sum.x).to_degrees().rem_euclid(360.0);
    Some(Measured::new(
        angle,
        if across == 0.0 && both == 0.0 {
            0.0
        } else {
            half / HALF
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::synth::Noise;

    fn sum(all: &[(f64, Option<f64>, f64)]) -> Sum {
        let all: Vec<Part> = all
            .iter()
            .map(|(a, b, c)| (*a, *b, c.to_radians()))
            .collect();
        Sum::of(&all)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn forces_add_up_by_their_parts() {
        let found = sum(&[(4.0, None, 0.0), (3.0, None, 90.0)]);
        assert!(near(found.size.value, 5.0) && near(found.parts[0].value, 4.0));
        assert!(near(found.direction.unwrap().value, 36.869_897_6));
        // Nobody typed a ±.
        assert_eq!(found.size.sigma, 0.0);
        assert_eq!(found.direction.unwrap().sigma, 0.0);
        assert!(found.parts.iter().all(|part| part.sigma == 0.0));
        // Straight down is exactly that.
        let down = sum(&[(9.8, None, 270.0)]);
        assert_eq!(down.parts[0].value, 0.0);
        assert_eq!(down.direction.unwrap().value, 270.0);
    }

    #[test]
    fn forces_that_balance_have_no_direction() {
        let found = sum(&[(7.3, None, 90.0), (7.3, None, 210.0), (7.3, None, 330.0)]);
        assert_eq!((found.size.value, found.direction), (0.0, None));
        // With a ± the sum is nothing within it.
        let found = sum(&[(7.0, Some(0.3), 90.0), (7.0, Some(0.4), 270.0)]);
        assert_eq!((found.size.value, found.direction), (0.0, None));
        assert!(near(found.size.sigma * HALF, 0.5));
        assert_eq!(found.parts[0].sigma, 0.0);
        // One that is larger, but not surely.
        let unsure = sum(&[(7.4, Some(0.3), 90.0), (7.0, Some(0.4), 270.0)]);
        assert_eq!(unsure.direction, None);
        let sure = sum(&[(7.6, Some(0.3), 90.0), (7.0, Some(0.4), 270.0)]);
        assert_eq!(sure.direction, Some(Measured::new(90.0, 0.0)));
    }

    #[test]
    fn uncertainties_go_together_as_roots_of_squares() {
        let found = sum(&[(10.0, Some(0.3), 0.0), (10.0, Some(0.4), 0.0)]);
        assert!(near(found.size.sigma * HALF, 0.5));
        assert_eq!(found.direction.unwrap().sigma, 0.0);
        // Across the first, the second only turns the sum.
        let found = sum(&[(100.0, None, 0.0), (1e-6, Some(1.0), 90.0)]);
        let half = found.size.sigma * HALF;
        assert!((half - 0.005).abs() < 1e-4, "{half}");
        let half = found.direction.unwrap().sigma * HALF;
        assert!((half - 0.01_f64.to_degrees()).abs() < 1e-3, "{half}");
    }

    /// An error across a small sum can only make it longer, and it is seldom small.
    #[test]
    fn a_small_sum_of_large_forces_is_not_told_too_well() {
        let mut noise = Noise::new(5);
        // Two that nearly cancel, and a small one across them.
        for (halves, small) in [
            ([2.0, 0.0, 0.0], 2.0),
            ([1.0, 1.0, 0.1], 2.0),
            ([1.0, 1.0, 1.0], 0.0),
        ] {
            let real: [(f64, f64); 3] = [(10.0, 270.0), (10.0, 90.0), (small, 0.0)];
            let real: Vec<Part> = (0..3)
                .map(|n| (real[n].0, Some(halves[n]), real[n].1.to_radians()))
                .collect();
            let truth = Sum::of(&real).size.value;
            let is_in = |_: &u32| {
                let out: Vec<Part> = real
                    .iter()
                    .map(|(size, half, way)| {
                        (size + half.unwrap() / HALF * noise.gaussian(), *half, *way)
                    })
                    .collect();
                let found = Sum::of(&out).size;
                (found.value - truth).abs() <= HALF * found.sigma + 1e-9
            };
            let share = (0..4000).filter(is_in).count() as f64 / 4000.0;
            assert!(share > 0.93, "{halves:?}: {share}");
        }
        let found = sum(&[
            (10.0, Some(2.0), 270.0),
            (10.0, None, 90.0),
            (2.0, None, 0.0),
        ]);
        assert!(near(found.size.sigma * HALF, 8f64.sqrt() - 2.0));
    }

    /// Of many sums that are a little out, as many are within ± as it says.
    #[test]
    fn the_uncertainty_is_as_large_as_it_says() {
        let mut noise = Noise::new(3);
        let real: [Part; 3] = [
            (10.0, Some(0.8), 4.7),
            (6.0, Some(0.5), 0.4),
            (3.0, Some(0.6), 2.0),
        ];
        let truth = Sum::of(&real);
        let (mut sizes, mut ways) = (0, 0);
        for _ in 0..4000 {
            let out = real.map(|(size, half, way)| {
                (size + half.unwrap() / HALF * noise.gaussian(), half, way)
            });
            let found = Sum::of(&out);
            let is_in = |a: Measured, b: Measured| (a.value - b.value).abs() <= HALF * a.sigma;
            sizes += u32::from(is_in(found.size, truth.size));
            ways += u32::from(is_in(found.direction.unwrap(), truth.direction.unwrap()));
        }
        for count in [sizes, ways] {
            let share = f64::from(count) / 4000.0;
            assert!((0.93..0.975).contains(&share), "{share}");
        }
    }
}
