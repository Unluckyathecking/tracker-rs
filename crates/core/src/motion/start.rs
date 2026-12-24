//! Where bodies start, and how heavy they are.

use super::forces::{Angles, Mover, Moving, State, System};
use super::formulas::{between, mass, pushes, starting};
use super::{Axes, Body, Forces, Law, MotionError, MotionModel, Start};
use crate::analysis::Quantity;
use crate::geom::Point;
use crate::kinematics::Vector;
use crate::project::{Project, TrackedObject, quoted};

/// A measured start. The model takes its values as exact, so whatever is wrong with
/// them is wrong with the model. An error in the velocity grows with time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub position: Vector,
    pub velocity: Vector,
}

/// Everything that following a model's bodies needs.
pub struct Prepared {
    pub system: System,
    pub state: State,
    pub angles: Angles,
    /// Each one's name, and what was measured if it starts from an object.
    pub bodies: Vec<(String, Option<Measurement>)>,
}

impl MotionModel {
    pub(super) fn prepare(
        &self,
        forces: &Forces,
        project: &Project,
    ) -> Result<Prepared, MotionError> {
        if !(1..=2).contains(&forces.bodies.len()) {
            return Err(MotionError::BadCount);
        }
        if forces.between.is_some() && forces.bodies.len() < 2 {
            return Err(MotionError::Alone);
        }
        let between = between(forces).map(|f| self.ready(&f)).transpose()?;
        let mut prepared = Prepared {
            system: System {
                axes: forces.axes,
                law: forces.law,
                movers: Vec::new(),
                between,
            },
            state: State::default(),
            angles: Angles::default(),
            bodies: Vec::new(),
        };
        for (k, body) in forces.bodies.iter().enumerate() {
            prepared
                .system
                .movers
                .push(self.mover(forces, body, project)?);
            let (state, angle, measured) = self.start(forces, body, project)?;
            prepared.state[k] = state;
            prepared.angles[k] = angle;
            prepared.bodies.push((body.name.clone(), measured));
        }
        Ok(prepared)
    }

    fn mover(&self, forces: &Forces, body: &Body, project: &Project) -> Result<Mover, MotionError> {
        let pushes = self.pair(&pushes(forces, body))?;
        let given = match (mass(forces, body), &body.start) {
            (Some(formula), _) => Some(self.value(&formula)?),
            (None, Start::Object(name)) => find(project, name)?.mass.map(|m| m.value),
            (None, Start::Typed { .. }) => None,
        };
        let needed = forces.law == Law::Force
            || forces.between.is_some()
            || pushes.iter().any(|push| push.uses("m"));
        match given {
            None if needed => Err(MotionError::NoMass(quoted(&body.name))),
            Some(mass) if mass <= 0.0 => Err(MotionError::BadMass(quoted(&body.name))),
            _ => Ok(Mover {
                pushes,
                mass: given.unwrap_or(f64::NAN),
            }),
        }
    }

    /// The state, the angle about where the axes cross, and what was measured.
    fn start(
        &self,
        forces: &Forces,
        body: &Body,
        project: &Project,
    ) -> Result<(Moving, f64, Option<Measurement>), MotionError> {
        if let Start::Object(name) = &body.start {
            let found = self.measured(project, name)?;
            let middle = |v: Vector| Point::new(v.x.value, v.y.value);
            let state = Moving {
                place: middle(found.position),
                velocity: middle(found.velocity),
            };
            return Ok((state, known(state.angle(0.0)), Some(found)));
        }
        let mut values = [[0.0; 2]; 2];
        for (row, texts) in starting(forces, body).into_iter().flatten().enumerate() {
            for (k, text) in texts.iter().enumerate() {
                values[row][k] = self.value(text)?;
            }
        }
        let [place, velocity] = values;
        Ok(match forces.axes {
            Axes::Xy => {
                let state = Moving {
                    place: Point::new(place[0], place[1]),
                    velocity: Point::new(velocity[0], velocity[1]),
                };
                (state, known(state.angle(0.0)), None)
            }
            Axes::Polar => (Moving::from_polar(place, velocity), place[1], None),
        })
    }

    fn measured(&self, project: &Project, name: &str) -> Result<Measurement, MotionError> {
        let analysis = project.analyse(find(project, name)?)?;
        let (name, frame) = (quoted(name), self.first);
        let Some(row) = analysis.rows.iter().find(|row| row.frame == frame) else {
            return Err(MotionError::NoPlace { name, frame });
        };
        let pair = |x, y| {
            Some(Vector {
                x: analysis.value(row, x)?,
                y: analysis.value(row, y)?,
            })
        };
        let position = pair(Quantity::X, Quantity::Y);
        let velocity = pair(Quantity::Vx, Quantity::Vy);
        match (position, velocity) {
            (Some(position), Some(velocity)) => Ok(Measurement { position, velocity }),
            _ => Err(MotionError::NoSpeed { name, frame }),
        }
    }
}

/// By name, because a place in the list would quietly become another object's when the
/// list changes.
fn find<'a>(project: &'a Project, name: &str) -> Result<&'a TrackedObject, MotionError> {
    let mut found = project.objects.iter().filter(|o| o.name == name);
    match (found.next(), found.next()) {
        (Some(object), None) => Ok(object),
        (None, _) => Err(MotionError::NoObject(quoted(name))),
        (Some(_), Some(_)) => Err(MotionError::TwoObjects(quoted(name))),
    }
}

fn known(angle: f64) -> f64 {
    if angle.is_finite() { angle } else { 0.0 }
}
