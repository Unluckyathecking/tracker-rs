//! Numbers and words of calculated columns, without a window.

use super::model::{KEY, MOST};
use super::*;
use crate::model::testing::{opened, place};
use tracker_core::analysis::Quantity;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::{Mark, TrackedObject};
use tracker_core::table::Value;

const POINTS: usize = 20;

fn with(scale: Option<Scale>, points: usize, at: impl Fn(usize) -> Point) -> Session {
    let mut opened = opened();
    opened.project.calibration.scale = scale;
    let mut object = TrackedObject::new("Ball");
    for frame in 0..points {
        let mark = Mark::by_hand(opened.clip.time(frame), at(frame), 12.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

/// 100 pixels to the metre.
fn line() -> Option<Scale> {
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    Some(Scale::Line { a, b, length: 2.0 })
}

/// Not quite square, as a tilted camera shows it.
fn rectangle() -> Option<Scale> {
    let corner = |x, y| Point::new(x, y);
    let corners = [
        corner(100.0, 400.0),
        corner(500.0, 420.0),
        corner(480.0, 100.0),
        corner(120.0, 90.0),
    ];
    let (width, height) = (4.0, 3.0);
    Some(Scale::Rectangle {
        corners,
        width,
        height,
    })
}

/// Marks along a ruler, whose errors move some places more than others.
fn ruler() -> Session {
    let mut opened = opened();
    opened.project = throw().project().clone();
    let marks: Vec<Point> = (0..5)
        .map(|k| Point::new(50.0, 300.0 - 50.0 * f64::from(k)))
        .collect();
    let marked = opened.project.calibration.with_marks(&marks, 0.5);
    opened.project.calibration = marked.unwrap().calibration;
    let session = Session::new(opened);
    assert!(session.analysis().scale_error.is_infinite());
    session
}

/// A throw at 5 m/s, sideways at 1.5 m/s.
fn throw() -> Session {
    with(line(), POINTS, place)
}

fn add(session: &mut Session, name: &str, formula: &str) {
    if let Err(refused) = Columns::save(session, None, [name, "", formula]) {
        panic!("{formula}: {refused:?}");
    }
}

fn refusal(session: &mut Session, name: &str, formula: &str) -> Refused {
    let before = session.project().clone();
    let refused = Columns::save(session, None, [name, "", formula]).expect_err(formula);
    assert_eq!(session.project(), &before);
    refused
}

fn values(session: &Session, name: &str) -> Vec<Option<Value>> {
    let columns = work::columns(session);
    let column = columns.iter().find(|column| column.name == name);
    let column = column.unwrap_or_else(|| panic!("no {name}"));
    assert_eq!(column.len(), session.analysis().rows.len());
    (0..column.len()).map(|row| column.value(row)).collect()
}

/// The values of one formula in a project that has no other.
fn of(session: &Session, formula: &str) -> Vec<Option<Value>> {
    let mut session = with_same(session);
    add(&mut session, "Tried", formula);
    values(&session, "Tried")
}

fn with_same(session: &Session) -> Session {
    let mut opened = opened();
    opened.project = session.project().clone();
    Session::new(opened)
}

fn put(session: &mut Session, all: Vec<Calculated>) {
    session.set_part(KEY, "", &Columns { all }).unwrap();
}

fn from_file(number: u32, name: &str, formula: &str) -> Calculated {
    Calculated {
        number,
        name: name.into(),
        unit: String::new(),
        formula: formula.into(),
        lengths_in: "m".into(),
    }
}

fn why(session: &Session) -> Vec<Option<String>> {
    let all = Columns::of(session).unwrap().all;
    let ready = Sheet::new(session, &all).ready.into_iter();
    ready.map(|ready| Some(ready.err()?.why)).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs())
}

fn half(value: Option<Value>) -> f64 {
    let value = value.expect("a value");
    value.half().unwrap_or_else(|| panic!("no ± in {value:?}"))
}

#[test]
fn kinetic_energy_has_the_error_of_the_speed() {
    let mut session = throw();
    add(&mut session, "m", "0.2");
    add(&mut session, "KE", "0.5*m*v^2");
    let (speeds, energies) = (of(&session_without(&session), "v"), values(&session, "KE"));
    for (speed, energy) in speeds.into_iter().zip(energies) {
        let (v, energy) = (speed.unwrap(), energy.unwrap());
        assert!(near(energy.value(), 0.1 * v.value().powi(2)));
        let expected = 0.2 * v.value() * v.half().unwrap();
        assert!(
            near(energy.half().unwrap(), expected),
            "{energy:?} {expected}"
        );
    }
}

fn session_without(session: &Session) -> Session {
    let mut session = with_same(session);
    session.set_part(KEY, "", &Columns::default()).unwrap();
    session
}

/// Whatever the scale is, or the same number would have two uncertainties in one table.
#[test]
fn a_copy_of_a_column_has_its_uncertainty() {
    let scales = [line(), rectangle(), None].map(|scale| with(scale, POINTS, place));
    for session in scales.into_iter().chain([ruler()]) {
        let table = session.analysis().table();
        for quantity in Quantity::ALL {
            let symbol = quantity.symbol();
            let column = &table.columns()[quantity.column()];
            for (row, copy) in of(&session, symbol).into_iter().enumerate() {
                let (real, copy) = (column.value(row).unwrap(), copy.unwrap());
                assert_eq!(copy.value(), real.value(), "{symbol}");
                match (copy.half(), real.half()) {
                    (Some(a), Some(b)) => assert!(near(a, b), "{symbol} {row}: {a} {b}"),
                    (a, b) => assert_eq!(a, b, "{symbol} {row}"),
                }
            }
        }
    }
}

#[test]
fn the_speed_moves_with_its_parts() {
    let session = throw();
    let (typed, known) = (of(&session, "sqrt(vx^2 + vy^2)"), of(&session, "v"));
    for (typed, known) in typed.into_iter().zip(known) {
        assert!(near(half(typed), half(known)));
    }
    // Nothing is left, so nothing is uncertain. As if separate, this would have a large ±.
    for formula in ["v - speed", "v^2 - vx^2 - vy^2", "x - x"] {
        for value in of(&session, formula) {
            let value = value.unwrap();
            assert!(value.value().abs() < 1e-9 && value.half().is_none());
        }
    }
}

/// The scale is wrong for all lengths together, so it cannot change an angle.
#[test]
fn the_error_of_the_scale_is_shared() {
    // So short a line that its error is most of what there is.
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 110.0));
    let length = 0.1;
    let session = with(Some(Scale::Line { a, b, length }), POINTS, place);
    let ratio = of(&session, "vx/vy");
    let (vx, vy) = (of(&session, "vx"), of(&session, "vy"));
    let last = POINTS / 2;
    let part = |value: Option<Value>| half(value) / value.unwrap().value().abs();
    let separate = part(vx[last]).hypot(part(vy[last]));
    assert!(
        part(ratio[last]) < separate,
        "{} {separate}",
        part(ratio[last])
    );
    let product = part(of(&session, "vx*vy")[last]);
    assert!(product > separate, "{product} {separate}");
}

/// How a place and a speed go together is not known, so neither sum may look better.
#[test]
fn a_place_and_a_speed_get_the_widest_uncertainty() {
    let session = with(None, POINTS, place);
    let (y, vy) = (of(&session, "y"), of(&session, "vy"));
    for formula in ["y + vy", "y - vy"] {
        for (row, value) in of(&session, formula).into_iter().enumerate().skip(1) {
            assert!(near(half(value), half(y[row]) + half(vy[row])), "{formula}");
        }
    }
    let (x, sum) = (of(&session, "x"), of(&session, "x + y"));
    for row in 1..POINTS {
        assert!(near(half(sum[row]), half(x[row]).hypot(half(y[row]))));
    }
}

#[test]
fn errors_go_through_columns_that_use_columns() {
    let mut session = throw();
    // The later one is used by the one before it.
    let all = vec![
        from_file(1, "Total", "Up energy - 0"),
        from_file(2, "Up energy", "vy^2"),
    ];
    put(&mut session, all);
    assert!(why(&session)[0].is_some());
    let all = vec![
        from_file(1, "Rest", "Up_energy - vy^2"),
        from_file(2, "Up energy", "vy^2"),
    ];
    put(&mut session, all);
    assert_eq!(why(&session), [None, None]);
    for value in values(&session, "Rest").into_iter().flatten() {
        assert!(value.value() == 0.0 && value.half().is_none());
    }
}

#[test]
fn nothing_measured_means_no_uncertainty_and_says_so() {
    let mut session = throw();
    add(&mut session, "g", "9.81");
    add(&mut session, "Fallen", "0.5*g*t^2");
    for name in ["g", "Fallen"] {
        let values = values(&session, name).into_iter().flatten();
        assert!(values.clone().count() == POINTS);
        assert!(
            values
                .into_iter()
                .all(|v| v.half().is_none() && !v.is_not_known())
        );
        let columns = work::columns(&session);
        let column = columns.iter().find(|column| column.name == name).unwrap();
        let told = readings(&session, column).join(" ");
        assert!(told.contains("No uncertainty is given"), "{told}");
        assert!(column.note.contains("taken as exact"));
    }
}

/// `v^2` cannot be below zero, so ± from its slope would be far too small at rest.
#[test]
fn where_a_formula_is_not_straight_the_uncertainty_is_not_known() {
    let still = with(line(), POINTS, |frame| {
        let shake = if frame % 2 == 0 { 0.3 } else { -0.3 };
        Point::new(200.0 + shake, 200.0 - shake)
    });
    for formula in [
        "vx^2",
        "vx*vy",
        "abs(vx)",
        "if(vx > 0, 1, 2)",
        "vx > 0",
        "1/vx",
    ] {
        for value in of(&still, formula).into_iter().flatten() {
            assert!(value.is_not_known() && value.half().is_none(), "{formula}");
        }
    }
    let mut session = still;
    add(&mut session, "Square", "vx^2");
    add(&mut session, "Next", "2*Square");
    let next = values(&session, "Next").into_iter().flatten();
    assert!(next.into_iter().all(Value::is_not_known));
    let columns = work::columns(&session);
    assert!(
        readings(&session, &columns[1])
            .join(" ")
            .contains("not known at 20 of 20")
    );
}

#[test]
fn division_by_zero_and_missing_numbers_leave_a_blank() {
    let session = throw();
    for (formula, blanks) in [
        // The first place is the zero of both.
        ("1/x", 1),
        ("1/(t - t)", POINTS),
        ("sqrt(-1 - v)", POINTS),
        ("ln(0*v)", POINTS),
        ("exp(1000 + v)", POINTS),
        ("1e200*1e200", POINTS),
    ] {
        let found = of(&session, formula);
        let count = found.iter().filter(|value| value.is_none()).count();
        assert_eq!(count, blanks, "{formula}");
    }
    // Two points have no speed.
    let mut session = with(line(), 2, place);
    add(&mut session, "KE", "0.5*v^2");
    add(&mut session, "Known", "x");
    assert_eq!(values(&session, "KE"), [None, None]);
    assert!(values(&session, "Known")[1].is_some());
    let told = readings(&session, &work::columns(&session)[0]).join(" ");
    assert!(told.contains("No value at 2 of 2 points"), "{told}");
    // None at all.
    let mut session = with(line(), 0, place);
    add(&mut session, "KE", "0.5*v^2");
    assert!(values(&session, "KE").is_empty());
}

#[test]
fn what_is_wrong_and_where_is_said_in_words() {
    let mut session = throw();
    for (formula, at, words) in [
        ("0.5*m*v^2", 4, "first add a column called m"),
        (
            "0.5*m*v^2",
            4,
            "Look at character 5, where it says \"m*v^2\"",
        ),
        ("(x + 1", 0, "never closed"),
        ("x +", 3, "Look at the end of the formula."),
        ("1,5*x", 1, "Use a point for decimals"),
        ("x²", 1, "Write powers with ^"),
        ("1/2x", 3, "Add brackets"),
        ("", 0, "Type a formula."),
        ("x $ 2", 2, "has no meaning here"),
    ] {
        let refused = refusal(&mut session, "KE", formula);
        assert_eq!(refused.at, Some(at), "{formula}: {refused:?}");
        assert!(refused.why.contains(words), "{formula}: {refused:?}");
    }
    // Its own name would only lead to the next error.
    let refused = refusal(&mut session, "KE", "0.5*m*v^2");
    assert!(!refused.why.contains("KE"), "{refused:?}");
    let long = "x+".repeat(LONGEST_FORMULA);
    assert!(
        refusal(&mut session, "KE", &long)
            .why
            .contains("200 characters")
    );
    let deep = format!("{}x{}", "(".repeat(90), ")".repeat(90));
    assert!(
        refusal(&mut session, "KE", &deep)
            .why
            .contains("Too many brackets")
    );
}

#[test]
fn names_and_units_that_would_mislead_are_refused() {
    let mut session = throw();
    add(&mut session, "Kinetic  energy ", "v^2");
    assert_eq!(work::columns(&session)[0].name, "Kinetic energy");
    for name in [
        "",
        " ",
        "v",
        "Speed",
        "speed",
        "time",
        "Position along x",
        "Left out",
        "Notes",
        "pi",
        "e",
        "sin",
        "2x",
        "=x",
        "a,b",
        "kinetic_energy",
        "x\u{202e}y",
        &"n".repeat(31),
    ] {
        assert_eq!(refusal(&mut session, name, "x").at, None, "{name}");
    }
    // Capitals matter when there is only one letter.
    add(&mut session, "T", "t");
    for unit in ["\"", "=1+1;", "m\nm", &"m".repeat(21)] {
        assert!(Columns::save(&mut session, None, ["U", unit, "x"]).is_err());
    }
    for (name, unit) in [("U", "kg m^2/s^2"), ("W", "°C"), ("Q", "%"), ("P", "N·m")] {
        Columns::save(&mut session, None, [name, unit, "x"]).unwrap();
    }
}

#[test]
fn circles_are_refused_and_named() {
    let mut session = throw();
    let itself = refusal(&mut session, "KE", "KE + 1");
    assert!(itself.why.contains("uses KE itself"), "{itself:?}");
    add(&mut session, "A1", "x");
    add(&mut session, "B1", "A1 + 1");
    add(&mut session, "C1", "B1 + 1");
    let refused = Columns::save(&mut session, Some(1), ["A1", "", "C1"]).unwrap_err();
    assert!(
        refused
            .why
            .contains("A1 uses C1, which uses B1, which uses A1"),
        "{refused:?}"
    );
    // From a file. What has nothing to do with the circle is still worked out.
    let all = vec![
        from_file(1, "P", "Q"),
        from_file(2, "Q", "P"),
        from_file(3, "R", "P + 1"),
        from_file(4, "S", "x"),
    ];
    put(&mut session, all);
    let why = why(&session);
    assert!(why[0].as_ref().unwrap().contains("P uses Q, which uses P"));
    assert!(why[1].as_ref().unwrap().contains("Q uses P, which uses Q"));
    assert!(why[2].as_ref().unwrap().contains("Mend P first"));
    assert_eq!(why[3], None);
    assert!(values(&session, "P").iter().all(Option::is_none));
    assert!(values(&session, "R").iter().all(Option::is_none));
    assert!(values(&session, "S")[1].is_some());
}

#[test]
fn columns_from_a_file_that_make_no_sense_are_refused_and_kept() {
    let many = (1..=11).map(|n| from_file(n, &format!("c{n}"), "x"));
    for all in [
        many.collect(),
        vec![from_file(0, "A1", "x")],
        vec![from_file(2, "A1", "x"), from_file(2, "B1", "x")],
        vec![from_file(1, "A1", "x"), from_file(2, "a1", "x")],
        vec![from_file(1, "v", "x")],
        vec![from_file(1, "=A1", "x")],
        vec![from_file(1, "A1", &"x+".repeat(110))],
    ] {
        let mut session = throw();
        put(&mut session, all);
        let before = session.project().clone();
        assert!(Columns::of(&session).is_err() && work::columns(&session).is_empty());
        assert!(Columns::save(&mut session, None, ["New", "", "x"]).is_err());
        assert!(Columns::delete(&mut session, 1).is_err());
        assert_eq!(session.project(), &before);
    }
}

#[test]
fn there_is_a_most_and_each_change_is_one_step_to_undo() {
    let mut session = throw();
    for k in 0..MOST {
        add(&mut session, &format!("c{k}"), "x");
    }
    assert!(
        refusal(&mut session, "More", "x")
            .why
            .contains("at most 10")
    );
    Columns::save(&mut session, Some(3), ["Changed", "J", "2*x"]).unwrap();
    assert_eq!(Columns::of(&session).unwrap().all[2].name, "Changed");
    Columns::delete(&mut session, 3).unwrap();
    session.undo();
    session.undo();
    assert_eq!(Columns::of(&session).unwrap().all[2].name, "c2");
    for _ in 0..MOST {
        session.undo();
    }
    assert!(Columns::of(&session).unwrap().all.is_empty() && session.can_undo().is_none());
}

/// Joules would otherwise stand beside numbers in kg cm²/s².
#[test]
fn another_unit_of_length_stops_the_formulas_that_use_lengths() {
    let mut session = throw();
    add(&mut session, "m", "0.2");
    add(&mut session, "KE", "0.5*m*v^2");
    let mut opened = opened();
    opened.project = session.project().clone();
    opened.project.calibration.unit = "cm".into();
    let mut session = Session::new(opened);
    let told = why(&session);
    assert_eq!(told[0], None);
    let told = told[1].as_ref().unwrap();
    assert!(
        told.contains("lengths in m, and they are in cm now"),
        "{told}"
    );
    assert!(values(&session, "KE").iter().all(Option::is_none));
    Columns::save(&mut session, Some(2), ["KE", "J", "0.5*m*(v/100)^2"]).unwrap();
    assert!(values(&session, "KE")[1].is_some());
}

/// The hardest that a file can ask for, with far more points than a clip of a throw.
#[test]
fn the_most_work_is_soon_done() {
    let mut opened = opened();
    let frames = 5000;
    opened.project.clip.frames = frames;
    opened.clip.times = (0..frames).map(|frame| frame as f64 / 60.0).collect();
    opened.project.calibration.scale = line();
    let mut object = TrackedObject::new("Ball");
    for frame in 0..frames {
        let mark = Mark::by_hand(opened.clip.time(frame), place(frame % 50), 12.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    let mut session = Session::new(opened);
    let formula = "sin(x)*cos(vy)+exp(ax/v)+".repeat(8);
    let formula = &formula[..formula.len() - 1];
    let all = (1..=10).map(|n| from_file(n, &format!("c{n}"), formula));
    put(&mut session, all.collect());
    let start = std::time::Instant::now();
    let columns = work::columns(&session);
    let took = start.elapsed();
    println!("PASSMARK the most work: {took:?}");
    assert!(took.as_secs() < 5, "{took:?}");
    let numbers = (0..frames).filter_map(|row| columns[0].value(row));
    // None is made up for want of time.
    assert!(numbers.into_iter().all(Value::is_not_known));
}

/// Its columns have the same scale as the rest, so their errors are not separate.
#[test]
fn a_tape_can_be_used_with_the_widest_uncertainty() {
    use crate::tools::Touch;
    use crate::tools::tape::TapeMeasure;
    let mut session = throw();
    let (frame, from, to) = (0, Point::new(100.0, 100.0), Point::new(200.0, 100.0));
    TapeMeasure::default().touch(&mut session, Touch::Drop { frame, from, to });
    let (tape, x) = (of(&session, "Tape_1"), of(&session, "x"));
    for (row, part) in of(&session, "x + Tape_1").into_iter().enumerate().skip(1) {
        assert!(near(half(part), half(tape[row]) + half(x[row])));
    }
    let taken = refusal(&mut session, "Tape 1", "x");
    assert!(
        taken
            .why
            .contains("Another tool has a column called Tape 1")
    );
    // A tape that comes later takes the name from a column that had it.
    add(&mut session, "Tape 2", "x");
    TapeMeasure::default().touch(&mut session, Touch::Drop { frame, from, to });
    assert!(work::columns(&session).is_empty());
    assert!(why(&session)[0].as_ref().unwrap().contains("Another tool"));
}

/// As long as it may be, in letters of several bytes.
#[test]
fn the_longest_formula_can_be_saved() {
    let mut session = throw();
    let formula = "×x".repeat(LONGEST_FORMULA / 2 - 1);
    add(&mut session, "Long", &format!("2{formula}"));
    assert_eq!(why(&session), [None]);
}
