//! Made-up clips of a ball that bounces or is knocked, with every place known.

use std::ops::Range;
use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

/// Pixels to a metre.
pub const METRE: f64 = 200.0;
pub const G: f64 = 9.81;
/// Scatter of each tracked place in pixels, and what the tracker says it is.
pub const SCATTER: f64 = 0.05;
const STATED: f64 = 0.02;
/// The error of a click in a picture 640 pixels wide.
pub const CLICK: f64 = 640.0 / 800.0;

/// A ball that is let go or thrown, and changes its velocity at once at some moments.
#[derive(Clone, Debug)]
pub struct Flight {
    pub place: Point,
    pub velocity: Point,
    pub gravity: f64,
    /// When, and what the velocity is multiplied by, across and up.
    pub hits: Vec<(f64, Point)>,
}

impl Flight {
    /// Dropped from a height. It keeps this share of its speed at the ground.
    #[allow(dead_code)]
    pub fn drop(height: f64, share: f64) -> Self {
        let mut hits = Vec::new();
        let mut speed = (2.0 * G * height).sqrt();
        let mut time = speed / G;
        while time < 10.0 && speed > 0.3 {
            hits.push((time, Point::new(1.0, -share)));
            speed *= share;
            time += 2.0 * speed / G;
        }
        Self {
            place: Point::new(0.5, height),
            velocity: Point::new(0.3, 0.0),
            gravity: G,
            hits,
        }
    }

    /// Place and velocity at a time. Exactly at a hit it is that after it.
    pub fn at(&self, time: f64) -> (Point, Point) {
        let (mut place, mut velocity, mut now) = (self.place, self.velocity, 0.0);
        let pull = Point::new(0.0, -self.gravity);
        let mut go = |to: f64, place: &mut Point, velocity: &mut Point| {
            let step = to - now;
            *place = *place + *velocity * step + pull * (step * step / 2.0);
            *velocity = *velocity + pull * step;
            now = to;
        };
        for (when, share) in self.hits.iter().filter(|(when, _)| *when <= time) {
            go(*when, &mut place, &mut velocity);
            velocity = Point::new(velocity.x * share.x, velocity.y * share.y);
        }
        go(time, &mut place, &mut velocity);
        (place, velocity)
    }

    /// The velocity just before a hit.
    #[allow(dead_code)]
    pub fn before(&self, hit: usize) -> Point {
        let mut earlier = self.clone();
        earlier.hits.truncate(hit);
        earlier.at(self.hits[hit].0).1
    }
}

/// Times of the frames, evenly or not.
#[allow(dead_code)]
pub fn times(count: usize, rate: f64, uneven: f64, rng: &mut Noise) -> Vec<f64> {
    (0..count)
        .map(|i| (i as f64 + uneven * rng.uniform()) / rate)
        .collect()
}

/// Where a place is in the picture.
pub fn pixel(place: Point) -> Point {
    Point::new(40.0 + METRE * place.x, 460.0 - METRE * place.y)
}

/// Places followed from one click, with this correlation between neighbouring errors. The
/// first has no error of its own, as far as tracking says.
pub fn followed(
    flight: &Flight,
    times: &[f64],
    frames: Range<usize>,
    run: u32,
    link: f64,
    rng: &mut Noise,
) -> Vec<(usize, Mark)> {
    let mut error = |sigma: f64| Point::new(rng.gaussian(), rng.gaussian()) * sigma;
    let click = error(CLICK);
    let mut off = error(SCATTER);
    let mut marks = Vec::new();
    for frame in frames.clone() {
        if frame > frames.start {
            off = off * link + error(SCATTER * (1.0 - link * link).sqrt());
        }
        let stated = if frame == frames.start { 0.0 } else { STATED };
        let place = pixel(flight.at(times[frame]).0) + click + off;
        let mark = Mark {
            cov: Cov2::round(stated),
            run: Some(run),
            ..Mark::by_hand(times[frame], place, 14.0)
        };
        marks.push((frame, mark));
    }
    marks
}

/// Places clicked one by one.
#[allow(dead_code)]
pub fn clicked(
    flight: &Flight,
    times: &[f64],
    frames: impl Iterator<Item = usize>,
    rng: &mut Noise,
) -> Vec<(usize, Mark)> {
    let mark = |frame: usize| {
        let off = Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
        let place = pixel(flight.at(times[frame]).0) + off;
        (frame, Mark::by_hand(times[frame], place, 14.0))
    };
    frames.map(mark).collect()
}

/// With an exact scale that is nearly as long as the picture is high, and the axes on the
/// ground.
pub fn project(rate: f64, marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let clip = Clip {
        name: "ball.mp4".into(),
        width: 640,
        height: 480,
        frames: 1000,
        rate,
    };
    let mut project = Project::new(clip);
    project.calibration.scale = Some(Scale::Line {
        a: pixel(Point::new(0.0, 0.0)),
        b: pixel(Point::new(0.0, 2.0)),
        length: 2.0,
    });
    project.calibration.unit = "m".into();
    project.calibration.origin = Some(pixel(Point::new(0.0, 0.0)));
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

#[allow(dead_code)]
pub fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}
