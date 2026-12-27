//! Which points and numbers are on show, without a window.

use super::model::Point;
use super::*;
use crate::model::testing::{opened, tracked};
use crate::model::{Estimated, Estimates, unit_of_powers};
use tracker_core::analysis::Quantity;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Measured, Point as Place};
use tracker_core::project::{Bounce, TrackedObject};
use tracker_core::table::{Column, Value};

/// A throw at 100 pixels to the metre, with a frame left out, one to check and one missing.
fn throw() -> Session {
    let mut opened = opened();
    let (a, b) = (Place::new(50.0, 100.0), Place::new(50.0, 200.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    opened.project.calibration.unit = "m".into();
    let mut object = TrackedObject::new("Ball");
    let marks = (0..30).filter(|frame| *frame != 9);
    object.marks.extend(marks.map(|k| (k, tracked(k, 0, 0))));
    object.left_out.insert(2);
    object.to_check.insert(6);
    opened.project.objects.push(object);
    Session::new(opened)
}

/// One number for each row that is used.
fn column(session: &Session, name: &str, of: impl Fn(f64) -> Option<Value>) -> Column {
    let rows = session.analysis().rows.iter();
    Column::numbers(name, "", "J", rows.map(|row| of(row.state.time)))
}

fn choose(up: &str, across: &str, line: bool) -> Saved {
    Saved {
        across: Some(across.into()),
        up: Some(up.into()),
        line,
    }
}

fn view(session: &Session, saved: &Saved) -> View {
    let shown = Kept::default().show(session, saved);
    shown.graph.clone().unwrap()
}

fn frames(view: &View) -> Vec<usize> {
    view.points.iter().map(|point| point.dot.frame).collect()
}

fn line(view: &View) -> &Line {
    view.line.as_ref().unwrap().as_ref().unwrap()
}

#[test]
fn it_starts_with_the_path_and_leaves_out_what_is_left_out() {
    let session = throw();
    let view = view(&session, &Saved::default());
    assert_eq!(view.across.label(), "Position across, x (m)");
    assert_eq!(view.up.short_label(), "y (m)");
    let used = session.analysis().rows.iter().map(|row| row.frame);
    let used: Vec<usize> = used.collect();
    assert_eq!(frames(&view), used);
    assert!(!used.contains(&2) && !used.contains(&9));
    let to_check = view.points.iter().filter(|p| p.dot.to_check);
    assert_eq!(to_check.map(|p| p.dot.frame).collect::<Vec<_>>(), [6]);
    // As in the table, with the ± both ways.
    let table = session.table();
    let columns = [Quantity::X, Quantity::Y].map(|q| &table.columns()[q.column()]);
    for point in &view.points {
        let mut rows = 0..table.rows();
        let is_it = |row: &usize| {
            let frame = table.columns()[0].value(*row).unwrap();
            frame.value() as usize == point.dot.frame
        };
        let row = rows.find(is_it).unwrap();
        let [x, y] = columns.map(|column| column.value(row).unwrap());
        assert_eq!([point.dot.time, point.dot.value], [x.value(), y.value()]);
        assert_eq!(point.halves, [x.half(), y.half()]);
    }
    assert!(view.told(5).unwrap().contains("\u{a0}±\u{a0}"));
    assert_eq!(view.told(9), None);
    assert!(view.line.is_none());
}

#[test]
fn every_column_of_numbers_can_be_chosen_but_no_estimate() {
    let mut session = throw();
    let twice = column(&session, "Twice", |t| Value::new(2.0 * t, Some(0.1)));
    session.set_tool_columns(vec![twice.with_note("Twice: it is doubled.")]);
    let before = view(&session, &choose("Frame", "Time", false));
    let at = Measured::new(0.5, 0.1);
    session.set_estimates(vec![Estimates {
        points: vec![Estimated {
            frame: 9,
            video_time: 0.15,
            time: 0.15,
            x: at,
            y: at,
            is_guess: false,
        }],
        note: "Gaps: these are estimates.".into(),
    }]);
    let table = session.table();
    let estimates = table.columns().iter().filter(|c| c.is_estimate);
    let estimates: Vec<&str> = estimates.map(|c| c.name.as_str()).collect();
    assert!(!estimates.is_empty());

    let shown = Kept::default().show(&session, &Saved::default());
    for name in &shown.choices {
        assert!(!estimates.contains(&name.as_str()), "{name}");
        for other in &shown.choices {
            let view = view(&session, &choose(name, other, true));
            assert!(!frames(&view).contains(&9), "{name} against {other}");
            // One is only for places that were clicked.
            let is_empty = [name, other].contains(&&"Own click error assumed".to_string());
            assert_eq!(view.points.is_empty(), is_empty, "{name} against {other}");
        }
    }
    for name in ["Frame", "Time", "Speed", "Acceleration along y", "Twice"] {
        assert!(shown.choices.iter().any(|c| c == name), "{name}");
    }
    // The row of an estimate has a frame and a time too.
    let after = view(&session, &choose("Frame", "Time", false));
    assert_eq!(frames(&after), frames(&before));
    let of_tool = view(&session, &choose("Twice", "Time", false));
    assert_eq!(of_tool.notes, ["Twice: it is doubled."]);
    let why = Kept::default().show(&session, &choose(estimates[0], "Time", false));
    assert!(why.graph.is_err());
}

#[test]
fn the_line_has_the_gradient_that_the_throw_was_made_with() {
    let session = throw();
    let view = view(&session, &choose("Velocity along y", "Time", true));
    let line = line(&view);
    // 9.81 m s⁻² downwards.
    assert!(line.gradient.starts_with("−9.8"), "{}", line.gradient);
    assert!(line.gradient.contains(" ± ") && line.gradient.ends_with(" m s⁻²"));
    assert!(line.intercept.ends_with(" m s⁻¹"), "{}", line.intercept);
    let [from, to] = line.ends;
    let gradient = (to[1] - from[1]) / (to[0] - from[0]);
    assert!((gradient + 9.81).abs() < 0.05, "{gradient}");
    assert!(line.notes.iter().any(|(note, _)| note.contains("no ± for")));
    assert!(line.notes.iter().any(|(note, _)| note.contains("95 %")));
}

#[test]
fn a_curve_is_no_line_and_its_uncertainty_is_not_shown() {
    let view = view(&throw(), &choose("Position along y", "Time", true));
    let line = line(&view);
    for number in [&line.gradient, &line.intercept] {
        assert!(number.ends_with("uncertainty not known"), "{number}");
    }
    assert!(line.notes[0].1, "{:?}", line.notes);
    let explains = line.notes.iter().any(|(note, _)| note.contains("95 %"));
    assert!(!explains, "there is none to explain");
}

#[test]
fn a_line_with_uncertainties_that_mean_nothing_does_not_show_its_own() {
    let mut session = throw();
    let odd = column(&session, "Odd", |t| {
        let value = Value::new(3.0 * t + 0.01 * (99.0 * t).sin(), Some(0.02))?;
        Some(if t > 0.3 { value.not_known() } else { value })
    });
    session.set_tool_columns(vec![odd]);
    let view = view(&session, &choose("Odd", "Time", true));
    let line = line(&view);
    assert!(line.gradient.ends_with("uncertainty not known"));
    let bars = view.points.iter().filter(|p| p.halves[1].is_some());
    assert!((1..view.points.len()).contains(&bars.count()));
}

#[test]
fn very_small_and_large_numbers_have_short_ones_along_the_axis() {
    for (size, unit) in [
        (3e-7, "10⁻⁹ J"),
        (0.5, "J"),
        (4e7, "10⁶ J"),
        (2e-290, "10⁻²⁹¹ J"),
        (1e305, "10³⁰⁰ J"),
    ] {
        let mut session = throw();
        let tiny = column(&session, "Energy", |t| {
            Value::new(size * (1.0 + t), Some(0.01 * size))
        });
        session.set_tool_columns(vec![tiny]);
        for across in ["Time", "Energy"] {
            let view = view(&session, &choose("Energy", across, true));
            assert_eq!(view.up.label(), format!("Energy ({unit})"));
            let ends = view.line.iter().flatten().flat_map(|line| line.ends);
            let all = view
                .points
                .iter()
                .map(|p: &Point| [p.dot.time, p.dot.value]);
            for number in all.chain(ends).flatten() {
                assert!(number.is_finite() && number.abs() < 1e6, "{size}: {number}");
            }
        }
    }
}

#[test]
fn a_column_that_is_gone_is_told_and_the_others_can_be_chosen() {
    let session = throw();
    for name in ["Kinetic energy", "", "\u{202e}\0", &"ü".repeat(100_000)] {
        for saved in [choose(name, "Time", true), choose("Time", name, true)] {
            let shown = Kept::default().show(&session, &saved);
            let why = shown.graph.as_ref().unwrap_err();
            assert!(why.contains("no column") && why.chars().count() < 150);
            assert!(shown.choices.len() > 8);
        }
    }
}

#[test]
fn the_last_graph_is_kept_until_something_changes() {
    let mut session = throw();
    let mut kept = Kept::default();
    let first = kept.show(&session, &Saved::default());
    assert!(std::rc::Rc::ptr_eq(
        &first,
        &kept.show(&session, &Saved::default())
    ));
    let twice = column(&session, "Twice", |t| Value::new(2.0 * t, None));
    session.set_tool_columns(vec![twice]);
    assert!(kept.show(&session, &Saved::default()).choices.len() > first.choices.len());
    let saved = choose("Speed", "Twice", false);
    saved.save(&mut session).unwrap();
    assert_eq!(
        kept.show(&session, &saved)
            .graph
            .as_ref()
            .unwrap()
            .up
            .symbol,
        "speed"
    );
    session.undo();
    assert_eq!(Saved::of(&session), Ok(Saved::default()));
}

#[test]
fn the_unit_of_a_gradient_is_one_over_the_other() {
    for (up, across, unit) in [
        ("m s⁻¹", "s", "m s⁻²"),
        ("m", "m", ""),
        ("m s⁻¹", "m", "s⁻¹"),
        ("m", "", "m"),
        ("", "s", "s⁻¹"),
        ("J", "m² s⁻²", "J m⁻² s²"),
        ("s⁻¹", "s⁻¹", ""),
        ("°", "s", "° s⁻¹"),
        ("J/kg", "s", "(J/kg)/(s)"),
        ("", "J/kg", "1/(J/kg)"),
        ("m⁹⁹⁹⁹⁹⁹⁹⁹⁹⁹⁹", "s", "(m⁹⁹⁹⁹⁹⁹⁹⁹⁹⁹⁹)/(s)"),
    ] {
        assert_eq!(
            unit_of_powers(up, across, [1, -1]),
            unit,
            "{up} over {across}"
        );
    }
}

#[test]
fn a_line_across_a_marked_bounce_says_so() {
    let mut session = throw();
    let is_told = |session: &Session| {
        let view = view(
            session,
            &Saved {
                line: true,
                ..Saved::default()
            },
        );
        line(&view)
            .notes
            .iter()
            .any(|(note, _)| note.contains("A bounce is marked"))
    };
    assert!(!is_told(&session));
    session.mark_bounce(Bounce::after(15), None).unwrap();
    assert!(is_told(&session));
    session.undo();
    assert!(!is_told(&session));
}
