//! Models without a window.

use super::model::{
    KEY, Made, Models, adjust, choose, give, made, metres, remove, set_start, why_not, write,
};
use super::work::Work;
use super::*;
use crate::model::testing::{followed, session};
use crate::model::{Kind, Unit, Way};
use tracker_core::geom::Point;
use tracker_core::predict::{Law, READY, Stopped};

/// The object thrown upwards at 1.5 m/s across and 5 m/s up, at 100 pixels to the metre.
fn thrown() -> Session {
    let mut session = followed(0..0);
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
    assert!(session.is_settled());
    session
}

fn with(name: &str) -> Session {
    let mut session = thrown();
    choose_by_name(&mut session, name);
    session
}

fn choose_by_name(session: &mut Session, name: &str) {
    let ready = READY.iter().find(|ready| ready.name == name).unwrap();
    choose(session, ready).unwrap();
}

fn work(session: &Session) -> Work {
    Work::of(session, made(session).unwrap()).unwrap()
}

fn texts(session: &Session) -> String {
    let work = work(session);
    let told = words::verdict(&work)
        .into_iter()
        .chain(words::notes(session, &work));
    let mut told: Vec<String> = told.map(|(text, _)| text).collect();
    told.extend(words::here(session, &work));
    told.extend(words::distances(session, &work));
    told.join("\n")
}

#[test]
fn a_throw_from_the_first_point_goes_through_a_thrown_ball() {
    let session = with("Throw");
    let work = work(&session);
    let apart = work.apart.unwrap();
    assert_eq!(apart.points, 60);
    assert!(apart.largest < 0.01, "{apart:?}");
    let start = made(&session).unwrap().start;
    assert!((start.velocity.y - 5.0).abs() < 0.05, "{start:?}");
    assert!((start.velocity.x - 1.5).abs() < 0.05, "{start:?}");
    let told = texts(&session);
    assert!(told.contains("That does not prove the model"), "{told}");
    // The first point is the zero, and has no ± of its own.
    assert_eq!(apart.along.map(|along| along.judged), [59, 59]);
}

#[test]
fn a_wrong_model_is_seen_against_the_plus_minus() {
    let session = with("Constant speed");
    let work = work(&session);
    let apart = work.apart.unwrap();
    // It is right across, and falls short of the height by g t²/2.
    assert!(apart.along[0].is_explained(), "{apart:?}");
    assert!(!apart.along[1].is_explained(), "{apart:?}");
    let t = 59.0_f64 / 60.0;
    assert!((apart.largest - 0.5 * 9.81 * t * t).abs() < 0.05);
    let told = texts(&session);
    assert!(told.contains("more than the ± can explain"), "{told}");
    assert!(told.contains("4.7\u{a0}m, at 0.983 s"), "{told}");
}

/// The ± of the start alone can move a model out of the ± of the points.
#[test]
fn a_poor_start_is_named_as_a_cause() {
    let session = with("Throw");
    let reach = work(&session).reach.unwrap();
    assert!((1e-4..0.5).contains(&reach), "{reach}");
    assert!(texts(&session).contains("that it starts from has a ± too"));
    let mut session = session;
    let mut typed = made(&session).unwrap();
    typed.start.velocity.y += 0.5;
    adjust(&mut session, typed).unwrap();
    session.settle();
    // It is no longer that of a point.
    assert_eq!(work(&session).reach, None);
}

#[test]
fn both_ways_to_say_a_throw_agree_in_every_unit() {
    let mut session = with("Throw");
    let places = work(&session).line(Kind::Position, Way::Up);
    for unit in [Unit::Metres, Unit::Centimetres, Unit::Millimetres] {
        remove(&mut session).unwrap();
        session.change_unit(unit);
        let per_metre = 1.0 / metres(&session).unwrap();
        choose_by_name(&mut session, "Throw");
        for law in [Law::Acceleration, Law::Force] {
            give(&mut session, law).unwrap();
            let steps = work(&session).line(Kind::Position, Way::Up);
            assert_eq!(steps.len(), places.len());
            let g = made(&session).unwrap().value("g").unwrap();
            let right = if law == Law::Force {
                9.81
            } else {
                9.81 * per_metre
            };
            assert!((g / right - 1.0).abs() < 1e-12, "{unit:?} {law:?} {g}");
            for (a, b) in steps.iter().zip(&places) {
                let off = a[1] / per_metre - b[1];
                assert!(off.abs() < 1e-3, "{unit:?} {law:?} {a:?} {b:?}");
            }
        }
    }
}

#[test]
fn speeds_and_accelerations_have_a_line_too() {
    let session = with("Throw");
    let work = work(&session);
    let last = |kind, way| work.line(kind, way).last().unwrap()[1];
    let vy = last(Kind::Velocity, Way::Up);
    let start = work.made.start.velocity;
    assert!((vy - (start.y - 9.81 * 59.0 / 60.0)).abs() < 1e-9);
    let speed = last(Kind::Velocity, Way::Overall);
    assert!((speed - vy.hypot(start.x)).abs() < 1e-9);
    assert!((last(Kind::Acceleration, Way::Up) + 9.81).abs() < 1e-3);
}

#[test]
fn places_between_the_times_worked_out_are_right() {
    let mut session = with("Spring");
    let mut spring = made(&session).unwrap();
    // 2 swings a second.
    spring.numbers[1].value = (4.0 * std::f64::consts::PI).powi(2);
    adjust(&mut session, spring.clone()).unwrap();
    let work = work(&session);
    let w = 4.0 * std::f64::consts::PI;
    let (rest, start) = (spring.value("yr").unwrap(), spring.start);
    for k in 0..500 {
        let t = f64::from(k) * 0.98 / 500.0;
        let real =
            rest + (start.place.y - rest) * (w * t).cos() + start.velocity.y / w * (w * t).sin();
        let y = work.at(start.time + t).unwrap().y;
        assert!((y - real).abs() < 1e-6, "{t}: {y} {real}");
    }
    assert_eq!(work.at(-1.0), None);
    assert_eq!(work.at(99.0), None);
}

#[test]
fn a_change_is_one_step_and_comes_back_from_a_file() {
    let before = thrown();
    let mut session = thrown();
    choose_by_name(&mut session, "Fall with air resistance");
    assert_eq!(session.can_undo(), Some("model"));
    let text = session.project().to_bytes().unwrap();
    let read = tracker_core::project::Project::from_bytes(&text).unwrap();
    assert_eq!(&read, session.project());
    // The start is still that of a point, to the last digit.
    assert!(read.part::<Models>(KEY).unwrap().all[0].start == made(&session).unwrap().start);
    session.undo();
    assert_eq!(session.project(), before.project());
    session.redo();
    assert_eq!(&read, session.project());
    remove(&mut session).unwrap();
    // Nothing is left of it in the file.
    assert_eq!(session.project(), before.project());
}

/// It is no measurement, so nothing that measures may change.
#[test]
fn the_table_the_curve_and_the_analysis_do_not_know_it() {
    let before = thrown();
    let session = with("Pendulum");
    assert_eq!(before.table_text(), session.table_text());
    assert_eq!(before.graph(), session.graph());
    let tool = Predict::default();
    assert!(tool.columns(&session).is_empty());
    assert!(tool.estimates(&session).is_none());
    assert_eq!(tool.graph_lines(&session).len(), 1);
    assert_eq!(tool.graph_lines(&before), []);
}

#[test]
fn numbers_stay_with_their_names_when_a_formula_changes() {
    let mut session = with("Spring");
    let mut spring = made(&session).unwrap();
    spring.numbers[1].value = 42.0;
    adjust(&mut session, spring).unwrap();
    write(&mut session, Law::Force, ["-k*x", "-m*g - c*vy"]).unwrap();
    let now = made(&session).unwrap();
    let names: Vec<_> = now.numbers.iter().map(|n| (&n.name[..], n.value)).collect();
    assert_eq!(names, [("m", 1.0), ("k", 42.0), ("g", 9.81), ("c", 1.0)]);
    assert!(now.ready().is_none());
}

#[test]
fn a_wrong_formula_leaves_the_model_as_it_was() {
    let mut session = with("Throw");
    let before = session.project().clone();
    for (law, x, words) in [
        (Law::Place, "x0 + ", ""),
        (Law::Place, "x + 1", "can only use the time t"),
        (Law::Force, &"1+".repeat(150)[..], "at most 200 characters"),
        (Law::Force, "sin(", ""),
    ] {
        let wrong = write(&mut session, law, [x, "0"]).unwrap_err();
        assert_eq!(wrong.formula, 0);
        assert!(wrong.why.contains(words), "{wrong}");
    }
    assert_eq!(session.project(), &before);
}

#[test]
fn it_says_why_it_cannot_be_used() {
    let of = |session: &Session| why_not(session).unwrap_or_default();
    assert!(of(&session()).starts_with("Go to the graph"));
    assert!(of(&followed(0..0)).contains("needs real lengths"));
    assert_eq!(of(&thrown()), "");
}

#[test]
fn another_unit_of_length_stops_it_with_words() {
    let mut session = with("Throw");
    session.change_unit(Unit::Centimetres);
    let why = Work::of(&session, made(&session).unwrap()).err().unwrap();
    assert!(
        why.contains("lengths in m, and the project now has cm"),
        "{why}"
    );
    // A new one is in the new unit.
    choose_by_name(&mut session, "Throw");
    let made = made(&session).unwrap();
    assert_eq!(made.value("g"), Some(981.0));
    assert!((made.start.velocity.y - 500.0).abs() < 5.0);
}

#[test]
fn a_part_that_makes_no_sense_is_not_drawn_and_is_kept() {
    let good = made(&with("Throw")).unwrap();
    let bad = |change: fn(&mut Made)| {
        let mut made = good.clone();
        change(&mut made);
        let mut session = thrown();
        let all = Models { all: vec![made] };
        session.set_part(KEY, "", &all).unwrap();
        why_not(&session)
    };
    assert_eq!(bad(|_| {}), None);
    assert!(bad(|made| made.start.time = 1e16).is_some());
    assert!(bad(|made| made.numbers[0].value = -1e16).is_some());
    assert!(bad(|made| made.formulas[0] = "1+".repeat(110)).is_some());
    let mut session = thrown();
    let twice = Models {
        all: vec![good.clone(), good],
    };
    session.set_part(KEY, "", &twice).unwrap();
    let before = session.project().clone();
    let why = why_not(&session).unwrap();
    assert!(why.contains("make no sense"), "{why}");
    assert!(choose(&mut session, &READY[0]).is_err());
    assert_eq!(session.project(), &before);
}

/// It came from a file, or from a newer version that knows more functions.
#[test]
fn a_formula_from_a_file_that_cannot_be_read_is_told() {
    let mut session = thrown();
    let mut strange = made(&with("Throw")).unwrap();
    strange.formulas[1] = "wobble(t)".into();
    let all = Models { all: vec![strange] };
    session.set_part(KEY, "", &all).unwrap();
    assert_eq!(why_not(&session), None);
    assert!(Work::of(&session, made(&session).unwrap()).is_err());
    assert_eq!(Predict::default().graph_lines(&session), []);
}

#[test]
fn a_start_can_be_any_point_with_a_speed() {
    let mut session = with("Throw");
    set_start(&mut session, Some(30)).unwrap();
    let work = work(&session);
    assert_eq!((work.before, work.pairs.len()), (30, 30));
    assert!(texts(&session).contains("30 points before the start not compared."));
    let start = work.made.start;
    assert!(
        (start.velocity.y - (5.0 - 9.81 * 0.5)).abs() < 0.05,
        "{start:?}"
    );
    // After the last point there is nothing to compare with.
    let mut late = work.made;
    late.start.time = 50.0;
    adjust(&mut session, late).unwrap();
    assert!(texts(&session).contains("no point to be compared with"));
}

#[test]
fn it_says_when_a_model_stops_or_is_rough() {
    let mut session = with("Throw");
    let friction = ["-20*vx/abs(vx)", "0"];
    write(&mut session, Law::Acceleration, friction).unwrap();
    let found = work(&session);
    assert!(
        matches!(
            found.motion.stopped,
            Some(Stopped::TooQuick(_) | Stopped::TooLong(_))
        ),
        "{:?}",
        found.motion.stopped
    );
    assert!(found.after > 40);
    let told = texts(&session);
    assert!(told.contains("The model stops at 0.0"), "{told}");
    assert!(told.contains("it may have come to rest"), "{told}");
    let mut rough = work(&session);
    rough.motion.error = Some(1.0);
    assert!(rough.is_rough());
    let notes = words::notes(&session, &rough);
    assert!(
        notes
            .iter()
            .any(|(text, w)| *w && text.contains("not worked out well"))
    );
}

#[test]
fn numbers_read_as_people_type_them() {
    for (text, value) in [
        ("9.81", Some(9.81)),
        (" 9,81 ", Some(9.81)),
        ("−2", Some(-2.0)),
        ("1e-3", Some(1e-3)),
        ("0,125", Some(0.125)),
        ("1,000", None),
        ("1e30", None),
        ("nan", None),
        ("", None),
        ("two", None),
    ] {
        assert_eq!(words::read(text), value, "{text}");
    }
    for (value, text) in [
        (9.81, "9.81"),
        (0.123_456_78, "0.12346"),
        (-1500.0, "-1500"),
        (1e-7, "1e-7"),
        (2.5e9, "2.5e9"),
        (0.0, "0"),
    ] {
        assert_eq!(words::typed(value), text);
        assert_eq!(words::read(text).map(words::typed), Some(text.into()));
    }
}

/// Each object has its own, and only that of the chosen one is drawn.
#[test]
fn the_model_belongs_to_the_object() {
    let mut session = with("Throw");
    let number = session.chosen_object().number;
    let mut other = made(&session).unwrap();
    other.object = number + 7;
    let mut models = Models::of(&session).unwrap();
    models.all.push(other.clone());
    session.set_part(KEY, "", &models).unwrap();
    remove(&mut session).unwrap();
    assert_eq!(Models::of(&session).unwrap().all, [other]);
    assert_eq!(Predict::default().graph_lines(&session), []);
}

/// The window waits for it, so it has to give up in time on whatever is typed.
#[test]
fn a_hard_formula_does_not_hold_the_window_up() {
    let mut session = with("Throw");
    let long = format!("{}1", "sin(9^x)*cos(vy)+".repeat(11));
    for hard in [
        &long[..],
        "-1e9*x",
        "sin(1e6*t)*1e6",
        "1/(x-0.1)",
        "exp(exp(9*t))",
    ] {
        write(&mut session, Law::Force, [hard, hard]).unwrap();
        let begun = std::time::Instant::now();
        let work = work(&session);
        let took = begun.elapsed().as_secs_f64();
        // About a tenth of this, but other tests run beside it.
        assert!(took < 3.0, "{took} s for {hard}");
        assert!(work.motion.moments.iter().all(|m| m.place.is_finite()));
        // It is worked out once, and not each time the window is drawn.
        let tool = Predict::default();
        tool.graph_lines(&session);
        let begun = std::time::Instant::now();
        (0..100).for_each(|_| drop(tool.look(&session)));
        assert!(begun.elapsed().as_secs_f64() < 0.1);
    }
}
