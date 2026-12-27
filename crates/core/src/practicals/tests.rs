//! What has to be true of every practical in the list, and the sums they share.

use super::*;
use crate::analysis::Row;
use crate::geom::Point;
use crate::project::{Clip, Mark, Project, TrackedObject};
use std::collections::BTreeSet;

#[test]
fn every_practical_can_be_worked_out_and_told_apart() {
    let keys: BTreeSet<_> = ALL.iter().map(|practical| practical.key).collect();
    let names: BTreeSet<_> = ALL.iter().map(|practical| practical.name).collect();
    assert_eq!((keys.len(), names.len()), (ALL.len(), ALL.len()));
    for practical in ALL {
        let name = practical.name;
        assert!(!practical.curves.is_empty(), "{name}");
        for curve in practical.curves {
            let mut numbers = curve.parameters().iter();
            assert!(numbers.any(|number| number.0 == practical.reads), "{name}");
        }
        let symbol = practical.typed.map(|typed| typed.symbol);
        let names = [practical.reads, symbol.unwrap_or("typed")];
        let formula = Expr::parse(practical.formula, &names).unwrap();
        assert!(formula.uses(0), "{name}");
        assert_eq!(formula.uses(1), symbol.is_some(), "{name}");
        assert!(practical.equation.starts_with(practical.symbol), "{name}");
        assert!(practical.example.parse::<f64>().is_ok(), "{name}");
        let steps = [practical.object, practical.part, practical.curve];
        let said = steps.into_iter().chain(practical.length);
        let said = said.chain([practical.about, practical.how]);
        let said = said.chain(practical.typed.map(|typed| typed.how));
        for text in said.chain(practical.film.iter().chain(FILM).copied()) {
            assert!(
                text.ends_with('.') && !text.contains("  "),
                "{name}: {text}"
            );
        }
        assert_eq!(find(practical.key).map(|found| found.name), Some(name));
    }
    assert!(find("a newer one").is_none());
}

/// A ball that falls with 9.81, placed by hand without any error, 100 pixels to a metre.
fn fallen(unit: &str, length: f64, turned: f64) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 30,
        rate: 30.0,
    });
    let mut ball = TrackedObject::new("Ball");
    for frame in 0..25 {
        let time = frame as f64 / 30.0;
        let at = Point::new(300.0, 50.0 + 100.0 * 9.81 * time * time / 2.0);
        ball.marks.insert(frame, Mark::by_hand(time, at, 9.0));
    }
    project.objects.push(ball);
    project.calibration.scale = Some(crate::calibration::Scale::Line {
        a: Point::new(20.0, 20.0),
        b: Point::new(20.0, 420.0),
        length,
    });
    project.calibration.unit = unit.into();
    project.calibration.angle = turned;
    project
}

fn work_out(project: &Project, model: Model, axis: Axis) -> Result<Found, String> {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let choice = FitChoice {
        axis,
        model,
        between: None,
    };
    let fit = analysis.fit(choice).unwrap();
    let turned = project.calibration.angle;
    free_fall::PRACTICAL.work_out(&analysis, choice, &fit, None, turned)
}

#[test]
fn the_unit_of_the_known_length_does_not_change_the_result() {
    for (unit, length) in [("m", 4.0), ("cm", 400.0), ("mm", 4000.0)] {
        let found = work_out(&fallen(unit, length, 0.0), Model::Parabola, Axis::Y).unwrap();
        assert!((found.value - 9.81).abs() < 1e-3, "{unit}: {found:?}");
        assert!(found.shared.unwrap() > 0.0);
        assert_eq!(found.remarks, [""; 0]);
    }
    // Other units come only from other programs' projects.
    let why = work_out(&fallen("ft", 13.1, 0.0), Model::Parabola, Axis::Y);
    assert!(why.unwrap_err().contains("in m, cm or mm"));
}

#[test]
fn the_wrong_curve_and_a_fall_upwards_give_no_result() {
    let why = work_out(&fallen("m", 4.0, 0.0), Model::Line, Axis::Y).unwrap_err();
    assert!(why.contains("the right curve"), "{why}");
    let why = work_out(&fallen("m", 4.0, 3.1), Model::Parabola, Axis::Y).unwrap_err();
    assert!(why.contains("the wrong way round"), "{why}");
}

#[test]
fn turned_axes_are_spoken_of() {
    let found = work_out(&fallen("m", 4.0, 0.2), Model::Parabola, Axis::Y).unwrap();
    assert!(found.remarks[0].starts_with("The axes are turned by 11°"));
    // A whole turn is none.
    let found = work_out(&fallen("m", 4.0, TAU), Model::Parabola, Axis::Y).unwrap();
    assert_eq!(found.remarks, [""; 0]);
}

/// The error of the line is in the result once, however it is split up.
#[test]
fn both_parts_of_the_uncertainty_make_up_that_of_the_curve() {
    let project = fallen("m", 4.0, 0.0);
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    let curve = analysis.fit(choice).unwrap().parameters[2];
    let found = work_out(&project, Model::Parabola, Axis::Y).unwrap();
    assert!((found.measured().sigma / curve.sigma - 1.0).abs() < 1e-9);
    let shared = found.shared.unwrap();
    assert!((shared / analysis.scale_error - 1.0).abs() < 1e-9);
}

#[test]
fn agrees_is_said_only_within_the_uncertainty() {
    let result = Measured::new(9.7, 0.1 / HALF);
    for (known, short, verdict) in [
        (9.79, 0.0, Verdict::Agrees),
        (9.61, 0.0, Verdict::Agrees),
        (9.81, 0.0, Verdict::Differs),
        (9.59, 0.0, Verdict::Differs),
        // What the formula leaves out could have made it agree, or not.
        (9.81, 0.02, Verdict::CannotTell),
        (9.79, 0.02, Verdict::CannotTell),
        (9.81, 0.05, Verdict::CannotTell),
        (9.78, 0.005, Verdict::Agrees),
        (10.2, 0.02, Verdict::Differs),
    ] {
        assert_eq!(compare(result, short, known), verdict, "{known}, {short}");
    }
}

#[test]
fn the_reach_is_that_of_the_part_with_the_curve() {
    let project = fallen("m", 4.0, 0.0);
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let height = |row: &Row| row.state.position.y.value;
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: Some((0.0, 10.0 / 30.0)),
    };
    let half = (height(&analysis.rows[0]) - height(&analysis.rows[10])) / 2.0;
    assert!((reach(&analysis, choice).unwrap() - half).abs() < 1e-12);
}
