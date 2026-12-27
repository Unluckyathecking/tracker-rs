//! Momentum and kinetic energy of objects moving at steady velocities.

use super::carry::Inputs;
use super::lines::{Lines, MIN_FRAMES, fit_lines};
use super::{Body, BodyError, SAME_FRAME, shared_frames};
use crate::geom::{Measured, Point};
use crate::kinematics::{Sample, Vector};
use crate::notation::seconds;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Part of the video, in seconds, including both ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [from, to] = [self.from, self.to].map(|time| seconds(time, 3));
        write!(f, "between {from} and {to}")
    }
}

/// One object, or several together.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moving {
    /// Of the centre of mass, for several together.
    pub velocity: Vector,
    pub momentum: Vector,
    /// For several together, the sum over them.
    pub kinetic_energy: Measured,
}

/// What objects did over a span of steady motion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steady {
    /// Frames the velocities came from.
    pub frames: usize,
    pub objects: Vec<Moving>,
    pub total: Moving,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// Velocities from straight lines through the positions in `span`, and what
/// follows from them. `scale_uncertainty` is a fraction, as given by
/// [`crate::calibration::Calibration::scale_uncertainty`], and is included in
/// every uncertainty. Marks along a ruler give no such fraction.
///
/// Only frames showing every object count. The velocities are averages over
/// them: if an object speeds up or slows down by too little to show, the
/// uncertainties do not cover it.
pub fn steady(bodies: &[Body], span: Span, scale_uncertainty: f64) -> Result<Steady, BodyError> {
    let model = Model::read(bodies, &[span], None, scale_uncertainty)?;
    Ok(model.describe(0))
}

/// Everything measured, as one list of inputs, so that errors shared between
/// results stay shared. Functions of an input list `x` leave out the scale.
pub struct Model {
    pub inputs: Inputs,
    objects: usize,
    /// How fast each velocity changes.
    changing: Vec<f64>,
    /// Uncertainty of the least certain acceleration. Zero for averages.
    pub acceleration_error: f64,
    spans: Vec<(usize, Vec<String>)>,
}

impl Model {
    /// With velocities averaged over each span, or those at the time `at`. If that
    /// is unsure, everything speeding up or slowing down is unsure with it.
    pub fn read(
        bodies: &[Body],
        spans: &[Span],
        at: Option<Measured>,
        scale_uncertainty: f64,
    ) -> Result<Self, BodyError> {
        check_all(bodies, scale_uncertainty)?;
        let mut inputs = Inputs::default();
        let mut described = Vec::new();
        let mut changing = Vec::new();
        let mut acceleration_error = 0.0f64;
        for span in spans {
            let (lines, notes) = velocities(bodies, *span, at.map(|t| t.value))?;
            inputs.add_group(&lines.slopes, lines.cov, lines.freedom, &lines.unseen);
            described.push((lines.frames, notes));
            changing.extend(lines.changing);
            acceleration_error = acceleration_error.max(lines.acceleration_error);
        }
        inputs.add(Measured::new(0.0, at.map_or(0.0, |t| t.sigma)));
        Ok(Self {
            acceleration_error,
            ..Self::with(inputs, changing, bodies, described, scale_uncertainty)
        })
    }

    /// From velocities already known at one moment, as read from the video.
    pub fn at_moment(bodies: &[Body], velocities: &[Vector], scale_uncertainty: f64) -> Self {
        let mut inputs = Inputs::default();
        for v in velocities {
            inputs.add(v.x);
            inputs.add(v.y);
        }
        inputs.add(Measured::default());
        let steady = vec![0.0; 2 * bodies.len()];
        Self::with(inputs, steady, bodies, Vec::new(), scale_uncertainty)
    }

    /// `inputs` holds the velocities, in the order span, object, direction, and how
    /// much later than they were read the moment is. The masses, the nearnesses and
    /// the scale go after them.
    fn with(
        mut inputs: Inputs,
        changing: Vec<f64>,
        bodies: &[Body],
        spans: Vec<(usize, Vec<String>)>,
        scale_uncertainty: f64,
    ) -> Self {
        for body in bodies {
            inputs.add(body.mass);
        }
        let (nearer, scale_uncertainty) = shared_distance(bodies, scale_uncertainty);
        for one in nearer {
            inputs.add(one);
        }
        inputs.add(Measured::new(1.0, scale_uncertainty));
        Self {
            inputs,
            objects: bodies.len(),
            changing,
            acceleration_error: 0.0,
            spans,
        }
    }

    pub fn velocity(&self, x: &[f64], span: usize, object: usize) -> Point {
        let k = 2 * (span * self.objects + object);
        let nearer = x[x.len() - 1 - self.objects + object];
        let later = x[self.changing.len()];
        let at = |k: usize| x[k] + self.changing[k] * later;
        Point::new(at(k), at(k + 1)) * (1.0 - nearer)
    }

    fn mass(&self, x: &[f64], object: usize) -> f64 {
        x[x.len() - 1 - 2 * self.objects + object]
    }

    fn momentum(&self, x: &[f64], span: usize, object: usize) -> Point {
        self.velocity(x, span, object) * self.mass(x, object)
    }

    fn energy(&self, x: &[f64], span: usize, object: usize) -> f64 {
        self.mass(x, object) * self.velocity(x, span, object).length().powi(2) / 2.0
    }

    pub fn total_momentum(&self, x: &[f64], span: usize) -> Point {
        (0..self.objects).fold(Point::default(), |sum, k| sum + self.momentum(x, span, k))
    }

    pub fn total_energy(&self, x: &[f64], span: usize) -> f64 {
        (0..self.objects).map(|k| self.energy(x, span, k)).sum()
    }

    /// A result that grows as the scale to the given power.
    pub fn scaled(&self, power: i32, f: impl Fn(&[f64]) -> f64) -> Measured {
        self.inputs.carry(|x| f(x) * x[x.len() - 1].powi(power))
    }

    pub fn vector(&self, f: impl Fn(&[f64]) -> Point) -> Vector {
        Vector {
            x: self.scaled(1, |x| f(x).x),
            y: self.scaled(1, |x| f(x).y),
        }
    }

    /// Each object.
    pub fn each(&self, span: usize) -> Vec<Moving> {
        let object = |k| Moving {
            velocity: self.vector(|x| self.velocity(x, span, k)),
            momentum: self.vector(|x| self.momentum(x, span, k)),
            kinetic_energy: self.scaled(2, |x| self.energy(x, span, k)),
        };
        (0..self.objects).map(object).collect()
    }

    /// All objects together.
    pub fn total(&self, span: usize) -> Moving {
        let mass = |x: &[f64]| (0..self.objects).map(|k| self.mass(x, k)).sum::<f64>();
        Moving {
            velocity: self.vector(|x| self.total_momentum(x, span) * (1.0 / mass(x))),
            momentum: self.vector(|x| self.total_momentum(x, span)),
            kinetic_energy: self.scaled(2, |x| self.total_energy(x, span)),
        }
    }

    pub fn describe(&self, span: usize) -> Steady {
        let (frames, notes) = self.spans[span].clone();
        Steady {
            frames,
            objects: self.each(span),
            total: self.total(span),
            notes,
        }
    }
}

/// Refuse objects or a scale that no answer could come from.
pub fn check_all(bodies: &[Body], scale_uncertainty: f64) -> Result<(), BodyError> {
    if bodies.is_empty() {
        return Err(BodyError::NoObjects);
    }
    if !(scale_uncertainty.is_finite() && scale_uncertainty >= 0.0) {
        return Err(BodyError::BadScale);
    }
    bodies.iter().try_for_each(Body::check)
}

/// How much nearer the camera each object is, and the scale's uncertainty. The
/// error of a distance that all share is moved from the one to the other.
pub fn shared_distance(bodies: &[Body], scale_uncertainty: f64) -> (Vec<Measured>, f64) {
    let each: Vec<Measured> = bodies.iter().map(|b| b.nearer).collect();
    if each.windows(2).any(|w| w[0] != w[1]) {
        return (each, scale_uncertainty);
    }
    let shared = each.first().copied().unwrap_or_default();
    let known = Measured::new(shared.value, 0.0);
    let stretch = shared.sigma / (1.0 - shared.value);
    (vec![known; each.len()], scale_uncertainty.hypot(stretch))
}

fn velocities(
    bodies: &[Body],
    span: Span,
    at: Option<f64>,
) -> Result<(Lines, Vec<String>), BodyError> {
    let within = |body: &Body| -> Vec<Sample> {
        let whole = span.from - SAME_FRAME..=span.to + SAME_FRAME;
        let inside = |s: &&Sample| whole.contains(&s.time);
        body.track.iter().filter(inside).copied().collect()
    };
    let tracks: Vec<Vec<Sample>> = bodies.iter().map(within).collect();
    let views: Vec<&[Sample]> = tracks.iter().map(Vec::as_slice).collect();
    let rows = shared_frames(&views);
    let found = rows.len();
    if found < MIN_FRAMES {
        let span = span.to_string();
        return Err(BodyError::TooFewFrames { span, found });
    }
    let mut notes = Vec::new();
    for (body, track) in bodies.iter().zip(&tracks) {
        let unused = track.len() - found;
        if unused > 0 {
            let s = if unused == 1 { "" } else { "s" };
            notes.push(format!(
                "{unused} point{s} of {} {span} went unused, because another object has no position in the same frame.",
                body.name
            ));
        }
    }
    let lines = fit_lines(&rows, at);
    let problem = if at.is_some() {
        "slow down or speed up evenly {span}, so its velocity at the contact is in doubt"
    } else {
        "keep a steady velocity {span}, so its velocity here is an average"
    };
    for (body, bent) in bodies.iter().zip(lines.bent.chunks(2)) {
        if bent.contains(&true) {
            let problem = problem.replace("{span}", &span.to_string());
            notes.push(format!(
                "{} did not {problem}. A shorter span would vary less.",
                body.name
            ));
        }
    }
    Ok((lines, notes))
}
