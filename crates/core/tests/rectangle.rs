//! A scale from the corners of a rectangle, seen by a tilted camera.

use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::fit::{FitError, Model};
use tracker_core::geom::{Measured, Point};
use tracker_core::measure::Ruler;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const FALL: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

const PICTURE: (usize, usize) = (1280, 720);

/// How far out a click is, as the program has it for a picture of this size.
fn click_error() -> f64 {
    Calibration::pixels(PICTURE.0, PICTURE.1).click_error()
}

/// A camera 4 m away from a wall, turned to one side and looking up.
fn see(x: f64, y: f64) -> Point {
    let depth = 4.0 + 0.4 * x + 0.3 * y;
    Point::new(640.0 + 1200.0 * x / depth, 360.0 - 1200.0 * y / depth)
}

/// A poster of 0.6 m by 0.8 m on the wall, clicked with this much scatter.
fn poster(mut slip: impl FnMut() -> Point) -> Scale {
    let corners = [(-0.3, -0.4), (0.3, -0.4), (0.3, 0.4), (-0.3, 0.4)];
    Scale::Rectangle {
        corners: corners.map(|(x, y)| see(x, y) + slip()),
        width: 0.6,
        height: 0.8,
    }
}

/// A ball beside it that falls with 1.6 m/s² for a second, seen perfectly.
fn project(from: Point, scale: Scale) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: PICTURE.0,
        height: PICTURE.1,
        frames: 31,
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..31 {
        let time = f64::from(frame) / 30.0;
        let at = see(from.x, from.y - 0.8 * time * time);
        project.put(0, frame as usize, Mark::by_hand(time, at, 9.0));
    }
    project.calibration.scale = Some(scale);
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

/// How far it fell, without the error of the clicks on the ball, which are perfect here.
fn fallen(analysis: &Analysis) -> Measured {
    let (first, last) = (&analysis.rows[0], analysis.rows.last().unwrap());
    let all = analysis.value(last, Quantity::Y).unwrap();
    let clicks = [first, last].map(|row| row.state.position.y.sigma.powi(2));
    let corners = all.sigma.powi(2) - clicks[0] - clicks[1];
    Measured::new(all.value, corners.sqrt())
}

/// The corners are clicked again in each run.
#[test]
fn the_uncertainty_holds_the_truth_beside_the_rectangle_and_far_from_it() {
    const RUNS: u32 = 300;
    let mut sizes = Vec::new();
    for from in [Point::new(0.0, 0.4), Point::new(0.9, 0.7)] {
        let mut rng = Noise::new(31);
        let (mut inside, mut size, mut square) = ([0u32; 2], 0.0, 0.0);
        for _ in 0..RUNS {
            let slip = || Point::new(rng.gaussian(), rng.gaussian()) * click_error();
            let analysis = analyse(&project(from, poster(slip)));
            let rate = analysis.fit(FALL).unwrap().parameters[2];
            let fallen = fallen(&analysis);
            for (k, (found, truth)) in [(rate, -1.6), (fallen, -0.8)].into_iter().enumerate() {
                inside[k] += u32::from((found.value - truth).abs() < 1.96 * found.sigma);
            }
            size += fallen.sigma / f64::from(RUNS);
            square += ((fallen.value + 0.8) / fallen.sigma).powi(2) / f64::from(RUNS);
        }
        let enough = inside.iter().all(|n| *n > RUNS * 92 / 100);
        assert!(enough, "{from:?}: {inside:?}");
        // Nor may it be much larger than the real error.
        assert!((square.sqrt() - 1.0).abs() < 0.15, "{from:?}: {square}");
        sizes.push(size);
    }
    // No one fraction could serve both.
    assert!(sizes[1] > 2.0 * sizes[0], "{sizes:?}");
}

#[test]
fn a_perfect_rectangle_gives_the_real_motion() {
    let analysis = analyse(&project(Point::new(0.9, 0.7), poster(Point::default)));
    assert!((fallen(&analysis).value + 0.8).abs() < 1e-9);
    let about = analysis.about_uncertainties();
    let placing = "the error of placing the corners of the rectangle";
    assert!(about.contains(placing), "{about}");
    assert_eq!(analysis.scale_error, f64::INFINITY);
}

#[test]
fn motion_far_from_a_small_rectangle_is_pointed_out() {
    let warns = |from, scale| {
        let notes = analyse(&project(from, scale)).notes;
        notes.iter().any(|note| note.contains("larger rectangle"))
    };
    assert!(warns(Point::new(0.9, 0.7), poster(Point::default)));
    let corners = [(-1.4, -0.9), (1.4, -0.9), (1.4, 1.0), (-1.4, 1.0)];
    let wall = Scale::Rectangle {
        corners: corners.map(|(x, y)| see(x, y)),
        width: 2.8,
        height: 1.9,
    };
    assert!(!warns(Point::new(0.0, 0.4), wall));
}

/// What a short length at these places on the wall is out by as a fraction: the typical
/// error, across or down, over many clicks on the corners.
fn real_errors<const N: usize>(places: [Point; N]) -> [f64; N] {
    const RUNS: u32 = 2000;
    const STEP: f64 = 0.005;
    let mut rng = Noise::new(5);
    let mut squares = [[0.0; 2]; N];
    for _ in 0..RUNS {
        let slip = || Point::new(rng.gaussian(), rng.gaussian()) * click_error();
        let clicked = project(Point::default(), poster(slip)).mapping().unwrap();
        for (at, squares) in places.iter().zip(&mut squares) {
            for (by, square) in [(STEP, 0.0), (0.0, STEP)].iter().zip(squares) {
                let end = |sign: f64| clicked.to_world(see(at.x + sign * by.0, at.y + sign * by.1));
                let found = end(1.0).distance(end(-1.0));
                *square += (found / (2.0 * STEP) - 1.0).powi(2) / f64::from(RUNS);
            }
        }
    }
    squares.map(|[across, down]| across.max(down).sqrt())
}

#[test]
fn the_error_of_a_length_is_right_in_the_rectangle_and_far_from_it() {
    let middle = Point::default();
    let corner = Point::new(0.3, 0.4);
    // One rectangle further out.
    let far = corner + Point::new(0.6, 0.8);
    let places = [middle, corner, far];
    let real = real_errors(places);
    let clip = project(middle, poster(Point::default));
    let ruler = Ruler::new(&clip).unwrap();
    let stated = places.map(|at| ruler.scale_error_at(see(at.x, at.y)).unwrap());
    for (real, stated) in real.iter().zip(&stated) {
        assert!((stated / real - 1.0).abs() < 0.1, "{real:?} {stated:?}");
    }
    // Against that of a line as long as the shortest side, which would serve for none.
    let shortest = see(-0.3, 0.4).distance(see(0.3, 0.4));
    let line = click_error() * std::f64::consts::SQRT_2 / shortest;
    for (stated, times) in stated.iter().zip([0.7, 1.6, 4.5]) {
        assert!((stated / line / times - 1.0).abs() < 0.1, "{stated} {line}");
    }
}

/// A square on the floor, with the horizon a fifth of the way down the picture, and an
/// object at these heights in the picture.
fn on_floor(heights: &[f64]) -> Project {
    let floor = |x: f64, far: f64| Point::new(640.0 + 900.0 * x / far, 144.0 + 600.0 / far);
    let corners = [(-1.0, 2.0), (1.0, 2.0), (1.0, 4.0), (-1.0, 4.0)];
    let scale = Scale::Rectangle {
        corners: corners.map(|(x, far)| floor(x, far)),
        width: 2.0,
        height: 2.0,
    };
    let mut project = project(Point::default(), scale);
    project.objects[0].marks.clear();
    for (frame, y) in heights.iter().enumerate() {
        let mark = Mark::by_hand(frame as f64 / 30.0, Point::new(640.0, *y), 9.0);
        project.put(0, frame, mark);
    }
    project
}

/// Behind the camera, sums still give a place, but a wrong one.
#[test]
fn what_is_past_the_horizon_has_no_place() {
    let project = on_floor(&[500.0, 400.0, 300.0, 100.0, 60.0]);
    let analysis = analyse(&project);
    assert_eq!(analysis.rows.len(), 3);
    let said = "2 points could not be placed on the axes";
    assert!(analysis.notes.iter().any(|note| note.contains(said)));
    let ruler = Ruler::new(&project).unwrap();
    assert_eq!(ruler.scale_error_at(Point::new(640.0, 100.0)), None);
}

/// If the corners were a hair out, the last place would be past the horizon.
#[test]
fn a_curve_through_a_place_that_could_be_anywhere_is_refused_with_the_reason() {
    let analysis = analyse(&on_floor(&[500.0, 450.0, 400.0, 350.0, 300.0, 144.013]));
    assert_eq!(analysis.rows.len(), 6);
    let why = analysis.fit(FALL).unwrap_err();
    assert_eq!(why, FitError::Unplaced);
    assert!(
        why.to_string()
            .contains("too far from the marks or corners")
    );
}
