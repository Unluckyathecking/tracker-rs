//! Runs in a list, without a window.

use super::model::*;
use crate::model::testing::{circle, opened, place, step, tracked};
use crate::model::{Opened, Session, Unit, main_parameter};
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::{Measured, Point};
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
    // What the runs share is kept apart: an 800th of the picture at both ends, over 200.
    let g = main_parameter(Model::Parabola);
    let shared = 640.0 / 800.0 * 2f64.sqrt() / 200.0;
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
    session.track(0, circle(place(0)));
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
    // Nor would anything else say it of an earlier run that its points are few.
    assert_eq!(
        run.doubts,
        session.fit().unwrap().1.as_ref().unwrap().doubts
    );
    assert!(!run.doubts.is_empty());
}

/// Which of them is chosen changes with a click, or when the project is opened again.
#[test]
fn a_clip_with_several_objects_is_no_run_and_says_what_to_do() {
    let mut session = after(1);
    session.add_object();
    // The second has no points yet, and then as many as the first.
    let without = Run::now(&session).unwrap_err();
    let mut opened = throw(Some(2.0), Model::Parabola);
    let mut second = opened.project.objects[0].clone();
    second.name = "Trolley".into();
    for mark in second.marks.values_mut() {
        mark.pixel.y += 50.0;
    }
    opened.project.objects.push(second);
    let mut both = Session::new(opened);
    for place in [0, 1] {
        both.choose_object(place);
        let why = Run::now(&both).unwrap_err();
        assert!(why.starts_with("Only a clip with one object"), "{why}");
        assert_eq!(why, without);
    }
    both.remove_object(0);
    let run = Run::now(&both).unwrap();
    assert_eq!(run.object, "Trolley");
    // That is what the message says to do, so it leaves no warning with the run.
    let moved = "Trolley is now measured from its own first point";
    let says = |all: &[String]| all.iter().any(|text| text.starts_with(moved));
    assert!(says(&both.warnings()), "{:?}", both.warnings());
    assert!(!says(&run.warnings), "{:?}", run.warnings);
    both.undo();
    assert!(Run::now(&both).is_err());
    // The runs before it are still there.
    assert_eq!(counted(&list(&session)), [0]);
    session.undo();
    assert_eq!(counted(&list(&session)), [0, 1]);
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

/// Only the clip that is open can still be put right.
#[test]
fn a_run_in_another_unit_is_not_averaged_and_says_how_to_change_it() {
    let mut session = after(2);
    let mut runs = Runs::of(&session).unwrap();
    session.change_unit(Unit::Centimetres);
    let last = list(&session);
    assert_eq!(counted(&last), [0, 1]);
    assert_eq!(
        last[2].unlike.as_deref().unwrap(),
        "Not counted: it is in cm, and the average is in m. Press Done, then choose m in the corner of the graph, where the axes meet."
    );
    session.change_unit(Unit::Metres);
    assert_eq!(counted(&list(&session)), [0, 1, 2]);

    runs.earlier[1].unit = "cm".into();
    let why = runs.all(None)[1].unlike.clone().unwrap();
    assert!(why.ends_with("Earlier runs cannot be changed."), "{why}");
    // One that is not on the menu came with a project.
    let mut this = Run::now(&session).unwrap();
    this.unit = "in".into();
    let why = runs.all(Some(&this))[2].unlike.clone().unwrap();
    assert!(why.ends_with("set the length again in that unit."), "{why}");
}

/// The list starts with a run in metres that is no use, and all the rest are in another unit.
#[test]
fn a_run_that_is_left_out_does_not_choose_the_unit() {
    let mut runs = Runs::of(&after(3)).unwrap();
    for run in &mut runs.earlier[1..] {
        run.unit = "cm".into();
    }
    assert_eq!(counted(&runs.all(None)), [0]);
    runs.earlier[0].left_out = true;
    let list = runs.all(None);
    assert_eq!(counted(&list), [1, 2]);
    let g = main_parameter(Model::Parabola);
    let (_, told) = result(&list, Model::Parabola, g).unwrap();
    assert!(told.ends_with(" cm s⁻²"), "{told}");
}

/// A light ball that the air slows down, with a parabola through it. It is out in every
/// run in the same way, so the more runs there are, the surer they look.
#[test]
fn runs_that_agree_on_a_curve_of_the_wrong_shape_say_that_it_may_be_wrong() {
    // The fastest that it can fall, in metres a second.
    const FASTEST: f64 = 8.0;
    let mut opened = throw(Some(2.0), Model::Parabola);
    let (mut height, mut speed) = (0.0, 5.0);
    for frame in 0..60 {
        let time = opened.clip.time(frame);
        let shake = [0.4, -0.3, -0.2, 0.5, -0.4][frame % 5];
        let at = Point::new(100.0, 300.0 - 100.0 * height + shake);
        let marks = &mut opened.project.objects[0].marks;
        marks.insert(frame, Mark::by_hand(time, at, 12.0));
        for _ in 0..10 {
            let step = 1.0 / 600.0;
            speed -= 9.81 * (1.0 + speed * f64::abs(speed) / (FASTEST * FASTEST)) * step;
            height += speed * step;
        }
    }
    let run = Run::now(&Session::new(opened)).unwrap();
    assert_eq!(run.doubts, [Doubt::Linked]);
    let runs = Runs {
        earlier: vec![run; 5],
        ..Runs::default()
    };
    let list = runs.all(None);
    let g = main_parameter(Model::Parabola);
    let (_, told) = result(&list, Model::Parabola, g).unwrap();
    assert!(told.contains(" ± "), "{told}");
    let notes = super::words::notes(&list);
    assert!(
        notes[0].starts_with("Run 1, Run 2, Run 3, Run 4 and Run 5: ")
            && notes[0].contains("it is the wrong shape"),
        "{notes:?}"
    );
    assert!(notes[1].contains("the average cannot show it"), "{notes:?}");
}

/// As under the graph, where such a curve has no ± either.
#[test]
fn an_average_with_a_curve_that_misses_its_points_has_no_plus_or_minus() {
    let g = main_parameter(Model::Parabola);
    let mut runs = Runs::of(&after(2)).unwrap();
    runs.earlier[0].doubts = vec![Doubt::Misses];
    let said = |runs: &Runs| {
        let list = runs.all(None);
        let (average, told) = result(&list, Model::Parabola, g).unwrap();
        let about = super::words::about(&average, &list, "m s⁻²");
        let rest = super::words::which(&list).into_iter().chain(about);
        let rest = rest.chain(super::words::warnings(&list));
        (
            told.clone(),
            [told].into_iter().chain(rest).collect::<String>(),
        )
    };
    let (told, all) = said(&runs);
    assert!(told.ends_with(" m s⁻², uncertainty not known"), "{told}");
    assert!(
        !all.contains('±') && all.contains("points in Run 1, so"),
        "{all}"
    );

    // It comes back once that run is left out.
    let sound = runs.earlier[1].clone();
    runs.earlier.push(sound);
    assert!(!said(&runs).0.contains('±'));
    runs.earlier[0].left_out = true;
    let (told, all) = said(&runs);
    assert!(told.contains(" ± ") && !all.contains("not known"), "{all}");
}

/// Its error is no one share of a length, and no number at all would look exact.
#[test]
fn a_length_from_marks_along_a_ruler_is_refused_with_the_reason() {
    for model in [Model::Parabola, Model::Sine] {
        let mut opened = throw(None, model);
        let marks: Vec<Point> = (0..15)
            .map(|k| Point::new(40.0 + 40.0 * f64::from(k), 420.0))
            .collect();
        let plain = opened.project.calibration.clone();
        let marked = plain.with_marks(&marks, 0.1).unwrap();
        opened.project.calibration = marked.calibration;
        let session = Session::new(opened);
        assert!(session.analysis().scale_error.is_infinite());
        let why = Run::now(&session).unwrap_err();
        assert!(why.contains("marks along a ruler"), "{why}");
    }
}

#[test]
fn a_corrected_camera_is_refused_with_the_reason() {
    let mut session = Session::new(throw(None, Model::Parabola));
    let corners = [
        (100.0, 400.0),
        (400.0, 380.0),
        (390.0, 120.0),
        (110.0, 100.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    session
        .set_rectangle(corners, (1.0, 0.9), crate::model::Unit::Metres)
        .unwrap();
    let why = Run::now(&session).unwrap_err();
    assert!(why.contains("corrected with a rectangle"), "{why}");
}

/// The period of a pendulum needs no length.
#[test]
fn times_can_be_averaged_without_a_length() {
    let mut run = Run::now(&Session::new(throw(None, Model::Parabola))).unwrap();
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
    assert!(told.contains(" ± ") && told.ends_with(" s"), "{told}");
    assert_eq!(average.scale, 0.0);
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

/// Where a clip starts and where its axes are must not matter to an average without a word.
#[test]
fn numbers_that_depend_on_the_zero_come_with_a_caution() {
    let run = Run::now(&after(0)).unwrap();
    let cautions = |model: Model| {
        let run = Run {
            model,
            numbers: vec![run.numbers[0]; model.parameters().len()],
            ..run.clone()
        };
        let about = |(place, name): (usize, String)| {
            let all = super::words::cautions(place, &name).concat();
            let of = (all.contains("t = 0"), all.contains("zero of the axes"));
            (name.split(',').next().unwrap().to_owned(), of)
        };
        run.choices().into_iter().map(about).collect::<Vec<_>>()
    };
    let expected = |all: &[(&str, (bool, bool))]| {
        let all = all.iter().map(|(name, of)| ((*name).to_owned(), *of));
        all.collect::<Vec<_>>()
    };
    let (moment, zero, both, neither) =
        ((true, false), (false, true), (true, true), (false, false));
    let line = [("Position at t = 0", both), ("Velocity", neither)];
    assert_eq!(cautions(Model::Line), expected(&line));
    let parabola = [
        ("Position at t = 0", both),
        ("Velocity at t = 0", moment),
        ("Acceleration", neither),
    ];
    assert_eq!(cautions(Model::Parabola), expected(&parabola));
    let sine = [
        ("Middle", zero),
        ("Amplitude", neither),
        ("Period", neither),
    ];
    assert_eq!(cautions(Model::Sine), expected(&sine));
    let fading = [
        ("Middle", zero),
        ("Amplitude at t = 0", moment),
        ("Period", neither),
        ("Fading time", neither),
    ];
    assert_eq!(cautions(Model::DampedSine), expected(&fading));
    let exponential = [
        ("Final position", zero),
        ("Distance to go at t = 0", moment),
        ("Rate", neither),
    ];
    assert_eq!(cautions(Model::Exponential), expected(&exponential));
}

/// Whatever curves there will be: a number that lifts all of its curve is a position.
#[test]
fn no_curve_has_a_position_without_a_caution() {
    for model in Model::ALL {
        let count = model.parameters().len();
        let curve = |lifted: Option<usize>| Fit {
            model,
            start: 0.0,
            parameters: (0..count)
                .map(|k| Measured::new(if lifted == Some(k) { 2.5 } else { 1.5 }, 0.1))
                .collect(),
            rms: 0.0,
            offsets: Vec::new(),
            doubts: Vec::new(),
        };
        for place in 0..count {
            let by = |t: f64| curve(Some(place)).at(t) - curve(None).at(t);
            let is_position = [0.0, 0.3, 0.7].iter().all(|t| (by(*t) - 1.0).abs() < 1e-9);
            let is_told = !super::words::cautions(place, "").is_empty();
            assert_eq!(is_told, is_position, "{model:?} {place}");
        }
    }
}

/// The file may come from anybody.
#[test]
fn runs_that_make_no_sense_are_refused_and_kept() {
    let good = Runs::of(&after(2)).unwrap();
    let broken: [fn(&mut Runs); 8] = [
        |runs| runs.earlier[1].doubts = vec![Doubt::Linked; 99],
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

/// The next clip is asked about its own line, and that must not clear the runs before it.
#[test]
fn a_run_whose_line_was_at_another_distance_keeps_its_warning() {
    for (line, motion) in [(2.5, 2.0), (0.0, 0.0)] {
        let mut first = Session::new(throw(Some(2.0), Model::Parabola));
        let other = Distance::Other { line, motion };
        first.set_distance(other).unwrap();
        first.settle();
        let runs = Runs::default().and_this(&first).unwrap();
        let mut opened = throw(Some(2.0), Model::Parabola);
        opened.project.set_part(KEY, &runs).unwrap();
        let list = list(&Session::new(opened));

        let start: String = other.doubt().unwrap().chars().take(100).collect();
        let warns = |run: &Run| run.warnings.iter().any(|text| text.starts_with(&start));
        let warned: Vec<bool> = list.iter().map(|listed| warns(&listed.run)).collect();
        assert_eq!(warned, [true, false]);
        // Whole sentences, and the one that matters most is among them.
        let said = list[0].run.warnings.concat();
        assert!(said.contains("The ± does not cover this."), "{said}");
        assert!(!said.contains("In the window"), "{said}");
        let beside = super::words::warnings(&list);
        assert!(beside[0].starts_with("Run 1 "), "{beside:?}");
    }
}

#[test]
fn a_run_of_a_part_of_its_clip_keeps_its_numbers() {
    let mut first = Session::new(throw(Some(2.0), Model::Parabola));
    let whole = Run::now(&first).unwrap();
    first.show(10);
    first.start_here();
    first.show(20);
    first.time_zero_here();
    let part = Run::now(&first).unwrap();
    for (now, before) in part.numbers.iter().zip(&whole.numbers) {
        assert_ne!(now, before);
    }
    let runs = Runs::default().and_this(&first).unwrap();
    let mut opened = throw(Some(2.0), Model::Parabola);
    opened.project.set_part(KEY, &runs).unwrap();
    let list = list(&Session::new(opened));
    assert_eq!((&list[0].run, &list[1].run), (&part, &whole));
}
