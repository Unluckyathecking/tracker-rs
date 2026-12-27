//! How long a vector is, which way it points, and whether that is known at all.

use super::mass::HALF;
use tracker_core::geom::{Measured, Point};

/// An ellipse this many standard uncertainties wide holds 95 % of the vectors that it
/// could be. For a single number that is 1.96.
const BOTH: f64 = 2.4477;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub parts: Point,
    /// With its whole ±.
    pub size: Measured,
    /// In degrees from 0 to 360, anticlockwise from the x axis. `None` if its ± does not
    /// allow to tell.
    pub direction: Option<Measured>,
    /// The standard uncertainty of each part, without what stretches the vector as a whole.
    sides: [f64; 2],
    /// What stretches it as a whole, as a part of its size.
    stretch: f64,
}

impl Found {
    /// `sides` is what can turn the vector, along x and along y. `stretch` is what cannot, as
    /// a part of the size: the error of the known length, and of the mass.
    pub fn new(parts: Point, size: Measured, sides: [f64; 2], stretch: f64) -> Self {
        Self {
            parts,
            size,
            direction: direction(parts, size, sides),
            sides,
            stretch,
        }
    }

    /// The edge of where the vector could end, or nothing if that is not known.
    pub fn edge(&self) -> Option<Vec<Point>> {
        const CORNERS: usize = 48;
        let [sx, sy] = self.sides;
        let whole = self.parts * self.stretch;
        let (xx, xy, yy) = (
            sx * sx + whole.x * whole.x,
            whole.x * whole.y,
            sy * sy + whole.y * whole.y,
        );
        // The root of the covariance, which makes a circle into the ellipse.
        let a = xx.sqrt();
        let b = if a > 0.0 { xy / a } else { 0.0 };
        let c = (yy - b * b).max(0.0).sqrt();
        let corner = |n: usize| {
            let turn = n as f64 / CORNERS as f64 * std::f64::consts::TAU;
            let (sin, cos) = turn.sin_cos();
            self.parts + Point::new(a * cos, b * cos + c * sin) * BOTH
        };
        let edge: Vec<Point> = (0..=CORNERS).map(corner).collect();
        edge.iter().all(|p| p.is_finite()).then_some(edge)
    }
}

/// Which way it points, with the interval of Fieller (1954) for the ratio of two numbers
/// that are both uncertain. That is wider than the usual rule once the ± is a good part of
/// the size, and there is none where the ± is as large as the size.
fn direction(parts: Point, size: Measured, [sx, sy]: [f64; 2]) -> Option<Measured> {
    let r = parts.length();
    if !(r > 0.0 && r.is_finite() && sx.is_finite() && sy.is_finite()) {
        return None;
    }
    // Neither the size nor both parts together may allow for no vector at all.
    let share = |part: f64, sigma: f64| {
        if part == 0.0 {
            0.0
        } else {
            (part / sigma).powi(2)
        }
    };
    if share(parts.x, sx) + share(parts.y, sy) <= BOTH * BOTH || HALF * size.sigma >= size.value {
        return None;
    }
    let (cos, sin) = (parts.x / r, parts.y / r);
    let (xx, yy) = (sx * sx, sy * sy);
    let along = cos * cos * xx + sin * sin * yy;
    let across = sin * sin * xx + cos * cos * yy;
    let both = sin * cos * (yy - xx);
    let k = HALF * HALF;
    let rest = r * r - k * along;
    if rest <= 0.0 {
        return None;
    }
    let root = (k * k * both * both + rest * k * across).sqrt();
    let half = ((k * both.abs() + root) / rest).atan().to_degrees();
    let angle = parts.y.atan2(parts.x).to_degrees().rem_euclid(360.0);
    Some(Measured::new(angle, half / HALF))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::synth::Noise;

    fn found(x: f64, y: f64, sigma: f64) -> Found {
        let size = Measured::new(x.hypot(y), sigma);
        Found::new(Point::new(x, y), size, [sigma; 2], 0.0)
    }

    #[test]
    fn directions_go_anticlockwise_from_x() {
        for (x, y, angle) in [
            (1.0, 0.0, 0.0),
            (1.0, 1.0, 45.0),
            (0.0, 2.0, 90.0),
            (-1.0, 0.0, 180.0),
            (0.0, -9.81, 270.0),
        ] {
            let told = found(x, y, 0.001).direction.unwrap();
            assert!((told.value - angle).abs() < 1e-9, "{told:?}");
        }
        // A small error turns it by its share of the size.
        let turned = found(2.0, 0.0, 0.01).direction.unwrap().sigma;
        assert!((turned.to_radians() / 0.005 - 1.0).abs() < 0.01);
        // Without any error it is exact.
        assert_eq!(found(3.0, 4.0, 0.0).direction.unwrap().sigma, 0.0);
    }

    #[test]
    fn no_direction_is_told_where_the_error_is_as_large_as_the_vector() {
        assert_eq!(found(0.0, 0.0, 0.0).direction, None);
        assert_eq!(found(0.0, 0.0, 1.0).direction, None);
        assert_eq!(found(1.0, 0.0, 1.0 / HALF).direction, None);
        assert_eq!(found(1.0, 0.0, 0.42).direction, None);
        assert_eq!(found(1.0, 0.0, f64::INFINITY).direction, None);
        assert!(found(1.0, 0.0, 0.40).direction.is_some());
        // One part that is well known does not help if it is nothing.
        let up = Found::new(
            Point::new(0.0, 1.0),
            Measured::new(1.0, 1.0),
            [0.01, 1.0],
            0.0,
        );
        assert_eq!(up.direction, None);
    }

    /// Of many vectors measured with an error, those that are told a direction have the real
    /// one inside their ± as often as they say.
    #[test]
    fn the_error_of_a_direction_is_as_large_as_it_says() {
        let mut noise = Noise::new(5);
        for (size, sides) in [(20.0, [1.0, 1.0]), (5.0, [1.0, 1.0]), (6.0, [0.3, 1.5])] {
            let (mut told, mut right) = (0, 0);
            for n in 0..4000 {
                let real = f64::from(n) * 0.7;
                let at = Point::new(size, 0.0).rotated(real);
                let parts = Point::new(
                    at.x + sides[0] * noise.gaussian(),
                    at.y + sides[1] * noise.gaussian(),
                );
                let sigma = (parts.x * sides[0]).hypot(parts.y * sides[1]) / parts.length();
                let size = Measured::new(parts.length(), sigma);
                let Some(found) = Found::new(parts, size, sides, 0.0).direction else {
                    continue;
                };
                told += 1;
                let off = (found.value - real.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
                right += u32::from(off.abs() <= HALF * found.sigma);
            }
            let share = f64::from(right) / f64::from(told);
            assert!(
                told > 3000 && (0.94..0.985).contains(&share),
                "{size}: {share} of {told}"
            );
        }
    }

    #[test]
    fn the_edge_holds_as_much_as_it_should() {
        let mut noise = Noise::new(9);
        // The stretch makes it long in the direction of the vector.
        let real = Point::new(3.0, 4.0);
        let of = Found::new(real, Measured::new(5.0, 0.5), [0.1, 0.2], 0.1);
        let edge = of.edge().unwrap();
        let is_inside = |p: Point| {
            edge.windows(2).all(|pair| {
                let (side, to) = (pair[1] - pair[0], p - pair[0]);
                side.x * to.y - side.y * to.x >= 0.0
            })
        };
        let hits = (0..4000).filter(|_| {
            let stretched = real * (1.0 + 0.1 * noise.gaussian());
            is_inside(stretched + Point::new(0.1 * noise.gaussian(), 0.2 * noise.gaussian()))
        });
        let share = hits.count() as f64 / 4000.0;
        assert!((0.935..0.96).contains(&share), "{share}");
        assert_eq!(found(1.0, 0.0, f64::INFINITY).edge(), None);
    }
}
