//! Work out a model for a project, frame by frame.

use super::forces::{Moving, State};
use super::formulas::{Ready, Work, positions};
use super::sight::Sight;
use super::solve::Run;
use super::start::Prepared;
use super::{Axes, Measurement, Motion, MotionError, MotionModel};
use crate::geom::Point;
use crate::project::Project;

/// What a model says would happen.
#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    /// One for each body.
    pub paths: Vec<Path>,
    /// Unit of length.
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub name: String,
    pub moments: Vec<Moment>,
    /// The measured values it starts from, if it does. Show their uncertainty beside
    /// the model, which has none of its own.
    pub start: Option<Measurement>,
}

/// A body in one frame, in real units. Not measured, so without uncertainties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub frame: usize,
    /// Seconds from the start of the video, as the file tells it.
    pub video_time: f64,
    /// Real seconds from [`Project::zero`], as in the project's graphs.
    pub time: f64,
    pub position: Point,
    /// `None` where a formula for the position has no slope.
    pub velocity: Option<Point>,
    /// `None` for a model that gives the position itself.
    pub acceleration: Option<Point>,
    /// `None` if it is out of sight, or far outside the picture.
    pub pixel: Option<Point>,
}

/// A frame's number, and both its times.
type Frame = (usize, f64, f64);

impl Project {
    /// Work out a model. `times` holds the time of every frame of the video in seconds
    /// from its first, as [`Video::time`](crate::video::Video::time) gives it.
    pub fn predict(&self, model: &MotionModel, times: &[f64]) -> Result<Prediction, MotionError> {
        model.check()?;
        let sight = Sight::new(self)?;
        let frames = frames(self, model, times)?;
        let mut work = Work::new();
        let paths = match &model.motion {
            Motion::Position { axes, formulas } => {
                let pair = model.pair(&positions(*axes, formulas))?;
                vec![placed(model, *axes, &pair, &frames, &sight, &mut work)?]
            }
            Motion::Forces(forces) => {
                let prepared = model.prepare(forces, self)?;
                pushed(&prepared, &frames, &sight, &mut work)?
            }
        };
        Ok(Prediction {
            paths,
            unit: self.calibration.unit().to_owned(),
        })
    }
}

fn frames(
    project: &Project,
    model: &MotionModel,
    times: &[f64],
) -> Result<Vec<Frame>, MotionError> {
    let run = times.get(model.first..=model.last);
    let (zero, scale) = (project.zero().time, project.time_scale());
    let frame = |(k, time): (usize, &f64)| (model.first + k, *time, (time - zero) * scale);
    let run = run.unwrap_or_default().iter().enumerate();
    let frames: Vec<Frame> = run.map(frame).collect();
    let in_order = frames.windows(2).all(|w| w[0].2 < w[1].2);
    let good = in_order && !frames.is_empty() && frames.iter().all(|f| f.2.is_finite());
    good.then_some(frames).ok_or(MotionError::NoFrames)
}

fn pushed(
    prepared: &Prepared,
    frames: &[Frame],
    sight: &Sight,
    work: &mut Work,
) -> Result<Vec<Path>, MotionError> {
    let times: Vec<f64> = frames.iter().map(|f| f.2).collect();
    let run = Run {
        system: &prepared.system,
        start: prepared.state,
        angles: prepared.angles,
        times: &times,
        pixel: sight.pixel,
    };
    let steps = run.solve(work)?;
    let path = |(k, (name, start)): (usize, &(String, Option<Measurement>))| {
        let at = |(frame, (state, rates)): (&Frame, &(State, State))| Moment {
            acceleration: Some(rates[k].velocity),
            ..moment(*frame, state[k].place, Some(state[k].velocity), sight)
        };
        Path {
            name: name.clone(),
            moments: frames.iter().zip(&steps).map(at).collect(),
            start: *start,
        }
    };
    Ok(prepared.bodies.iter().enumerate().map(path).collect())
}

fn moment(
    (frame, video_time, time): Frame,
    position: Point,
    velocity: Option<Point>,
    sight: &Sight,
) -> Moment {
    Moment {
        frame,
        video_time,
        time,
        position,
        velocity,
        acceleration: None,
        pixel: sight.pixel_of(position),
    }
}

/// A body whose place is given.
fn placed(
    model: &MotionModel,
    axes: Axes,
    pair: &[Ready; 2],
    frames: &[Frame],
    sight: &Sight,
    work: &mut Work,
) -> Result<Path, MotionError> {
    // The slope takes about three times as long as the value.
    let cost: u64 = pair.iter().map(|formula| 4 * formula.cost()).sum();
    let at = |frame: &Frame| {
        work.spend(cost)?;
        let time = frame.2;
        let place = [pair[0].at(&[time]), pair[1].at(&[time])];
        if let Some(k) = place.iter().position(|value| !value.is_finite()) {
            let what = pair[k].what.clone();
            return Err(MotionError::NoValue { what, time });
        }
        let speed = [pair[0].slope(&[time]), pair[1].slope(&[time])];
        let now = match axes {
            Axes::Xy => Moving {
                place: Point::new(place[0], place[1]),
                velocity: Point::new(speed[0], speed[1]),
            },
            Axes::Polar => Moving::from_polar(place, speed),
        };
        let velocity = now.velocity.is_finite().then_some(now.velocity);
        Ok(moment(*frame, now.place, velocity, sight))
    };
    Ok(Path {
        name: model.name.clone(),
        moments: frames.iter().map(at).collect::<Result<_, _>>()?,
        start: None,
    })
}
