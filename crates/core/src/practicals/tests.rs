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
    free_fall::PRACTICAL.work_out(&analysis, choice, &fit, None, &project.calibration)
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

/// The bend along an axis that leans is smaller, which looks like a smaller g.
#[test]
fn turned_axes_are_spoken_of_and_no_reason_to_differ() {
    let found = |turned| work_out(&fallen("m", 4.0, turned), Model::Parabola, Axis::Y).unwrap();
    let leaning = found(0.2);
    let said = &leaning.remarks;
    assert!(said[0].contains("up to 2 % too small"), "{said:?}");
    assert!(said[1].starts_with("The axes are turned by 11°"));
    let right = leaning.value * (1.0 + leaning.short);
    assert!((right - 9.81).abs() < 1e-3, "{leaning:?}");
    let verdict = |found: &Found| compare(found.measured(), found.limit(), 9.81);
    assert_eq!(verdict(&leaning), Verdict::CannotTell);
    // Nobody can say what axes that lie nearly flat are for.
    let flat = found(1.5);
    assert!(flat.is_unsure && flat.short == 0.0, "{flat:?}");
    // A whole turn is none.
    let whole = found(TAU);
    assert_eq!(whole.remarks, [""; 0]);
    assert_eq!(verdict(&whole), Verdict::Agrees);
}

/// A weight that swings across and dies away, worked out without any error.
fn fades(period: f64, tau: f64) -> Fit {
    let number = |name: &str| match name {
        "T" => period,
        "tau" => tau,
        _ => 1.0,
    };
    let numbers = Model::DampedSine.parameters().iter();
    Fit {
        model: Model::DampedSine,
        start: 0.0,
        parameters: numbers
            .map(|(name, _, _)| Measured::new(number(name), 0.0))
            .collect(),
        rms: 0.0,
        offsets: Vec::new(),
        doubts: Vec::new(),
    }
}

/// The square of the turning rate without fading is larger by one over the square of τ.
#[test]
fn what_dies_away_fast_swings_more_slowly_by_the_known_amount() {
    assert!((fading(&fades(1.0, 1.0)) - 0.025_330).abs() < 1e-6);
    assert!((fading(&fades(2.0, 1.0)) - 0.101_321).abs() < 1e-6);
    assert!(fading(&fades(1.0, 100.0)) < 1e-5);
    let sine = Fit {
        model: Model::Sine,
        ..fades(1.0, 1.0)
    };
    assert_eq!(fading(&sine), 0.0);
}

/// How far g is out is then not known, so nothing is said of a value from a book.
#[test]
fn a_swing_of_unknown_width_can_be_compared_with_nothing() {
    let fit = fades(1.0, 1.0);
    let seen = |reach| Seen {
        fit: &fit,
        typed: Some(0.5),
        reach,
        turned: 0.0,
        along_rectangle: false,
    };
    for reach in [None, Some(0.5), Some(0.8)] {
        let check = (pendulum::PRACTICAL.check)(&seen(reach));
        assert!(check.is_unsure && check.remarks.len() == 1, "{check:?}");
        assert!((check.short - 0.025_330).abs() < 1e-6, "{check:?}");
    }
    let check = (pendulum::PRACTICAL.check)(&seen(Some(0.05)));
    assert!(!check.is_unsure && check.remarks.is_empty(), "{check:?}");
}

/// Its axes may lie on a slope while their angle is 0.
#[test]
fn along_a_rectangle_g_needs_its_height_straight_up() {
    let mut project = fallen("m", 4.0, 0.0);
    let line = work_out(&project, Model::Parabola, Axis::Y).unwrap();
    let corners = [
        (100.0, 400.0),
        (400.0, 400.0),
        (400.0, 100.0),
        (100.0, 100.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    project.calibration = project
        .calibration
        .with_rectangle(corners, (3.0, 3.0))
        .unwrap()
        .calibration;
    let found = work_out(&project, Model::Parabola, Axis::Y).unwrap();
    assert!((found.value - 9.81).abs() < 1e-3, "{found:?}");
    assert!(found.remarks[0].contains("only if its height"), "{found:?}");
    // The clicks on the corners are in the ±, and clips share them.
    let from_corners = (found.own.powi(2) - line.own.powi(2)).sqrt() / found.value;
    assert!((0.002..0.01).contains(&from_corners), "{found:?} {line:?}");
    assert_eq!(found.shared, None);
}

/// Such marks correct the lens, and no one fraction tells what that leaves wrong. Clips
/// share it, so more of them would make the ± look smaller than it is.
#[test]
fn what_marks_along_a_ruler_leave_wrong_is_not_told_apart_in_a_period_either() {
    let project = fallen("m", 4.0, 0.0);
    let mut analysis = project.analyse(&project.objects[0]).unwrap();
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::DampedSine,
        between: None,
    };
    let mut fit = fades(1.0, 1.0);
    fit.parameters = fit
        .parameters
        .iter()
        .map(|p| Measured::new(p.value, 0.01))
        .collect();
    let mass = Some(Measured::new(0.2, 0.01));
    let found = |analysis: &Analysis| {
        let found = spring::PRACTICAL.work_out(analysis, choice, &fit, mass, &project.calibration);
        found.unwrap()
    };
    let line = found(&analysis);
    assert!(
        line.shared
            .is_some_and(|shared| (shared - 0.05).abs() < 1e-3)
    );
    analysis.scale_error = f64::INFINITY;
    let marks = found(&analysis);
    assert_eq!(marks.shared, None);
    // The ± of the mass is not lost with it.
    let (line, marks) = (line.measured().sigma, marks.measured().sigma);
    assert!((marks / line - 1.0).abs() < 1e-9);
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
        assert_eq!(
            compare(result, Some(short), known),
            verdict,
            "{known}, {short}"
        );
    }
    for known in [9.0, 9.7, 11.0] {
        assert_eq!(compare(result, None, known), Verdict::CannotTell);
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
