//! Adding vectors and finding their components.
//!
//! The same scale, and often the same mass, multiplies every part of a vector.
//! Such errors stretch a sum or a component in proportion and do not average
//! out, so the numbers that multiply are kept apart until the end.

use super::carry::Inputs;
use super::moments::in_every_frame;
use super::steady::{check_all, shared_distance};
use super::{Body, BodyError};
use crate::geom::{Measured, Point};
use crate::kinematics::Vector;
use serde::{Deserialize, Serialize};

/// A vector, and a number to multiply it by before it is added: 1 to add it, -1
/// to take it away, or a mass to turn an acceleration into a force.
#[derive(Clone, Copy)]
struct Term {
    factor: Measured,
    /// As read from the video, without the uncertainty of the scale.
    vector: Vector,
}

/// A sum of vectors, and its components in a chosen direction.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Resultant {
    pub vector: Vector,
    pub size: Measured,
    /// Component in the chosen direction.
    pub along: Measured,
    /// Component a quarter turn anticlockwise from it.
    pub across: Measured,
}

/// Add up vectors whose errors are unrelated, apart from that of the scale.
fn resultant(terms: &[Term], direction: Measured, scale_uncertainty: f64) -> Resultant {
    let mut inputs = Inputs::default();
    for term in terms {
        inputs.add(term.factor);
        inputs.add(term.vector.x);
        inputs.add(term.vector.y);
    }
    inputs.add(direction);
    inputs.add(Measured::new(1.0, scale_uncertainty));
    let end = 3 * terms.len();
    let sum = |x: &[f64]| {
        let add = |sum: Point, t: &[f64]| sum + Point::new(t[1], t[2]) * t[0];
        x[..end].chunks_exact(3).fold(Point::default(), add) * x[end + 1]
    };
    let turned = |x: &[f64]| sum(x).rotated(-x[end]);
    Resultant {
        vector: Vector {
            x: inputs.carry(|x| sum(x).x),
            y: inputs.carry(|x| sum(x).y),
        },
        size: inputs.carry(|x| sum(x).length()),
        along: inputs.carry(|x| turned(x).x),
        across: inputs.carry(|x| turned(x).y),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Velocity,
    Acceleration,
    /// Mass times acceleration: all the forces on the object added together,
    /// its weight included.
    NetForce,
}

/// A vector for every object in one frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vectors {
    pub time: f64,
    pub objects: Vec<Resultant>,
    /// All of them added. For net forces, those between the objects cancel and
    /// leave the net force from outside.
    pub sum: Resultant,
}

/// Vectors in each frame that shows every object, with their components in a
/// chosen direction. `window` is as for
/// [`differentiate`](crate::kinematics::differentiate). `direction` is in radians,
/// anticlockwise from the x axis, and `scale_uncertainty` is as for
/// [`super::steady`]. Noise makes the size of a small vector read too large, which
/// its uncertainty allows for. Uncertainties are of each value by itself, as for
/// [`super::moments`].
pub fn vectors(
    bodies: &[Body],
    quantity: Quantity,
    direction: Measured,
    window: usize,
    scale_uncertainty: f64,
) -> Result<Vec<Vectors>, BodyError> {
    check_all(bodies, scale_uncertainty)?;
    if !(direction.value.is_finite() && direction.sigma >= 0.0 && direction.sigma.is_finite()) {
        return Err(BodyError::BadDirection);
    }
    let (nearer, scale_uncertainty) = shared_distance(bodies, scale_uncertainty);
    let factors: Vec<Measured> = (bodies.iter().zip(nearer))
        .map(|(body, nearer)| factor(body.mass, nearer, quantity))
        .collect();
    let frames = in_every_frame(bodies, window, |s| match quantity {
        Quantity::Velocity => s.velocity,
        Quantity::Acceleration | Quantity::NetForce => s.acceleration,
    })?;
    let add = |terms: &[Term]| resultant(terms, direction, scale_uncertainty);
    let frame = |(time, row): (f64, Vec<Vector>)| {
        let term = |(vector, factor): (Vector, &Measured)| Term {
            factor: *factor,
            vector,
        };
        let terms: Vec<Term> = row.into_iter().zip(&factors).map(term).collect();
        Vectors {
            time,
            objects: terms.iter().map(|t| add(&[*t])).collect(),
            sum: add(&terms),
        }
    };
    Ok(frames.into_iter().map(frame).collect())
}

/// What multiplies a vector read from the video, besides the scale.
fn factor(mass: Measured, nearer: Measured, quantity: Quantity) -> Measured {
    let size = Measured::new(1.0 - nearer.value, nearer.sigma);
    if quantity != Quantity::NetForce {
        return size;
    }
    let sigma = (mass.sigma * size.value).hypot(mass.value * size.sigma);
    Measured::new(mass.value * size.value, sigma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    const G: f64 = -9.81;
    const X_AXIS: Measured = Measured::new(0.0, 0.0);

    fn term(factor: f64, x: (f64, f64), y: (f64, f64)) -> Term {
        let m = |(value, sigma)| Measured::new(value, sigma);
        Term {
            factor: m((factor, 0.0)),
            vector: Vector { x: m(x), y: m(y) },
        }
    }

    fn close(m: Measured, value: f64, sigma: f64) {
        let ok = (m.value - value).abs() < 1e-9 && (m.sigma - sigma).abs() < 1e-3 * sigma + 1e-9;
        assert!(ok, "{m:?} is not {value} with {sigma}");
    }

    #[test]
    fn vectors_add_and_split_as_worked_by_hand() {
        // (1, 2) + 2 (1, 1) = (3, 4).
        let terms = [
            term(1.0, (1.0, 0.03), (2.0, 0.0)),
            term(2.0, (1.0, 0.02), (1.0, 0.0)),
        ];
        let sum = resultant(&terms, X_AXIS, 0.0);
        close(sum.vector.x, 3.0, 0.05);
        close(sum.vector.y, 4.0, 0.0);
        close(sum.along, 3.0, 0.05);
        close(sum.across, 4.0, 0.0);
        assert!((sum.size.value - 5.0).abs() < 1e-12);
        assert!((sum.size.sigma / 0.03 - 1.0).abs() < 0.01);

        let up = resultant(&terms, Measured::new(FRAC_PI_2, 0.0), 0.0);
        close(up.along, 4.0, 0.0);
        close(up.across, -3.0, 0.05);
    }

    #[test]
    fn an_unsure_direction_counts() {
        // Off by e, the component along loses only e^2 / 2, but the other gains e.
        let gravity = [term(1.0, (0.0, 0.0), (G, 0.0))];
        let across_it = resultant(&gravity, Measured::new(0.0, 0.01), 0.0);
        close(across_it.along, 0.0, 0.0981);
        assert!(across_it.across.sigma < 0.001);
    }

    #[test]
    fn a_scale_error_stretches_everything_alike() {
        let v = term(1.0, (2.0, 0.0), (2.0, 0.0));
        let diagonal = resultant(&[v], Measured::new(FRAC_PI_4, 0.0), 0.03);
        // In proportion to the whole, not split between two unrelated parts.
        close(diagonal.along, 8.0f64.sqrt(), 0.03 * 8.0f64.sqrt());
        close(diagonal.across, 0.0, 0.0);
        let same = term(-1.0, (2.0, 0.0), (2.0, 0.0));
        close(resultant(&[v, same], X_AXIS, 0.03).vector.x, 0.0, 0.0);
    }
}
