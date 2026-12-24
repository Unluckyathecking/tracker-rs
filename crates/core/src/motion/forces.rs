//! How fast everything changes at one moment, from the formulas for the forces.

use super::formulas::Ready;
use super::{Axes, Law};
use crate::geom::Point;
use std::f64::consts::TAU;

/// One body at one moment. For its rate of change, the velocity and the acceleration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moving {
    pub place: Point,
    pub velocity: Point,
}

/// Up to two bodies. One that is not there stays at rest.
pub type State = [Moving; 2];

/// Each body's angle about where the axes cross, counted on past whole turns.
pub type Angles = [f64; 2];

impl Moving {
    pub fn plus(self, rate: Self, weight: f64) -> Self {
        Self {
            place: self.place + rate.place * weight,
            velocity: self.velocity + rate.velocity * weight,
        }
    }

    pub fn is_finite(self) -> bool {
        self.place.is_finite() && self.velocity.is_finite()
    }

    pub fn from_polar(place: [f64; 2], velocity: [f64; 2]) -> Self {
        let ([r, theta], [vr, omega]) = (place, velocity);
        Self {
            place: Point::new(r, 0.0).rotated(theta),
            velocity: Point::new(vr, r * omega).rotated(theta),
        }
    }

    /// Which way it lies, of all the angles a whole turn apart the one nearest to
    /// `near`. Where the axes cross it is the way that it leaves, and not a number if it
    /// does not move.
    pub fn angle(self, near: f64) -> f64 {
        let way = match self {
            Self { place, .. } if place != Point::default() => place,
            Self { velocity, .. } if velocity != Point::default() => velocity,
            _ => return f64::NAN,
        };
        let angle = way.y.atan2(way.x);
        angle + TAU * ((near - angle) / TAU).round()
    }
}

fn dot(a: Point, b: Point) -> f64 {
    a.x * b.x + a.y * b.y
}

/// A body's own forces.
pub struct Mover {
    pub pushes: [Ready; 2],
    /// Not a number if none is given, which [`System`] must not be made to use.
    pub mass: f64,
}

/// One or two bodies with all their forces.
pub struct System {
    pub axes: Axes,
    pub law: Law,
    pub movers: Vec<Mover>,
    pub between: Option<Ready>,
}

impl System {
    /// Steps of formulas in working out [`System::rates`] once.
    pub fn cost(&self) -> u64 {
        let own = self.movers.iter().flat_map(|m| &m.pushes);
        own.chain(&self.between).map(Ready::cost).sum()
    }

    pub fn rates(&self, time: f64, state: &State, near: &Angles) -> State {
        let mut rates = State::default();
        for (k, mover) in self.movers.iter().enumerate() {
            rates[k] = Moving {
                place: state[k].velocity,
                velocity: self.own(mover, time, state[k], near[k]),
            };
        }
        if let (Some(between), [a, b]) = (&self.between, &self.movers[..]) {
            let push = join(between, time, state, [a.mass, b.mass]);
            rates[0].velocity = rates[0].velocity - push * (1.0 / a.mass);
            rates[1].velocity = rates[1].velocity + push * (1.0 / b.mass);
        }
        rates
    }

    /// The acceleration that a body's own formulas give it.
    fn own(&self, mover: &Mover, time: f64, now: Moving, near: f64) -> Point {
        let Moving { place, velocity } = now;
        let (speed, mass) = (velocity.length(), mover.mass);
        let along = |values: &[f64]| {
            let [first, second] = &mover.pushes;
            Point::new(first.at(values), second.at(values))
        };
        let push = match self.axes {
            Axes::Xy => {
                let (p, v) = (place, velocity);
                along(&[time, p.x, p.y, v.x, v.y, speed, mass])
            }
            Axes::Polar => {
                let (r, theta) = (place.length(), now.angle(near));
                let (vr, omega) = turning(now);
                let push = along(&[time, r, theta, vr, omega, speed, mass]);
                // Nothing needs no direction.
                if push == Point::default() {
                    push
                } else {
                    push.rotated(theta)
                }
            }
        };
        match self.law {
            Law::Force => push * (1.0 / mass),
            Law::Acceleration => push,
        }
    }
}

/// How fast the distance from the crossing of the axes grows, and how fast the angle.
fn turning(now: Moving) -> (f64, f64) {
    let Moving { place, velocity } = now;
    let r = place.length();
    if r == 0.0 {
        return (velocity.length(), 0.0);
    }
    let across = place.x * velocity.y - place.y * velocity.x;
    (dot(place, velocity) / r, across / r / r)
}

/// The force on the second body from the first.
fn join(between: &Ready, time: f64, [a, b]: &State, masses: [f64; 2]) -> Point {
    let apart = b.place - a.place;
    let distance = apart.length();
    let along = apart * (1.0 / distance);
    let growing = dot(b.velocity - a.velocity, along);
    let push = between.at(&[time, distance, growing, masses[0], masses[1]]);
    if push == 0.0 {
        Point::default()
    } else {
        along * push
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn an_angle_goes_on_past_whole_turns() {
        let at = |angle: f64| Moving::from_polar([2.0, angle], [0.0, 0.0]);
        let mut near = 0.0;
        for step in 1..100 {
            let angle = 0.3 * f64::from(step);
            near = at(angle).angle(near);
            assert!((near - angle).abs() < 1e-12, "{angle}: {near}");
        }
        assert!((at(-3.0 * PI).angle(-9.0) + 3.0 * PI).abs() < 1e-12);
    }

    #[test]
    fn polar_velocities_come_back() {
        let now = Moving::from_polar([2.0, 0.7], [1.5, -0.4]);
        let (vr, omega) = turning(now);
        assert!((vr - 1.5).abs() < 1e-12 && (omega + 0.4).abs() < 1e-12);
        // Leaving the crossing of the axes, it can only be getting further away.
        let leaving = Moving {
            velocity: Point::new(0.0, 3.0),
            ..Moving::default()
        };
        assert_eq!(turning(leaving), (3.0, 0.0));
        assert_eq!(leaving.angle(0.0), PI / 2.0);
        assert!(Moving::default().angle(0.0).is_nan());
    }
}
