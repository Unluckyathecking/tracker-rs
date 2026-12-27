//! A lens that bends the picture, corrected with points along a straight edge.

use serde_json::{Value, json};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::{Calibration, Mapping, Scale};
use tracker_core::fit::Model;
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
const BULGE: f64 = -0.12;
/// Pixels to a metre in the middle of the picture.
const METRE: f64 = 300.0;

fn click_error() -> f64 {
    Calibration::pixels(PICTURE.0, PICTURE.1).click_error()
}

/// Metres from the middle of the picture, as such a lens shows them.
fn lens() -> impl Fn(f64, f64) -> Point {
    let mut flat = Project::new(clip());
    flat.calibration.lens.bulge = BULGE;
    flat.calibration.origin = Some(flat.calibration.lens.centre);
    let mapping: Mapping = flat.mapping().unwrap();
    move |x, y| mapping.to_pixel(Point::new(METRE * x, METRE * y))
}

fn clip() -> Clip {
    Clip {
        name: "a.mp4".into(),
        width: PICTURE.0,
        height: PICTURE.1,
        frames: 31,
        rate: 30.0,
    }
}

/// A ball that falls 1.8 m in a second beside a metre rule, seen perfectly. The rule is
/// clicked with this much scatter, and so is an edge along the ceiling, if there is one.
fn project(x: f64, has_edge: bool, mut slip: impl FnMut() -> Point) -> Project {
    let see = lens();
    let mut project = Project::new(clip());
    project.calibration.scale = Some(Scale::Line {
        a: see(-0.5, 0.0) + slip(),
        b: see(0.5, 0.0) + slip(),
        length: 1.0,
    });
    if has_edge {
        let edge: Vec<Point> = (-4..=4)
            .map(|k| see(0.45 * f64::from(k), 1.0) + slip())
            .collect();
        let found = project.calibration.with_straight_edge(&edge).unwrap();
        project.calibration = found.calibration;
    }
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..31 {
        let time = f64::from(frame) / 30.0;
        let mark = Mark::by_hand(time, see(x, 0.9 - 1.8 * time * time), 9.0);
        project.put(0, frame as usize, mark);
    }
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
    Measured::new(
        all.value,
        (all.sigma.powi(2) - clicks[0] - clicks[1]).sqrt(),
    )
}

#[test]
fn a_perfect_edge_gives_the_real_motion_and_none_gives_a_wrong_one() {
    let with = fallen(&analyse(&project(1.6, true, Point::default)));
    assert!((with.value + 1.8).abs() < 1e-3, "{}", with.value);
    let without = fallen(&analyse(&project(1.6, false, Point::default)));
    let off = (without.value + 1.8).abs();
    assert!(off > 0.05 && off > 4.0 * without.sigma, "{without:?}");
}

/// The rule and the edge are clicked again in each run.
#[test]
fn the_uncertainty_holds_the_truth() {
    const RUNS: u32 = 300;
    let mut rng = Noise::new(41);
    let (mut inside, mut square) = ([0u32; 2], 0.0);
    for _ in 0..RUNS {
        let slip = || Point::new(rng.gaussian(), rng.gaussian()) * click_error();
        let analysis = analyse(&project(1.6, true, slip));
        let rate = analysis.fit(FALL).unwrap().parameters[2];
        let fallen = fallen(&analysis);
        for (k, (found, truth)) in [(rate, -3.6), (fallen, -1.8)].into_iter().enumerate() {
            inside[k] += u32::from((found.value - truth).abs() < 1.96 * found.sigma);
        }
        square += ((fallen.value + 1.8) / fallen.sigma).powi(2) / f64::from(RUNS);
    }
    assert!(inside.iter().all(|n| *n > RUNS * 92 / 100), "{inside:?}");
    // Nor may it be much larger than the real error.
    assert!((square.sqrt() - 1.0).abs() < 0.15, "{square}");
}

#[test]
fn the_points_on_the_edge_add_to_the_error_of_a_length() {
    let edged = project(1.6, true, Point::default);
    let ends = {
        // The same lens, taken as exact.
        let mut sure = edged.clone();
        sure.calibration.edge.clear();
        sure
    };
    let see = lens();
    let error = |project: &Project, x, y| {
        let ruler = Ruler::new(project).unwrap();
        ruler.scale_error_at(see(x, y)).unwrap()
    };
    // Near a corner of the picture, and beside the rule.
    let (far, near) = ([1.8, 1.0], [0.3, 0.0]);
    assert!(error(&edged, far[0], far[1]) > 1.2 * error(&ends, far[0], far[1]));
    assert!(error(&edged, near[0], near[1]) < 1.1 * error(&ends, near[0], near[1]));

    let analysis = analyse(&edged);
    assert_eq!(analysis.scale_error, f64::INFINITY);
    let about = analysis.about_uncertainties();
    let placing = "the error of placing the scale and the points on the straight edge";
    assert!(about.contains(placing), "{about}");
    let left = "a lens that one straight edge cannot correct";
    assert!(analysis.not_covered.contains(left));
}

/// Without a scale lengths are in pixels, and the edge changes them all the same.
#[test]
fn an_edge_counts_without_a_scale() {
    let mut project = project(1.6, true, Point::default);
    project.calibration.scale = None;
    let fallen = fallen(&analyse(&project));
    assert!((fallen.value + 1.8 * METRE).abs() < 0.3, "{}", fallen.value);
    assert!(fallen.sigma > 0.5, "{}", fallen.sigma);
}

#[test]
fn an_edge_is_saved_and_an_older_project_has_none() {
    let project = project(1.6, true, Point::default);
    let bytes = project.to_bytes().unwrap();
    assert_eq!(Project::from_bytes(&bytes).unwrap(), project);
    let read = |change: &dyn Fn(&mut Value)| {
        let mut saved: Value = serde_json::from_slice(&bytes).unwrap();
        change(&mut saved["calibration"]);
        Project::from_bytes(saved.to_string().as_bytes())
    };
    // As it was before edges were kept. The lens still counts.
    let old = read(&|c| {
        c.as_object_mut().unwrap().remove("edge").unwrap();
    });
    let old = old.unwrap().calibration;
    assert!(old.edge.is_empty() && old.lens == project.calibration.lens);
    // Uncertainties would be of something else than what is in use.
    assert!(read(&|c| c["lens"]["bulge"] = json!(0.1)).is_err());
    assert!(read(&|c| c["edge"][0]["x"] = json!(1e300)).is_err());
    let marks = json!([{"x": 640.0, "y": 360.0}]);
    assert!(read(&|c| c["marks_between"] = marks.clone()).is_err());
    let nobody = vec![json!({"x": 1.0, "y": 1.0}); 100_000];
    assert!(read(&|c| c["edge"] = json!(nobody)).is_err());
}

/// Three points always fit some bulge, so nothing could tell that one of them is wrong.
#[test]
fn a_bad_click_along_a_straight_edge_does_not_pass_for_a_lens() {
    let bare = Calibration::pixels(PICTURE.0, PICTURE.1);
    let along = |x: f64, off: f64| Point::new(x, 60.0 + off);
    let three = [along(100.0, 0.0), along(640.0, 20.0), along(1180.0, 0.0)];
    assert!(bare.with_straight_edge(&three).is_none());
    for wrong in 1..3 {
        let four = [0, 1, 2, 3].map(|k| {
            let off = if k == wrong { 20.0 } else { 0.0 };
            along(100.0 + 360.0 * k as f64, off)
        });
        let found = bare.with_straight_edge(&four).unwrap().calibration;
        let told = found.about_edge().unwrap();
        assert!(told.contains("do not lie on it"), "{told}");
    }
}
