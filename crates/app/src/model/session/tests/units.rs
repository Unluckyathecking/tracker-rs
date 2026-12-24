//! The unit that the user types is the unit of every number.

use super::*;
use crate::model::testing::{RATE, opened};
use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::geom::Measured;
use tracker_core::project::Mark;

/// A metre as each unit has it, and how many there are in one.
pub(super) const METRE: [(&str, &str, f64); 3] = [
    ("1 m", "m", 1.0),
    ("100 cm", "cm", 100.0),
    ("1000 mm", "mm", 1000.0),
];

/// Metres right of and above the start, with a motion that suits the curve.
fn motion(model: Model, t: f64) -> Point {
    let up = match model {
        Model::Line => 0.4 + 1.2 * t,
        Model::Parabola => 5.0 * t - 0.5 * 9.81 * t * t,
        Model::Sine => 0.5 * (9.0 * t + 0.3).sin(),
        Model::DampedSine => 0.8 * (-1.2 * t).exp() * (12.0 * t).sin(),
        Model::Exponential => 1.5 * (1.0 - (-3.0 * t).exp()),
    };
    Point::new(1.5 * t, up)
}

/// Points put by hand on such a motion, a little off, with a metre of 100 pixels.
pub(super) fn moving(model: Model, metre: &str) -> Session {
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    for frame in 0..FRAMES {
        let n = frame as f64;
        let at = motion(model, n / RATE);
        let off = Point::new(0.3 * (2.3 * n).sin(), 0.3 * (3.7 * n).cos());
        let pixel = Point::new(100.0 + 100.0 * at.x, 300.0 - 100.0 * at.y) + off;
        let mark = Mark::by_hand(n / RATE, pixel, 12.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    let mut s = Session::new(opened);
    set_length(&mut s, metre);
    s.draw(Kind::Position, Way::Up);
    s.set_curve(Some(model));
    s
}

fn is_times(more: Measured, one: Measured, by: f64) -> bool {
    let near = |a: f64, b: f64| (a - b * by).abs() <= 1e-6 * (b * by).abs() + 1e-9 * by;
    near(more.value, one.value) && near(more.sigma, one.sigma)
}

/// Positions, velocities and accelerations.
fn numbers(analysis: &Analysis) -> Vec<Measured> {
    let vectors = analysis.rows.iter().flat_map(|row| {
        let state = row.state;
        [Some(state.position), state.velocity, state.acceleration]
    });
    vectors.flatten().flat_map(|v| [v.x, v.y]).collect()
}

/// The numbers grow as the unit shrinks. Anything in the way that means metres would
/// show here, whatever the curve.
#[test]
fn the_same_motion_is_the_same_in_every_unit() {
    for model in Model::ALL {
        let in_metres = moving(model, METRE[0].0);
        let fit = in_metres.fit().unwrap().1.as_ref().unwrap();
        for (typed, unit, by) in METRE {
            let s = moving(model, typed);
            assert_eq!(s.analysis().unit, unit, "{model:?}");
            let [one, more] = [&in_metres, &s].map(|s| numbers(s.analysis()));
            assert_eq!(one.len(), more.len());
            let same = one.iter().zip(&more).all(|(a, b)| is_times(*b, *a, by));
            assert!(same, "{model:?} in {unit}");
            assert_eq!(s.warnings().len(), in_metres.warnings().len());

            let more = s.fit().unwrap().1.as_ref().unwrap();
            let both = fit.parameters.iter().zip(&more.parameters);
            for ((a, b), (name, lengths, _)) in both.zip(model.parameters()) {
                let by = by.powi(*lengths);
                assert!(is_times(*b, *a, by), "{model:?} {name}: {a:?} {b:?} {unit}");
            }
        }
    }
}

#[test]
fn a_length_keeps_the_unit_it_was_typed_in() {
    for (text, unit, length) in [
        ("30 cm", "cm", 30.0),
        ("300mm", "mm", 300.0),
        ("0.3", "m", 0.3),
        ("8,2 cm", "cm", 8.2),
    ] {
        let mut s = session();
        set_length(&mut s, text);
        let calibration = &s.project().calibration;
        assert_eq!(calibration.unit, unit, "{text}");
        let is_kept = |scale| matches!(scale, Some(Scale::Line { length: l, .. }) if l == length);
        assert!(is_kept(calibration.scale), "{text}: {calibration:?}");
    }
}

#[test]
fn the_unit_is_on_the_graph_the_curve_and_the_table() {
    let mut s = moving(Model::Parabola, "100 cm");
    assert_eq!(s.graph().label, "Position up, y (cm)");
    s.draw(Kind::Velocity, Way::Up);
    assert_eq!(s.graph().label, "Velocity up, vy (cm s⁻¹)");
    s.draw(Kind::Acceleration, Way::Up);
    assert_eq!(s.graph().label, "Acceleration up, ay (cm s⁻²)");

    let fit = s.object().fit.unwrap();
    let curve = s.fit().unwrap().1.as_ref().unwrap();
    let told = crate::model::parameters(curve, fit.axis, &s.analysis().unit);
    for ((.., text), unit) in told.iter().zip([" cm", " cm s⁻¹", " cm s⁻²"]) {
        assert!(text.contains(" ± ") && text.ends_with(unit), "{text}");
    }
    let table = s.table_text();
    let heading = table.lines().next().unwrap();
    for wanted in ["y / cm", "cm s⁻¹", "cm s⁻²"] {
        assert!(heading.contains(wanted), "{wanted} in {heading}");
    }
    assert!(!heading.contains("/ m"), "{heading}");
}

/// The box says what will be used, whichever way the unit was given.
#[test]
fn the_box_and_its_menu_show_what_is_in_use() {
    let mut s = session();
    set_length(&mut s, "30 cm");
    assert_eq!(
        (s.length_text.as_str(), s.length_unit),
        ("30", Unit::Centimetres)
    );
    s.go_to(Step::Length);
    s.set_length();
    assert_eq!(s.unit(), Some(Unit::Centimetres));
    s.undo();
    s.undo();
    assert_eq!((s.unit(), s.step()), (None, Step::Length));
}

#[test]
fn another_unit_changes_the_numbers_and_not_the_lengths() {
    let mut s = moving(Model::Parabola, "1 m");
    let before = s.project().clone();
    let metres = numbers(s.analysis());
    s.change_unit(Unit::Millimetres);
    assert_eq!(s.graph().label, "Position up, y (mm)");
    let more = numbers(s.analysis());
    assert!(metres.iter().zip(&more).all(|(a, b)| is_times(*b, *a, 1e3)));
    assert_eq!(
        (s.length_text.as_str(), s.length_unit),
        ("1000", Unit::Millimetres)
    );

    // One step, which leaves the user where they were.
    assert_eq!(
        (s.step(), s.can_undo()),
        (Step::Graph, Some("unit of length"))
    );
    s.undo();
    assert_eq!((s.step(), s.project()), (Step::Graph, &before));
    assert_eq!((s.length_text.as_str(), s.length_unit), ("1", Unit::Metres));
    s.redo();
    s.change_unit(Unit::Metres);
    assert_eq!(s.project(), &before);
    s.change_unit(Unit::Metres);
    s.undo();
    assert_eq!(s.unit(), Some(Unit::Millimetres));
}

/// All that has a unit and numbers: the columns of the table to save, and the graphs and
/// curve of each object while it is chosen.
fn shown(s: &mut Session) -> Vec<(String, String, Vec<Measured>)> {
    let table = s.table_to_save();
    let columns = table.columns().iter().map(|column| {
        let cells = (0..column.len()).filter_map(|row| column.value(row));
        let cells = cells.map(|cell| Measured::new(cell.value(), cell.half().unwrap_or(0.0)));
        let name = column.label().to_owned();
        (name, column.unit.clone(), cells.collect())
    });
    let mut all: Vec<_> = columns.collect();
    for place in [0, 1] {
        s.choose_object(place);
        for kind in Kind::ALL {
            s.draw(kind, Way::Up);
            let graph = s.graph();
            let others = s.other_dots().into_iter().flat_map(|(_, dots)| dots);
            let dots = graph.dots.into_iter().chain(others);
            let dots = dots.map(|dot| Measured::new(dot.value, dot.sigma));
            all.push((format!("{kind:?} {place}"), graph.unit, dots.collect()));
        }
        let fit = s.fit().unwrap().1.as_ref().unwrap();
        let unit = s.analysis().unit.clone();
        all.push((format!("curve {place}"), unit, fit.parameters.to_vec()));
    }
    all
}

/// The unit belongs to the project, but each object has results of its own.
#[test]
fn another_unit_is_right_for_every_object() {
    let mut s = objects::two();
    s.draw(Kind::Position, Way::Up);
    for place in [0, 1] {
        s.choose_object(place);
        s.set_curve(Some(Model::Parabola));
    }
    let (project, text) = (s.project().clone(), s.table_text());
    let before = shown(&mut s);
    s.change_unit(Unit::Centimetres);
    let after = shown(&mut s);
    assert_eq!(before.len(), after.len());
    for ((name, unit, one), (_, new, more)) in before.iter().zip(&after) {
        let (wanted, by) = if unit.starts_with('m') {
            (format!("c{unit}"), 100.0)
        } else {
            (unit.clone(), 1.0)
        };
        assert_eq!((new, more.len()), (&wanted, one.len()), "{name}");
        let same = one.iter().zip(more).all(|(a, b)| is_times(*b, *a, by));
        assert!(same, "{name}: {one:?} {more:?}");
    }

    let centimetres = s.table_text();
    let heading = centimetres.lines().next().unwrap();
    for name in ["Object A", "Object B"] {
        assert!(heading.contains(&format!("y ({name}) / cm")), "{heading}");
    }
    assert!(!heading.contains("/ m"), "{heading}");
    assert_eq!(objects::reopened(&s).table_text(), centimetres);
    s.undo();
    assert_eq!((s.project(), s.table_text()), (&project, text));
    s.redo();
    assert_eq!(s.table_text(), centimetres);
}

#[test]
fn the_unit_of_a_rectangle_can_be_changed_too() {
    let mut opened = opened();
    let corners = [
        (100.0, 300.0),
        (300.0, 300.0),
        (300.0, 200.0),
        (100.0, 200.0),
    ];
    let rectangle = |width, height| {
        Some(Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width,
            height,
        })
    };
    opened.project.calibration.scale = rectangle(2.0, 1.1);
    let mut s = Session::new(opened);
    s.change_unit(Unit::Centimetres);
    assert_eq!(s.project().calibration.scale, rectangle(200.0, 110.0));
    assert_eq!(s.project().calibration.unit, "cm");
}

/// Projects made elsewhere can have any unit, or anything at all in its place.
#[test]
fn a_unit_that_is_not_known_stays_as_it_is() {
    for unit in ["km", "inch", "=1+1", "", "m/s"] {
        let mut opened = opened();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
        opened.project.calibration.scale = Some(Scale::Line { a, b, length: 3.0 });
        opened.project.calibration.unit = unit.into();
        let before = opened.project.calibration.clone();
        let mut s = Session::new(opened);
        s.change_unit(Unit::Centimetres);
        assert_eq!((s.unit(), &s.project().calibration), (None, &before));
        s.go_to(Step::Length);
        assert_eq!(s.length_text, format!("3 {unit}"));
        if !unit.is_empty() {
            s.set_length();
            assert_eq!(s.project().calibration, before, "{unit}");
        }
    }
}

/// What the menu goes back to after each of these is typed over the one before.
fn unit_after(texts: &[&str]) -> Unit {
    let mut s = session();
    for text in texts {
        let before = std::mem::replace(&mut s.length_text, (*text).into());
        s.retyped(&before);
    }
    s.length_unit
}

#[test]
fn a_typed_unit_is_kept_for_the_next_number() {
    use Unit::{Centimetres, Metres, Millimetres};
    let cases: [(&[&str], Unit); 12] = [
        (&["100 cm", "30"], Centimetres),
        (&["100 cm", "", "3", "30"], Centimetres),
        (
            &["1", "10", "100", "100 ", "100 c", "100 cm", "3"],
            Centimetres,
        ),
        // Deleting " mm" passes through "m", which nobody typed.
        (&["100 mm", "100 m", "100 ", "100", "10"], Millimetres),
        (&["100 mm", "100 m", "30"], Metres),
        (&["100 cm", "100 mm", "3"], Millimetres),
        (&["30 cm", "30 miles", "3"], Centimetres),
        // The number is refused for its comma, but not the unit.
        (&["1,000 mm", "1000"], Millimetres),
        (&["1,000 cm", "1000"], Centimetres),
        (&["1,000 mm", "1,000 m", "1,000", "1000"], Millimetres),
        (&["100 cms", "30"], Centimetres),
        // This passes through "m" too.
        (
            &["5 m", "5 mi", "5 millimetre", "5 millimetres", "3"],
            Millimetres,
        ),
    ];
    for (texts, unit) in cases {
        assert_eq!(unit_after(texts), unit, "{texts:?}");
    }
}

#[test]
fn a_unit_from_the_menu_wins_over_one_after_a_refused_number() {
    let mut s = session();
    s.length_text = "1,000 mm".into();
    s.retyped("");
    s.choose_unit(Unit::Centimetres);
    assert_eq!(s.length_text, "1,000");
    s.length_text = "1000".into();
    s.retyped("1,000");
    assert_eq!(s.typed_length(), Ok((1000.0, Unit::Centimetres)));
}

#[test]
fn only_another_unit_for_the_same_number_is_asked_about() {
    let mut s = session();
    let asked = |s: &Session| s.same_number();
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.length_text = "1 cm".into();
    assert_eq!(asked(&s), None);
    set_length(&mut s, "1");
    s.go_to(Step::Length);
    assert_eq!(asked(&s), None);
    s.choose_unit(Unit::Centimetres);
    assert_eq!(asked(&s), Some(("1 m".into(), "1 cm".into())));
    s.length_text = "100".into();
    assert_eq!(asked(&s), None);
    s.length_text = "1 cm".into();
    s.draw_line(Point::new(0.0, 0.0), Point::new(90.0, 0.0));
    assert_eq!(asked(&s), None);
}
