//! Runs in a list, without a window.

use super::model::*;
use crate::model::testing::{opened, place, step, tracked};
use crate::model::{Opened, Session, main_parameter};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Mark, TrackedObject};
use tracker_core::track::Miss;

/// A throw with a curve through it. `metres` is how long a line of 200 pixels is.
fn throw(metres: Option<f64>, model: Model) -> Opened {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    opened.project.calibration.scale = metres.map(|length| Scale::Line { a, b, length });
    let mut object = TrackedObject::new("Ball");
    for frame in 0..40 {
        let mut at = place(frame);
        // As far off the curve as clicks are.
        at.y += [0.4, -0.3, -0.2, 0.5, -0.4][frame % 5];
        let mark = Mark::by_hand(opened.clip.time(frame), at, 12.0);
        object.marks.insert(frame, mark);
    }
    object.fit = Some(FitChoice {
        axis: Axis::Y,
        model,
        between: None,
    });
    opened.project.objects.push(object);
    opened
}

/// The same after `earlier` runs, each with this much larger numbers than the last.
fn after(earlier: usize) -> Session {
    let mut runs = Runs::default();
    for k in 0..earlier {
        let session = Session::new(throw(Some(2.0 + 0.02 * k as f64), Model::Parabola));
        let run = Run::now(&session).unwrap();
        runs.earlier.push(Run {
            clip: format!("run {k}.mp4"),
            ..run
        });
    }
    let mut opened = throw(Some(2.0), Model::Parabola);
    opened.project.set_part(KEY, &runs).unwrap();
    Session::new(opened)
}

fn list(session: &Session) -> Vec<Listed> {
    let runs = Runs::of(session).unwrap();
    runs.all(runs.this(session).ok().as_ref())
}

#[test]
fn a_run_reads_as_it_does_under_the_graph() {
    let session = after(0);
    let run = Run::now(&session).unwrap();
    let (axis, fit) = session.fit().unwrap();
    let fit = fit.as_ref().unwrap();
    let told = crate::model::parameters(fit, axis, "m");
    for (place, (_, _, value)) in told.iter().enumerate() {
        assert_eq!(&run.value(place), value);
    }
    // What the runs share is kept apart: half a pixel at both ends, over 200.
    let g = main_parameter(Model::Parabola);
    let shared = 0.5 * 2f64.sqrt() / 200.0;
    assert!((run.scale_error - shared).abs() < 1e-12);
    let whole = fit.parameters[g];
    let again = run.numbers[g].sigma.hypot(whole.value * shared);
    assert!(run.numbers[g].sigma < whole.sigma && (again - whole.sigma).abs() < 1e-9);
}

#[test]
fn the_average_is_of_the_runs_that_are_not_left_out() {
    let mut session = after(2);
    let g = main_parameter(Model::Parabola);
    let mean = |session: &Session| {
        let (average, told) = result(&list(session), Model::Parabola, g).unwrap();
        assert!(told.ends_with(" m s⁻²") && told.contains(" ± "), "{told}");
        average.mean
    };
    let each: Vec<f64> = list(&session)
        .iter()
        .map(|l| l.run.numbers[g].value)
        .collect();
    assert_eq!(each.len(), 3);
    assert!((mean(&session) - each.iter().sum::<f64>() / 3.0).abs() < 1e-9);

    Runs::leave_out(&mut session, 1, true).unwrap();
    assert_eq!(counted(&list(&session)), [0, 2]);
    assert!((mean(&session) - (each[0] + each[2]) / 2.0).abs() < 1e-9);
    // The clip that is open can be left out as well.
    Runs::leave_out(&mut session, 2, true).unwrap();
    assert_eq!(counted(&list(&session)), [0]);
    assert!(result(&list(&session), Model::Parabola, g).is_none());
    assert_eq!(session.can_undo(), Some("leaving out a run"));
    session.undo();
    session.undo();
    assert!((mean(&session) - each.iter().sum::<f64>() / 3.0).abs() < 1e-9);
}

/// The curve comes along from the last clip, so there is one before all the points are.
#[test]
fn a_clip_is_no_run_until_it_is_followed_and_says_if_the_object_was_lost() {
    let mut opened = throw(Some(2.0), Model::Parabola);
    opened.project.objects[0].marks.clear();
    let mut session = Session::new(opened);
    session.click(0, place(0));
    for frame in 0..20 {
        session.follow_step(&step(frame, Ok(tracked(frame, 0, 0))));
    }
    session.caught_up();
    assert!(session.fit().is_some_and(|(_, fit)| fit.is_ok()));
    let why = Run::now(&session).unwrap_err();
    assert!(why.contains("followed to the end"), "{why}");

    for frame in 20..30 {
        session.follow_step(&step(frame, Err(Miss::Unlike)));
    }
    session.follow_ended();
    session.caught_up();
    // The strip says so, but not while this tool is in hand.
    assert!(session.has_stopped());
    let lost = "The object was not found in the last";
    assert!(!session.warnings().iter().any(|text| text.starts_with(lost)));
    let run = Run::now(&session).unwrap();
    assert!(run.warnings[0].starts_with(lost), "{:?}", run.warnings);
}

/// The clip that is open can still be changed, and the average has to follow.
#[test]
fn the_open_clip_is_never_out_of_date() {
    let mut session = after(1);
    let g = main_parameter(Model::Parabola);
    let before = list(&session);
    session.move_end(crate::model::End::Second, Point::new(50.0, 200.0));
    let now = list(&session);
    assert_eq!(now[0], before[0]);
    let grown = now[1].run.numbers[g].value / before[1].run.numbers[g].value;
    assert!((grown - 2.0).abs() < 1e-6, "{grown}");
}

/// Metres and pixels would give a number that means nothing.
#[test]
fn a_run_in_pixels_is_not_averaged_with_one_in_metres() {
    let first = Run::now(&Session::new(throw(Some(2.0), Model::Parabola))).unwrap();
    let runs = Runs {
        earlier: vec![first],
        ..Runs::default()
    };
    let mut opened = throw(None, Model::Parabola);
    opened.project.set_part(KEY, &runs).unwrap();
    let session = Session::new(opened);
    let list = list(&session);
    assert_eq!(counted(&list), [0]);
    let why = list[1].unlike.as_ref().unwrap();
    assert!(why.contains("in pixels"), "{why}");
}

/// The period of a pendulum needs no length.
#[test]
fn times_can_be_averaged_without_a_length() {
    let mut run = Run::now(&Session::new(throw(None, Model::Line))).unwrap();
    run.model = Model::Sine;
    run.numbers = vec![run.numbers[0]; 4];
    let runs = Runs {
        earlier: vec![run.clone(), run],
        ..Runs::default()
    };
    let (_, period) = runs.place(None).unwrap();
    let listed = runs.all(None);
    assert_eq!(counted(&listed), [0, 1]);
    let (average, told) = result(&listed, Model::Sine, period).unwrap();
    assert!(told.ends_with(" s") && average.scale == 0.0, "{told}");
    // Its middle does.
    let runs = Runs {
        chosen: Some(0),
        ..runs
    };
    assert!(counted(&runs.all(None)).is_empty());
}

#[test]
fn a_clip_joins_only_with_the_same_curve() {
    let session = after(1);
    let runs = Runs::of(&session).unwrap();
    assert_eq!(runs.and_this(&session).unwrap().earlier.len(), 2);
    let mut line = Session::new(throw(Some(2.0), Model::Line));
    let why = runs.and_this(&line).unwrap_err();
    assert!(why.contains("“Parabola” through y"), "{why}");
    line.set_curve(None);
    let why = Run::now(&line).unwrap_err();
    assert!(why.contains("best-fit curve"), "{why}");
    let why = Run::now(&crate::model::testing::session()).unwrap_err();
    assert!(why.contains("no points"), "{why}");
}

#[test]
fn another_number_can_be_chosen_but_never_a_phase() {
    let mut session = after(1);
    let choices = Run::now(&session).unwrap().choices();
    let names: Vec<&str> = choices.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Position at t = 0, y0",
            "Velocity at t = 0, v0",
            "Acceleration, a"
        ]
    );
    // Where the clip starts must not matter to an average without a word about it.
    let depends = |(_, name): &(usize, String)| super::words::about_start(name).is_some();
    let depends: Vec<bool> = choices.iter().map(depends).collect();
    assert_eq!(depends, [true, true, false]);
    Runs::choose(&mut session, 1).unwrap();
    let runs = Runs::of(&session).unwrap();
    assert_eq!(runs.place(None), Some((Model::Parabola, 1)));

    let sine = Run {
        model: Model::Sine,
        numbers: vec![runs.earlier[0].numbers[0]; 4],
        ..runs.earlier[0].clone()
    };
    let places: Vec<usize> = sine.choices().iter().map(|(place, _)| *place).collect();
    assert_eq!(places, [0, 1, 3]);
}

/// The file may come from anybody.
#[test]
fn runs_that_make_no_sense_are_refused_and_kept() {
    let good = Runs::of(&after(2)).unwrap();
    let broken: [fn(&mut Runs); 7] = [
        |runs| runs.earlier[1].numbers.truncate(1),
        |runs| runs.earlier[1].numbers[2].sigma = -1.0,
        |runs| runs.earlier[0].scale_error = -0.1,
        |runs| runs.earlier[0].filmed_at = Some(0.0),
        |runs| runs.earlier[1].axis = Axis::X,
        |runs| runs.chosen = Some(7),
        |runs| runs.earlier = vec![runs.earlier[0].clone(); 50],
    ];
    for change in broken {
        let mut runs = good.clone();
        change(&mut runs);
        let mut session = after(0);
        session.set_part(KEY, "", &runs).unwrap();
        let before = session.project().clone();
        assert!(Runs::of(&session).is_err(), "{runs:?}");
        assert!(Runs::leave_out(&mut session, 0, true).is_err());
        assert_eq!(session.project(), &before);
    }
}

#[test]
fn there_is_a_most() {
    let good = Runs::of(&after(1)).unwrap();
    let session = after(0);
    let with = |count: usize| Runs {
        earlier: vec![good.earlier[0].clone(); count],
        ..Runs::default()
    };
    assert_eq!(with(48).and_this(&session).unwrap().earlier.len(), 49);
    assert!(with(49).and_this(&session).unwrap_err().contains("no room"));
}

/// The project cannot keep a text of any length, and the next clip must still open.
#[test]
fn a_long_warning_does_not_stop_the_next_run() {
    let mut runs = Runs::of(&after(1)).unwrap();
    let text = "Weit übers Ziel. ".repeat(30);
    runs.earlier[0].warnings = vec![short(&text)];
    let mut session = after(0);
    session.ask_for_another(KEY, &runs).unwrap();
    assert!(short(&text).ends_with('…'));
    assert_eq!(short("As it is."), "As it is.");
}
