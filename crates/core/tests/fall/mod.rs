//! One fall, to compare what everything that shows or exports it says. The tests of the
//! command line and of the window use this file too.

use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::table::{Decimal, Value};

/// In pixels. As large as the error of a click is taken to be in this picture.
const CLICK: f64 = 0.8;
/// Of each followed place, and what tracking says it is.
const SCATTER: f64 = 0.05;
const STATED: f64 = 0.02;

/// A followed place, one that is alone in the part with the curve, a click that nothing was
/// followed from, a place put by hand, and one that was followed after that.
pub const FRAMES: [usize; 5] = [34, 37, 38, 41, 50];
pub const QUANTITIES: [Quantity; 3] = [Quantity::Y, Quantity::Vy, Quantity::Speed];

/// The sample throw from its highest point on. The ball is lost twice and marked by hand for
/// a while. The curve starts at the last place before that.
pub fn fall() -> Project {
    let mut rng = Noise::new(5);
    let mut ball = TrackedObject::new("Ball");
    let mut follow = |frames: std::ops::Range<usize>| {
        let click = off(&mut rng, CLICK);
        for frame in frames.clone() {
            let stated = if frame == frames.start { 0.0 } else { STATED };
            let mark = Mark {
                cov: Cov2::round(stated),
                run: Some(frames.start as u32),
                ..mark(frame, click + off(&mut rng, SCATTER))
            };
            ball.marks.insert(frame, mark);
        }
    };
    follow(30..38);
    follow(38..39);
    follow(44..demo::FRAMES);
    for frame in 39..44 {
        ball.marks.insert(frame, mark(frame, off(&mut rng, CLICK)));
    }
    ball.fit = Some(FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: Some((demo::time(37), demo::time(demo::FRAMES - 1))),
    });
    let mut project = Project::new(Clip {
        name: "throw.mp4".into(),
        width: 640,
        height: 480,
        frames: demo::FRAMES,
        rate: 60.0,
    });
    let (a, b) = demo::ROD;
    project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    project.calibration.unit = "m".into();
    project.objects.push(ball);
    project
}

fn off(rng: &mut Noise, sigma: f64) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * sigma
}

fn mark(frame: usize, off: Point) -> Mark {
    let time = demo::time(frame);
    Mark::by_hand(time, demo::pixel(time) + off, 14.0)
}

pub fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

/// What everything has to show for one of [`FRAMES`].
pub fn value(analysis: &Analysis, frame: usize, quantity: Quantity) -> Value {
    let row = analysis.rows.iter().find(|row| row.frame == frame).unwrap();
    let found = analysis.value(row, quantity).and_then(Value::measured);
    let has_error = found.filter(|value| value.half().is_some());
    has_error.unwrap_or_else(|| panic!("{quantity:?} in frame {frame}: {found:?}"))
}

/// What everything has to show for the numbers of the curve.
pub fn curve(project: &Project) -> Vec<Value> {
    let fit = analyse(project).fit(project.objects[0].fit.unwrap());
    let fit = fit.unwrap();
    let values = fit.parameters.iter().map(|found| fit.value(*found));
    let values: Vec<Value> = values.map(Option::unwrap).collect();
    assert_eq!(values.len(), 3);
    assert!(values.iter().all(|v| v.half().is_some()), "{values:?}");
    values
}

/// Check the lines for [`FRAMES`] in a table written as text.
pub fn check_table(text: &str, separator: char, analysis: &Analysis) {
    let lines: Vec<Vec<&str>> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split(separator).map(|c| c.trim_matches('"')).collect())
        .collect();
    let column = |start: &str| {
        let found = lines[0].iter().position(|name| name.starts_with(start));
        found.unwrap_or_else(|| panic!("{start:?} in {:?}", lines[0]))
    };
    for frame in FRAMES {
        let is_frame = |line: &&Vec<&str>| line[column("Frame")] == frame.to_string();
        let line = lines.iter().find(is_frame).unwrap();
        for quantity in QUANTITIES {
            let name = format!("{} / m", quantity.symbol());
            let number = |name: &str| line[column(name)].parse::<f64>().unwrap();
            let read = Value::new(number(&name), Some(number(&format!("± {name}")))).unwrap();
            let expected = value(analysis, frame, quantity).rounded(Decimal::Point);
            assert_eq!(read.rounded(Decimal::Point), expected, "{name}, {frame}");
        }
    }
}
