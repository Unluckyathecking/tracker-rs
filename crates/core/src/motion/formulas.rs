//! From the texts of a model to formulas that can be worked out.

use super::{Axes, Body, Forces, Law, Motion, MotionError, MotionModel, Start};
use crate::expr::{Expr, unknown_names};
use crate::project::quoted;

/// What formulas for forces along x and y can use: the time, the place, the velocity,
/// the speed and the mass. Not the distance `r`, because `6*pi*eta*r*vx` means a radius.
pub const XY: [&str; 7] = ["t", "x", "y", "vx", "vy", "v", "m"];

/// The same for forces along r and theta. `vr` is how fast `r` grows and `omega` how
/// fast `theta` does. `theta` goes on past a whole turn.
pub const POLAR: [&str; 7] = ["t", "r", "theta", "vr", "omega", "v", "m"];

/// What a force between two bodies can use: the time, their distance, how fast it
/// grows, and their masses in the order of the bodies.
pub const BETWEEN: [&str; 5] = ["t", "d", "vd", "m1", "m2"];

const TIME: [&str; 1] = ["t"];

/// Room for any experiment, and few enough to show.
pub const MAX_NUMBERS: usize = 30;

/// What it costs to start working out a formula, in steps of one, so that very short
/// ones are not taken to be free.
const CALL: u64 = 20;

/// A limit on work, because a project can come from anywhere and must not hang the
/// program. It counts steps of formulas and not seconds, so that a model gives the same
/// answer on a slow computer. About a second or two at most.
pub struct Work(u64);

impl Work {
    pub const fn new() -> Self {
        Self(300_000_000)
    }

    pub fn spend(&mut self, cost: u64) -> Result<(), MotionError> {
        self.0 = self.0.checked_sub(cost).ok_or(MotionError::TooMuchWork)?;
        Ok(())
    }
}

/// A formula as typed.
pub struct Text<'a> {
    /// What it is for, as in "the formula for x".
    what: String,
    pub text: &'a str,
    names: &'static [&'static str],
}

/// A formula with the numbers of its model.
#[derive(Clone, Debug)]
pub struct Ready {
    pub what: String,
    expr: Expr,
    names: &'static [&'static str],
    numbers: Vec<f64>,
}

impl Ready {
    /// Its value, given one for each name it can use besides the numbers.
    pub fn at(&self, values: &[f64]) -> f64 {
        self.expr.eval(&[values, &self.numbers].concat())
    }

    /// How fast the value changes with the first of its names.
    pub fn slope(&self, values: &[f64]) -> f64 {
        self.expr.slopes(&[values, &self.numbers].concat())[0]
    }

    pub fn uses(&self, name: &str) -> bool {
        let place = self.names.iter().position(|n| *n == name);
        place.is_some_and(|k| self.expr.uses(k))
    }

    pub fn cost(&self) -> u64 {
        self.expr.length() as u64 + CALL
    }
}

impl MotionModel {
    /// The numbers that its formulas use and that have no value yet, in the order they
    /// appear.
    pub fn missing(&self) -> Result<Vec<String>, MotionError> {
        let mut missing = Vec::new();
        for formula in self.texts() {
            let names = unknown_names(formula.text, formula.names);
            for name in names.map_err(|error| wrong(&formula, error))? {
                let given = self.numbers.iter().any(|n| n.name == name);
                if !given && !missing.contains(&name) {
                    missing.push(name);
                }
            }
        }
        Ok(missing)
    }

    /// Everything about the formulas that can be told before working any out.
    pub(super) fn check(&self) -> Result<(), MotionError> {
        if self.numbers.len() > MAX_NUMBERS {
            return Err(MotionError::TooManyNumbers);
        }
        let texts = self.texts();
        for (k, number) in self.numbers.iter().enumerate() {
            let name = &number.name;
            // A name that already means something would quietly win or lose against the
            // number, so it has to be unknown to every formula.
            let is_new =
                |f: &Text| unknown_names(name, f.names).is_ok_and(|n| n == [name.as_str()]);
            let is_repeated = self.numbers[..k].iter().any(|n| n.name == *name);
            if is_repeated || !texts.iter().all(is_new) {
                return Err(MotionError::BadName(quoted(name)));
            }
            if !number.value.is_finite() {
                return Err(MotionError::BadNumber(name.clone()));
            }
        }
        match self.missing()? {
            missing if missing.is_empty() => Ok(()),
            missing => Err(MotionError::Missing(missing)),
        }
    }

    pub(super) fn ready(&self, formula: &Text) -> Result<Ready, MotionError> {
        let numbers = self.numbers.iter();
        let names: Vec<&str> = (formula.names.iter().copied())
            .chain(numbers.clone().map(|n| n.name.as_str()))
            .collect();
        let expr = Expr::parse(formula.text, &names).map_err(|error| wrong(formula, error))?;
        Ok(Ready {
            what: formula.what.clone(),
            expr,
            names: formula.names,
            numbers: numbers.map(|n| n.value).collect(),
        })
    }

    /// Two at once.
    pub(super) fn pair(&self, formulas: &[Text; 2]) -> Result<[Ready; 2], MotionError> {
        Ok([self.ready(&formulas[0])?, self.ready(&formulas[1])?])
    }

    /// The value of a formula that uses nothing but the numbers.
    pub(super) fn value(&self, formula: &Text) -> Result<f64, MotionError> {
        let value = self.ready(formula)?.at(&[]);
        let known = value.is_finite().then_some(value);
        known.ok_or_else(|| MotionError::NoStart(formula.what.clone()))
    }

    /// Every formula it has.
    pub(crate) fn texts(&self) -> Vec<Text<'_>> {
        match &self.motion {
            Motion::Position { axes, formulas } => positions(*axes, formulas).into(),
            Motion::Forces(forces) => {
                let of_body = |body| {
                    let start = starting(forces, body).into_iter().flatten().flatten();
                    let own = pushes(forces, body).into_iter();
                    own.chain(mass(forces, body)).chain(start)
                };
                let bodies = forces.bodies.iter().flat_map(of_body);
                bodies.chain(between(forces)).collect()
            }
        }
    }
}

fn wrong(formula: &Text, error: crate::expr::ExprError) -> MotionError {
    MotionError::Formula {
        what: formula.what.clone(),
        error,
    }
}

const fn directions(axes: Axes) -> [&'static str; 2] {
    match axes {
        Axes::Xy => ["x", "y"],
        Axes::Polar => ["r", "theta"],
    }
}

pub fn positions(axes: Axes, formulas: &[String; 2]) -> [Text<'_>; 2] {
    let what = directions(axes);
    [0, 1].map(|k| Text {
        what: what[k].into(),
        text: &formulas[k],
        names: &TIME,
    })
}

pub fn pushes<'a>(forces: &Forces, body: &'a Body) -> [Text<'a>; 2] {
    let law = match forces.law {
        Law::Force => "force",
        Law::Acceleration => "acceleration",
    };
    let along = directions(forces.axes);
    let names: &'static [&'static str] = match forces.axes {
        Axes::Xy => &XY,
        Axes::Polar => &POLAR,
    };
    [0, 1].map(|k| Text {
        what: format!("the {law} along {}{}", along[k], whose(forces, body)),
        text: &body.formulas[k],
        names,
    })
}

pub fn mass<'a>(forces: &Forces, body: &'a Body) -> Option<Text<'a>> {
    let text = body.mass.as_ref()?;
    Some(Text {
        what: format!("the mass{}", whose(forces, body)),
        text,
        names: &[],
    })
}

pub fn between(forces: &Forces) -> Option<Text<'_>> {
    Some(Text {
        what: "the force between them".into(),
        text: forces.between.as_ref()?,
        names: &BETWEEN,
    })
}

/// The place and the velocity at the start, if they are typed.
pub fn starting<'a>(forces: &Forces, body: &'a Body) -> Option<[[Text<'a>; 2]; 2]> {
    let Start::Typed { place, velocity } = &body.start else {
        return None;
    };
    let speeds = match forces.axes {
        Axes::Xy => ["vx", "vy"],
        Axes::Polar => ["vr", "omega"],
    };
    let names = [directions(forces.axes), speeds];
    let texts = [place, velocity];
    Some([0, 1].map(|i| {
        [0, 1].map(|k| Text {
            what: format!("the starting {}{}", names[i][k], whose(forces, body)),
            text: &texts[i][k],
            names: &[],
        })
    }))
}

/// Which body, where there could be a doubt.
fn whose(forces: &Forces, body: &Body) -> String {
    if forces.bodies.len() > 1 {
        format!(" of {}", quoted(&body.name))
    } else {
        String::new()
    }
}
