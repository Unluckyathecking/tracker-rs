//! A fit that misses its points has uncertainties that are too small, so every number from
//! it has to say so.

use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::table::{Decimal, Value};

const RATE: f64 = 60.0;

/// A ball that speeds up downwards by `pull` metres a second each second, 200 pixels to a
/// metre. It is followed from one click, and from `again` on from a second one that was
/// `off` pixels too low. Tracking scatters by a twentieth of a pixel.
fn falling(pull: f64, again: usize, off: f64) -> Analysis {
    let mut project = Project::new(Clip {
        name: "drop.mp4".into(),
        width: 480,
        height: 640,
        frames: 38,
        rate: RATE,
    });
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(200.0, 0.0),
        length: 1.0,
    });
    project.calibration.unit = "m".into();
    project.objects.push(TrackedObject::new("Ball"));
    let mut noise = Noise::new(41);
    for frame in 0..38 {
        let t = frame as f64 / RATE;
        let run = u32::from(frame >= again);
        let is_click = frame == 0 || frame == again;
        let scatter = if is_click { 0.0 } else { 0.05 };
        let down = 100.0 * pull * t * t + off * f64::from(run) + scatter * noise.gaussian();
        let mark = Mark {
            cov: Cov2::round(scatter),
            run: Some(run),
            ..Mark::by_hand(t, Point::new(100.0, 20.0 + down), 8.0)
        };
        project.put(0, frame, mark);
    }
    project.analyse(&project.objects[0]).unwrap()
}

fn along_y(model: Model) -> FitChoice {
    FitChoice {
        axis: Axis::Y,
        model,
        between: None,
    }
}

#[test]
fn a_run_off_a_curve_that_misses_is_off_by_an_uncertain_distance_too() {
    // Down a gentle ramp, where a line misses by little next to the wrong click.
    let analysis = falling(1.0, 20, 150.0);
    for (model, misses) in [(Model::Line, true), (Model::Parabola, false)] {
        let (fit, notes) = analysis.fit_with_notes(along_y(model)).unwrap();
        assert_eq!(fit.doubts.contains(&Doubt::Misses), misses, "{model:?}");
        let [note] = &notes[..] else {
            panic!("{notes:?}");
        };
        assert!(note.contains(" m off the curve") || note.contains(" m, off the curve"));
        assert_eq!(note.contains(" m, uncertainty at least "), misses, "{note}");
        assert_eq!(note.contains('±'), !misses, "{note}");
    }
}

#[test]
fn only_too_few_points_goes_without_saying_once_a_curve_misses() {
    let all = [Doubt::TooShort, Doubt::Linked, Doubt::Misses];
    let said = |all: &[Doubt]| -> Vec<Doubt> {
        let worth = |doubt: &Doubt| doubt.is_worth_saying(all);
        all.iter().copied().filter(worth).collect()
    };
    assert_eq!(said(&all), [Doubt::Linked, Doubt::Misses]);
    assert_eq!(said(&all[..2]), all[..2]);
    assert_eq!(all.map(Doubt::is_warning), [false, false, true]);
}

/// Whatever is worked out from a fit goes the same way, such as g from its curve.
#[test]
fn only_a_fit_that_misses_gives_lower_limits() {
    let fit = |doubts: Vec<Doubt>| Fit {
        model: Model::Line,
        start: 0.0,
        parameters: vec![],
        rms: 0.0,
        offsets: vec![],
        doubts,
    };
    let g = Measured::new(9.81, 0.05);
    for (doubts, is_limit) in [
        (vec![], false),
        (vec![Doubt::TooShort], false),
        (vec![Doubt::Linked], false),
        (vec![Doubt::Misses], true),
        (vec![Doubt::TooShort, Doubt::Misses], true),
    ] {
        let found = fit(doubts).value(g).unwrap();
        assert_eq!(found.is_at_least(), is_limit);
        let plain = Value::measured(g).unwrap();
        assert_eq!((found.value(), found.half()), (plain.value(), plain.half()));
        let shown = found.with_unit(Decimal::Point, "m/s^2");
        let expected = match is_limit {
            true => "9.810 m/s^2, uncertainty at least 0.098 m/s^2",
            false => "9.810 ± 0.098 m/s^2",
        };
        assert_eq!(shown, expected);
    }
}
