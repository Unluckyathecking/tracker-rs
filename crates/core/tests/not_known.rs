//! Nothing is known about the uncertainties of a fit that misses its points, so every number
//! from it has to say so, in every file.

use calamine::{Data, Reader, Xlsx};
use std::io::Cursor;
use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::export::{Graph, Origin, clipboard, csv, svg, xlsx};
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::table::{Decimal, Value};

const RATE: f64 = 60.0;
const NOT_KNOWN: &str = "uncertainty not known";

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

/// The page with the graph: what is in each cell of the rows about the fit.
fn values_in(workbook: Vec<u8>) -> Vec<Vec<Data>> {
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(workbook)).unwrap();
    let page = book.worksheet_range("Graph").unwrap();
    let mut rows = page.rows().map(<[Data]>::to_vec);
    let heading =
        rows.find(|row| matches!(row.get(1), Some(Data::String(name)) if name == "value"));
    let mut found = vec![heading.unwrap()];
    found.extend(rows.take_while(|row| !row[0].to_string().is_empty()));
    found
}

#[test]
fn a_fit_that_misses_gives_no_plain_uncertainty_in_any_file() {
    let analysis = falling(9.81, 38, 0.0);
    for (model, misses) in [(Model::Line, true), (Model::Parabola, false)] {
        let choice = along_y(model);
        let fit = analysis.fit(choice).unwrap();
        assert_eq!(fit.doubts.contains(&Doubt::Misses), misses, "{model:?}");
        let (graph, _) = Graph::of_fit(&analysis, choice, Decimal::Point).unwrap();
        let table = analysis.table_with_fit(choice, &fit);
        let values = &graph.best_fit.as_ref().unwrap().values;
        assert_eq!(values.len(), fit.parameters.len());

        let drawing = svg(&table, &graph, Decimal::Point).unwrap();
        for found in values {
            let start = format!(">{}", found.symbol.replace('0', "₀"));
            let line = drawing
                .lines()
                .find(|line| line.contains(&start) && line.contains(" = "));
            let line = line.unwrap_or_else(|| panic!("no {start} in {drawing}"));
            assert_eq!(line.contains(NOT_KNOWN), misses, "{line}");
            assert_eq!(line.contains('±'), !misses, "{line}");
        }
        // What no uncertainty covers is still said.
        assert!(drawing.contains("The uncertainty does not cover"));

        let cells = values_in(xlsx(&table, &Origin::default(), Some(&graph)).unwrap());
        assert_eq!(cells[0][2].to_string(), "± (95 %)");
        assert_eq!(cells.len(), 1 + fit.parameters.len());
        for (row, found) in cells[1..].iter().zip(&fit.parameters) {
            assert_eq!(row[1], Data::Float(found.value));
            match &row[2] {
                Data::Float(half) => {
                    assert!(!misses && (half - 1.96 * found.sigma).abs() < 1e-12);
                }
                other => assert!(misses && *other == "not known", "{row:?}"),
            }
        }

        // These hold only the points, whose uncertainties do not come from the fit.
        for text in [
            csv(&table, Decimal::Point),
            clipboard(&table, Decimal::Point),
        ] {
            assert!(text.contains("± y / m (95 %)") && !text.contains("not known,"));
        }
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
        assert_eq!(note.contains(" m off the curve"), !misses, "{note}");
        assert_eq!(
            note.contains(" m, uncertainty not known, off the curve"),
            misses,
            "{note}"
        );
        assert_eq!(note.contains('±'), !misses, "{note}");
    }
}

#[test]
fn no_uncertainty_is_said_to_be_too_small_once_a_curve_misses() {
    let all = [Doubt::TooShort, Doubt::Linked, Doubt::Misses];
    let said = |all: &[Doubt]| -> Vec<Doubt> {
        let worth = |doubt: &Doubt| doubt.is_worth_saying(all);
        all.iter().copied().filter(worth).collect()
    };
    assert_eq!(said(&all), [Doubt::Misses]);
    assert_eq!(said(&all[..2]), all[..2]);
    assert_eq!(all.map(Doubt::is_warning), [false, false, true]);
    // The wrong object matters more than the wrong curve, and takes nothing from it.
    let wrong = [Doubt::HardlyMoved, Doubt::Misses, Doubt::Linked];
    assert_eq!(said(&wrong), wrong[..2]);
    assert!(Doubt::HardlyMoved.is_warning());
    let slid = [Doubt::MayHaveSlid { from: 12 }, Doubt::Misses];
    assert_eq!(said(&slid), slid);
}

/// Whatever is worked out from a fit goes the same way, such as g from its curve.
#[test]
fn only_a_fit_that_misses_gives_no_uncertainties() {
    let fit = |doubts: Vec<Doubt>| Fit {
        model: Model::Line,
        start: 0.0,
        parameters: vec![],
        rms: 0.0,
        offsets: vec![],
        doubts,
    };
    let g = Measured::new(9.81, 0.05);
    for (doubts, misses) in [
        (vec![], false),
        (vec![Doubt::TooShort], false),
        (vec![Doubt::Linked], false),
        // Something at rest has a speed of nothing, as well known as any other.
        (vec![Doubt::HardlyMoved], false),
        (vec![Doubt::MayHaveSlid { from: 12 }], false),
        (vec![Doubt::Misses], true),
        (vec![Doubt::TooShort, Doubt::Misses], true),
    ] {
        let found = fit(doubts).value(g).unwrap();
        assert_eq!(found.is_not_known(), misses);
        let half = Value::measured(g).unwrap().half();
        assert_eq!(found.value(), g.value);
        assert_eq!(found.half(), half.filter(|_| !misses));
        let shown = found.with_unit(Decimal::Point, "m/s^2");
        let expected = match misses {
            true => "9.81 m/s^2, uncertainty not known",
            false => "9.810 ± 0.098 m/s^2",
        };
        assert_eq!(shown, expected);
    }
}
