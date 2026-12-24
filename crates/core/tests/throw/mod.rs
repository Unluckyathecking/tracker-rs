//! Made-up clips of a thrown object, and how often what is said about them holds.

use tracker_core::analysis::Analysis;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
/// The error of a click in a picture 640 pixels wide.
pub const CLICK: f64 = 640.0 / 800.0;
/// Scatter of each tracked point, and what the tracker says it is.
pub const SCATTER: f64 = 0.05;
const STATED: f64 = 0.02;
/// Pixels a second each second, downwards.
pub const G: f64 = 2550.0;

// Not every test file that uses this module fits a curve.
#[allow(dead_code)]
pub const HEIGHT: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

pub fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

/// Right of and above the bottom left corner, in pixels.
pub fn place(t: f64) -> Point {
    Point::new(80.0 + 416.0 * t, 80.0 + 1275.0 * t - G * t * t / 2.0)
}

pub fn error(rng: &mut Noise, sigma: f64) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * sigma
}

pub fn mark(frame: usize, off: Point, sigma: f64, run: Option<u32>) -> (usize, Mark) {
    let p = place(time(frame));
    let pixel = Point::new(p.x, 480.0 - p.y) + off;
    let mark = Mark {
        cov: Cov2::round(sigma),
        run,
        ..Mark::by_hand(time(frame), pixel, 14.0)
    };
    (frame, mark)
}

/// Tracking from one click. The clicked place is no better than those that follow, though
/// tracking gives it no error.
/// Neighbouring frames have this correlation, `link`, between their errors.
pub fn follow_linked(
    frames: std::ops::Range<usize>,
    run: u32,
    link: f64,
    rng: &mut Noise,
) -> Vec<(usize, Mark)> {
    let click = error(rng, CLICK);
    let off = linked_errors(frames.len(), link, rng);
    follow_errors(frames, run, off.into_iter().map(|off| click + off))
}

pub fn linked_errors(count: usize, link: f64, rng: &mut Noise) -> Vec<Point> {
    let mut off = error(rng, SCATTER);
    let mut errors = vec![off];
    for _ in 1..count {
        off = off * link + error(rng, SCATTER * (1.0 - link * link).sqrt());
        errors.push(off);
    }
    errors
}

/// Tracking whose places are off by just this much.
pub fn follow_errors(
    frames: std::ops::Range<usize>,
    run: u32,
    off: impl Iterator<Item = Point>,
) -> Vec<(usize, Mark)> {
    let first = frames.start;
    let marks = frames.zip(off).map(|(frame, off)| {
        let stated = if frame == first { 0.0 } else { STATED };
        mark(frame, off, stated, Some(run))
    });
    marks.collect()
}

pub fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 100,
        rate: RATE,
    };
    let mut project = Project::new(clip);
    // The bottom left corner, which `place` counts from.
    project.calibration.origin = Some(Point::new(0.0, 480.0));
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

/// Of the last object, which others may stand before.
pub fn analyse(project: &Project) -> Analysis {
    project.analyse(project.objects.last().unwrap()).unwrap()
}

/// Counts how often 95 % intervals hold the truth.
#[derive(Clone, Default)]
pub struct Coverage {
    inside: u32,
    total: u32,
    /// Sums of the squares of the errors, and of the uncertainties.
    missed: f64,
    stated: f64,
}

impl Coverage {
    pub fn add(&mut self, found: Measured, truth: f64) {
        self.inside += u32::from((found.value - truth).abs() < 1.96 * found.sigma);
        self.total += 1;
        self.missed += (found.value - truth).powi(2);
        self.stated += found.sigma.powi(2);
    }

    pub fn share(&self, name: &str) -> f64 {
        let share = f64::from(self.inside) / f64::from(self.total);
        println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * share);
        share
    }

    // Nor does every file hold all its shares to the same limits.
    #[allow(dead_code)]
    pub fn check(&self, name: &str) {
        let share = self.share(name);
        assert!((0.92..=0.98).contains(&share), "{name}: {share}");
    }

    /// How many times the real errors the stated ones are.
    pub fn width(&self, name: &str) -> f64 {
        let wide = (self.stated / self.missed).sqrt();
        println!("PASSMARK {name}: {wide:.2} times the real error");
        wide
    }

    /// The same for places followed from picture to picture. How far their errors go
    /// together is not known, so a strong link is allowed for. Without one, the interval
    /// is too wide, by up to about four times. For a height measured from a place that the
    /// curve itself goes through it is five.
    #[allow(dead_code)]
    pub fn check_followed(&self, name: &str) {
        self.check_width(name, 6.0);
    }

    /// That it holds, and is no more than so many times wider than the real error.
    #[allow(dead_code)]
    pub fn check_width(&self, name: &str, most: f64) {
        let (share, wide) = (self.share(name), self.width(name));
        assert!(share >= 0.92, "{name}: {share}");
        assert!(wide < most, "{name}: {wide}");
    }
}
