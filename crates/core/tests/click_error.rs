//! Whether lengths and g hold the truth when each click is out by one point of the screen.

use tracker_core::calibration::{CLICK_SIGMA, Scale};
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::measure::{Place, Ruler};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RUNS: usize = 2000;
const RATE: f64 = 60.0;
const G: f64 = 9.81;
/// How many metres the picture is wide, and how long the scale and the tape are.
const ACROSS: f64 = 3.2;
const SCALE: f64 = 0.64;
const TAPE: f64 = 1.6;
const SIZES: [(usize, usize); 3] = [(854, 480), (1920, 1080), (3840, 2160)];

fn clicked(x: f64, y: f64, error: f64, rng: &mut Noise) -> Point {
    Point::new(x, y) + Point::new(rng.gaussian(), rng.gaussian()) * error
}

/// A ball that falls for half a second, followed from one click. Its scale is 160 points of
/// the screen long.
fn fall((width, height): (usize, usize), error: f64, rng: &mut Noise) -> Project {
    let metre = width as f64 / ACROSS;
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width,
        height,
        frames: 30,
        rate: RATE,
    });
    project.calibration.scale = Some(Scale::Line {
        a: clicked(0.1 * metre, 0.2 * metre, error, rng),
        b: clicked(0.1 * metre, (0.2 + SCALE) * metre, error, rng),
        length: SCALE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    let start = clicked(1.6 * metre, 0.1 * metre, error, rng);
    // The same ball at every size of picture, as it blurs by how far it moves for its size.
    let radius = 9.0 * width as f64 / 854.0;
    for frame in 0..30 {
        let time = frame as f64 / RATE;
        let scatter = if frame == 0 { 0.0 } else { 0.05 };
        let place = start + Point::new(0.0, G * time * time / 2.0 * metre);
        let mark = Mark {
            cov: Cov2::round(scatter),
            run: Some(0),
            ..Mark::by_hand(time, clicked(place.x, place.y, scatter, rng), radius)
        };
        project.put(0, frame, mark);
    }
    project
}

fn g(project: &Project) -> Measured {
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    analysis.fit(choice).unwrap().parameters[2]
}

fn length(project: &Project, error: f64, rng: &mut Noise) -> Measured {
    let metre = project.clip.width as f64 / ACROSS;
    let stated = project.calibration.click_error();
    let ends = [0.5, 0.5 + TAPE].map(|x| clicked(x * metre, metre, error, rng));
    let [a, b] = ends.map(|end| Place::click(end, stated));
    let tape = Ruler::new(project).unwrap().tape(a, b).unwrap();
    tape.length.measured()
}

fn holds(found: Measured, truth: f64) -> usize {
    usize::from((found.value - truth).abs() < 1.96 * found.sigma)
}

#[test]
fn lengths_and_g_hold_when_clicks_are_a_point_of_the_screen_out() {
    let mut rng = Noise::new(51);
    for size in SIZES {
        let error = size.0 as f64 / 800.0;
        // Of the length and of g, then the same if clicks were taken to be as good as they
        // can be.
        let mut inside = [0; 4];
        for _ in 0..RUNS {
            let project = fall(size, error, &mut rng);
            let (length, g) = (length(&project, error, &mut rng), g(&project));
            let shared = project.calibration.scale_uncertainty().unwrap() * g.value;
            let own = (g.sigma.powi(2) - shared.powi(2)).max(0.0).sqrt();
            let better = CLICK_SIGMA / error;
            let sure_length = Measured::new(length.value, length.sigma * better);
            let sure_g = Measured::new(g.value, own.hypot(shared * better));
            for (count, (found, truth)) in
                inside
                    .iter_mut()
                    .zip([(length, TAPE), (g, -G), (sure_length, TAPE), (sure_g, -G)])
            {
                *count += holds(found, truth);
            }
        }
        let shares = inside.map(|n| n as f64 / RUNS as f64);
        println!("PASSMARK {size:?}, length and g, then with 0.5 px: {shares:.3?}");
        for share in &shares[..2] {
            assert!((0.92..=0.98).contains(share), "{size:?} {shares:?}");
        }
        // Otherwise this test would prove nothing.
        for share in &shares[2..] {
            assert!(*share < 0.75, "{size:?} {shares:?}");
        }
    }
}

/// The price of that, for someone who zooms in and takes care.
#[test]
fn careful_clicks_are_called_worse_than_they_are_by_a_known_amount() {
    let mut rng = Noise::new(52);
    for size in SIZES {
        let (mut squares, mut stated) = (0.0, 0.0);
        for _ in 0..RUNS {
            let project = fall(size, CLICK_SIGMA, &mut rng);
            let found = length(&project, CLICK_SIGMA, &mut rng);
            squares += (found.value - TAPE).powi(2);
            stated += found.sigma;
        }
        let runs = RUNS as f64;
        let wider = (stated / runs) / (squares / runs).sqrt();
        println!("PASSMARK {size:?}, careful clicks: stated {wider:.2} times too wide");
        let expected = size.0 as f64 / 800.0 / CLICK_SIGMA;
        assert!((wider / expected - 1.0).abs() < 0.1, "{size:?} {wider}");
    }
}
