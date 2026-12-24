//! What is left over after a fit, for points whose distance from the curve is known.

use tracker_core::analysis::{Analysis, LeftOver};
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};

const RATE: f64 = 30.0;
const SIGMA: f64 = 0.05;
const LINE: FitChoice = FitChoice {
    axis: Axis::X,
    model: Model::Line,
    between: None,
};

/// Off a line by as much on each side, and by as much early as late, so that the best
/// line does not move.
const OFF: [f64; 4] = [0.1, -0.1, -0.1, 0.1];

fn tracked(frame: usize, x: f64, run: u32) -> (usize, Mark) {
    let mark = Mark {
        cov: Cov2::round(SIGMA),
        run: Some(run),
        ..Mark::by_hand(frame as f64 / RATE, Point::new(x, 100.0), 9.0)
    };
    (frame, mark)
}

/// 10 pixels further right in each frame, and off by the pattern and `shift`.
fn on_a_line(frame: usize, shift: f64, run: u32) -> (usize, Mark) {
    tracked(frame, 10.0 * frame as f64 + OFF[frame % 4] + shift, run)
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: RATE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn left_over(analysis: &Analysis, choice: FitChoice) -> Vec<LeftOver> {
    analysis.left_over(choice, &analysis.fit(choice).unwrap())
}

#[test]
fn each_point_is_as_far_off_as_it_was_put() {
    let first = (0..8).map(|k| on_a_line(k, 0.0, 0));
    // Clicked again, 2 pixels from the same place on the object.
    let second = (8..12).map(|k| on_a_line(k, 2.0, 1));
    // By itself, it would be on the curve wherever it was.
    let alone = [(
        20,
        Mark::by_hand(20.0 / RATE, Point::new(230.0, 100.0), 9.0),
    )];
    let analysis = analyse(&project(first.chain(second).chain(alone)));
    let found = left_over(&analysis, LINE);
    let frames: Vec<usize> = found.iter().map(|point| point.frame).collect();
    assert_eq!(frames, (0..12).collect::<Vec<_>>());
    for point in found {
        let off = OFF[point.frame % 4];
        assert!((point.distance.value - off).abs() < 1e-6, "{point:?}");
        // As the fit weighs it: the tracker's own claim, widened to match the scatter.
        let mut rows = analysis.rows.iter();
        let row = rows.find(|row| row.frame == point.frame).unwrap();
        assert_eq!(point.distance.sigma, row.state.position.x.sigma);
        assert!(point.distance.sigma > SIGMA, "{point:?}");
        assert!((point.time - point.frame as f64 / RATE).abs() < 1e-12);
    }
}

/// Speeding up, with a line fitted: above it at both ends and below it in between.
#[test]
fn a_curve_of_the_wrong_shape_leaves_a_pattern() {
    let speeding = |k: usize| tracked(k, 0.05 * (k * k) as f64, 0);
    let analysis = analyse(&project((0..21).map(speeding)));
    let found = left_over(&analysis, LINE);
    let signs: Vec<f64> = found.iter().map(|p| p.distance.value.signum()).collect();
    let changes = signs.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert_eq!(
        (signs[0], signs[10], signs[20], changes),
        (1.0, -1.0, 1.0, 2)
    );
    // The least squares line leaves 0.05 (k - 10)² less its mean.
    let mean = (0..21)
        .map(|k| 0.05 * (k as f64 - 10.0).powi(2))
        .sum::<f64>()
        / 21.0;
    for (k, point) in found.iter().enumerate() {
        let expected = 0.05 * (k as f64 - 10.0).powi(2) - mean;
        assert!((point.distance.value - expected).abs() < 1e-6, "{point:?}");
    }
}

#[test]
fn the_table_has_it_for_the_points_that_were_fitted() {
    let mut project = project((0..16).map(|k| on_a_line(k, 0.0, 0)));
    project.objects[0].left_out = [5].into();
    let analysis = analyse(&project);
    let choice = FitChoice {
        between: Some((2.0 / RATE, 12.0 / RATE)),
        ..LINE
    };
    let mut fit = analysis.fit(choice).unwrap();
    fit.doubts = vec![Doubt::TooShort];
    let (table, plain) = (analysis.table_with_fit(choice, &fit), analysis.table());
    assert_eq!(table.doubts(), [Doubt::TooShort]);
    assert_eq!(plain.doubts(), []);
    let last = plain.columns().len();
    assert_eq!(table.columns()[..last], *plain.columns());
    let column = table.column(last).unwrap();
    assert_eq!(column.heading(), "Distance in x from the line / px");
    let known = analysis.left_over(choice, &fit);
    assert_eq!(known.len(), 10);
    for frame in 0..16 {
        let expected = known.iter().find(|point| point.frame == frame);
        let shown = column.value(frame);
        assert_eq!(
            shown.map(|v| v.value()),
            expected.map(|p| p.distance.value),
            "{frame}"
        );
        let half = shown.and_then(|v| v.half());
        assert_eq!(half.is_some(), (2..=12).contains(&frame) && frame != 5);
    }
}
