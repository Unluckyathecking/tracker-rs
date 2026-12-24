//! Two objects before and after they meet.

mod compare;

use super::lines::USUAL;
use super::steady::Model;
use super::{Body, BodyError, Span, Steady};
use crate::geom::{Measured, Point};
use crate::kinematics::Vector;
pub use compare::{Comparison, Verdict};
use serde::{Deserialize, Serialize};

/// How fast two objects part, as a fraction of how fast they met.
///
/// Speeds are taken along the line of the push between them, found from how
/// their relative velocity changed. That needs no outline of the objects, but
/// takes rubbing at the contact to be small.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Restitution {
    pub coefficient: Measured,
    pub approach_speed: Measured,
    pub separation_speed: Measured,
    /// Direction of the push on the first object, of length 1.
    pub line: Point,
}

/// What two objects did either side of a contact.
///
/// The scale's uncertainty is part of every speed, momentum and energy, and of
/// how much they changed. It has no part in the verdicts, the percentage or the
/// coefficient of restitution. It is the same before and after, so it cannot make
/// a momentum that was kept look lost. The masses are treated the same way, as
/// far as they cancel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collision {
    /// When they met, somewhere between the spans. Every velocity is for that
    /// moment, so one that is changing is only known as well as the moment is.
    pub time: Measured,
    pub before: Steady,
    pub after: Steady,
    /// After take away before.
    pub momentum_change: Vector,
    /// Both directions tested at once. Two separate tests would raise a false
    /// alarm twice as often, and could contradict each other.
    pub momentum: Verdict,
    pub kinetic_energy: Comparison,
    pub energy: Verdict,
    /// `None` if the objects did not clearly meet and change velocity, which a
    /// note then says.
    pub restitution: Option<Restitution>,
    /// What to know about the comparison.
    pub notes: Vec<String>,
}

const BEFORE: usize = 0;
const AFTER: usize = 1;

/// Work out a collision from the motion in the spans `before` and `after` it.
///
/// Friction changes velocities all the while, and an average over a span would
/// make that look like a loss in the collision. So each velocity is the one at
/// the moment of contact, found by allowing for as much speeding up or slowing
/// down as the frames show. Where they cannot show it well, about 0.15 m/s^2 is
/// allowed for, which is what trolleys, gliders and pucks on a level bench mostly
/// stay below, and a note says so.
///
/// Because of that allowance the positions must be in metres. `unit` is theirs, as
/// given by [`crate::calibration::Calibration::unit`], and any other than "m" is
/// refused. `scale_uncertainty` is as for [`super::steady`].
pub fn collide(
    bodies: &[Body; 2],
    unit: &str,
    before: Span,
    after: Span,
    scale_uncertainty: f64,
) -> Result<Collision, BodyError> {
    if unit != "m" {
        return Err(BodyError::NotMetres(unit.to_owned()));
    }
    if !(before.from <= before.to && before.to < after.from && after.from <= after.to) {
        return Err(BodyError::SpansOverlap);
    }
    // As likely at any moment between the two.
    let time = Measured::new(
        (before.to + after.from) / 2.0,
        (after.from - before.to) / 12.0f64.sqrt(),
    );
    let model = Model::read(bodies, &[before, after], Some(time), scale_uncertainty)?;
    let (before, after) = (model.describe(BEFORE), model.describe(AFTER));
    let momentum = |span| {
        let model = &model;
        move |x: &[f64]| model.total_momentum(x, span)
    };
    let energy = |span| {
        let model = &model;
        move |x: &[f64]| model.total_energy(x, span)
    };
    let change = |x: &[f64]| momentum(AFTER)(x) - momentum(BEFORE)(x);
    let (push, work) = passed(&before, &after);
    let restitution = restitution(&model);
    let verdict = compare::together(&model.inputs, change, push);
    Ok(Collision {
        time,
        momentum_change: model.vector(change),
        momentum: verdict,
        kinetic_energy: compare::energies(&model, energy(BEFORE), energy(AFTER)),
        energy: compare::alone(
            &model.inputs,
            |x| energy(AFTER)(x) - energy(BEFORE)(x),
            work,
        ),
        notes: notes(model.acceleration_error, verdict, restitution.is_none()),
        restitution,
        before,
        after,
    })
}

/// The most momentum and kinetic energy that either object gained or lost. A
/// heavy object can carry far more than it passes to a light one, so what goes
/// missing has to be judged beside this and not beside the totals.
fn passed(before: &Steady, after: &Steady) -> (f64, f64) {
    let pairs = || before.objects.iter().zip(&after.objects);
    let push = pairs().map(|(a, b)| {
        let (p, q) = (a.momentum, b.momentum);
        (q.x.value - p.x.value).hypot(q.y.value - p.y.value)
    });
    let work = pairs().map(|(a, b)| (b.kinetic_energy.value - a.kinetic_energy.value).abs());
    (push.fold(0.0, f64::max), work.fold(0.0, f64::max))
}

fn notes(acceleration_error: f64, momentum: Verdict, no_restitution: bool) -> Vec<String> {
    /// Above this, in m/s^2, more friction than usual looks like lost momentum.
    const HIDDEN: f64 = 0.08;
    let hidden = (acceleration_error > HIDDEN).then(|| {
        format!(
            "These frames are too few, too close together or too uncertain to show how friction or a slope changes the speeds. Speeding up or slowing down by about {USUAL} m s⁻² is allowed for, which suits a level bench. More than that, as on a slope of 1° or more, can look like a change of momentum in the collision. More frames on each side would show it."
        )
    });
    // Such a change is about 0.01 m/s in trials with friction of 0.1 m/s^2, and the marks
    // themselves cannot show where it comes from.
    let doubtful = (momentum == Verdict::Differ).then(|| {
        "Momentum can seem to change when it did not. Friction acts while the objects touch, and a frame in which they already touch may be among those used. Leave out one or two more frames on each side of the contact, and see if the change is still there. Chance alone also does this about once in 20 times.".to_owned()
    });
    let apart = no_restitution.then(|| {
        "There is no coefficient of restitution, because the objects do not clearly move together before the contact and change velocity at it.".to_owned()
    });
    hidden.into_iter().chain(apart).chain(doubtful).collect()
}

fn restitution(model: &Model) -> Option<Restitution> {
    // A ratio means little unless what it is divided by stands clear of noise.
    const CLEAR: f64 = 5.0;
    let dot = |a: Point, b: Point| a.x * b.x + a.y * b.y;
    let relative = |x: &[f64], span| model.velocity(x, span, 0) - model.velocity(x, span, 1);
    let change = |x: &[f64]| relative(x, AFTER) - relative(x, BEFORE);
    let carry = |f: &dyn Fn(&[f64]) -> f64| model.inputs.carry(f);
    let push = Point::new(carry(&|x| change(x).x).value, carry(&|x| change(x).y).value);
    let line = push * (1.0 / push.length());
    let clear = |m: Measured| m.value > CLEAR * m.sigma;
    let met = clear(carry(&|x| dot(change(x), line)))
        && clear(carry(&|x| -dot(relative(x, BEFORE), line)));
    // The line is found afresh from each set of inputs, so that its own error
    // counts too.
    let along = |x: &[f64], span| {
        let push = change(x);
        dot(relative(x, span), push) / push.length()
    };
    met.then(|| Restitution {
        coefficient: carry(&|x| -along(x, AFTER) / along(x, BEFORE)),
        approach_speed: model.scaled(1, |x| -along(x, BEFORE)),
        separation_speed: model.scaled(1, |x| along(x, AFTER)),
        line,
    })
}
