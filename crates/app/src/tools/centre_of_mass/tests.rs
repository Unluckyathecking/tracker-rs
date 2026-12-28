//! Two or three objects with known masses, and what can go wrong with them.

use super::model::{Choice, include, set_mass, why_not};
use super::panel::columns;
use super::work::{Found, Lacking, WayOut};
use super::*;
use crate::model::testing::{FRAMES, RATE, opened};
use crate::model::{Kind, Opened, Way};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tracker_core::analysis::Quantity;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Bounce, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const PIXELS_PER_METRE: f64 = 300.0;
const NAMES: [&str; 3] = ["Red", "Green", "Blue"];
const MASSES: [f64; 3] = [0.2, 0.3, 0.5];
/// How far off a click is, in pixels.
const CLICK: f64 = 0.5;

/// In metres from the zero, with y up. They turn about each other while they are thrown.
fn real(which: usize, time: f64) -> Point {
    let turn = 2.0 * time + 2.0 * which as f64;
    let thrown = Point::new(0.4 * time, 1.5 * time - 0.5 * 9.81 * time * time);
    thrown + Point::new(turn.cos(), turn.sin()) * 0.1
}

/// The centre of the first few by hand.
fn centre(count: usize, time: f64) -> Point {
    let all: f64 = MASSES[..count].iter().sum();
    let parts = (0..count).map(|k| real(k, time) * (MASSES[k] / all));
    parts.fold(Point::default(), |sum, part| sum + part)
}

/// All marked by hand in every frame.
fn project(count: usize, seed: u64) -> Project {
    let mut project = opened().project;
    let mut noise = Noise::new(seed);
    for (which, name) in NAMES.into_iter().take(count).enumerate() {
        let mut object = TrackedObject::new(name);
        for frame in 0..FRAMES {
            let time = frame as f64 / RATE;
            let Point { x, y } = real(which, time) * PIXELS_PER_METRE;
            let off = Point::new(noise.gaussian(), noise.gaussian()) * CLICK;
            let at = Point::new(200.0 + x, 300.0 - y) + off;
            let mark = Mark {
                cov: Cov2::round(CLICK),
                ..Mark::by_hand(time, at, 10.0)
            };
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
    }
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 440.0),
        b: Point::new(400.0, 440.0),
        length: 1.0,
    });
    project.calibration.unit = "m".into();
    project.calibration.origin = Some(Point::new(200.0, 300.0));
    project
}

fn followed(mut project: Project) -> Project {
    for (run, object) in project.objects.iter_mut().enumerate() {
        for mark in object.marks.values_mut() {
            mark.run = Some(run as u32);
        }
    }
    project
}

fn open(project: Project) -> Session {
    Session::new(Opened {
        project,
        ..opened()
    })
}

fn weigh(session: &mut Session, place: usize, mass: Measured) {
    let object = session.objects()[place].clone();
    set_mass(session, &object, mass).unwrap();
    session.settle();
}

fn weighed(project: Project) -> Session {
    let mut session = open(project);
    let count = session.objects().len();
    for (place, mass) in MASSES.into_iter().take(count).enumerate() {
        weigh(&mut session, place, Measured::new(mass, 0.0));
    }
    session
}

fn found(session: &Session) -> Found {
    assert_eq!(why_not(session), None);
    Found::of(session).unwrap_or_else(|why| panic!("{why:?}"))
}

fn lacking(session: &Session) -> Lacking {
    Found::of(session).err().expect("no centre of mass")
}

fn all_columns(session: &Session) -> Vec<Column> {
    CentreOfMass::default().columns(session)
}

#[test]
fn it_is_where_the_masses_say_for_two_and_for_three() {
    for count in [2, 3] {
        let session = weighed(project(count, 3));
        let found = found(&session);
        assert_eq!((found.places.len(), found.incomplete), (FRAMES, 0));
        assert_eq!(found.unknown, None);
        for place in &found.places {
            let right = centre(count, place.frame as f64 / RATE);
            for (quantity, right) in [(Quantity::X, right.x), (Quantity::Y, right.y)] {
                let Measured { value, sigma } = found.measured(place, quantity).unwrap();
                assert!(
                    (value - right).abs() < 5.0 * sigma,
                    "{value} {right} {sigma}"
                );
                assert!(sigma > 0.0 && sigma < 0.02, "{sigma}");
            }
        }
    }
}

/// The thrown pair falls at g, although neither of its parts does.
#[test]
fn its_uncertainties_hold_as_often_as_they_say() {
    let mut held = [0; 6];
    let mut all = 0;
    for seed in 0..60 {
        let found = found(&weighed(project(2, seed)));
        for frame in [10, 30, 45] {
            let time = frame as f64 / RATE;
            let step = 1e-3;
            let [before, at, after] = [-step, 0.0, step].map(|by| centre(2, time + by));
            let speed = (after - before) * (0.5 / step);
            let gain = (after + before - at * 2.0) * (1.0 / (step * step));
            let right = [at.x, at.y, speed.x, speed.y, gain.x, gain.y];
            let place = found.at(frame).unwrap();
            for (k, (quantity, right)) in work::SHOWN.into_iter().zip(right).enumerate() {
                let Measured { value, sigma } = found.measured(place, quantity).unwrap();
                held[k] += usize::from((value - right).abs() < 1.96 * sigma);
            }
            all += 1;
        }
    }
    println!("{held:?} of {all}");
    for held in held {
        assert!(held as f64 > 0.88 * all as f64, "{held} of {all}");
    }
}

/// All places share the error of the point that they are measured from. The tables of the two
/// objects judge it in different ways, and this takes the larger one.
#[test]
fn it_is_no_surer_of_the_zero_than_the_table_of_either_object() {
    let mut project = project(2, 4);
    // Then the first point is the zero.
    project.calibration.origin = None;
    let session = weighed(project);
    let found = found(&session);
    let place = found.at(40).unwrap();
    let others = session.other_analyses().map(|(_, analysis)| analysis);
    let each: Vec<_> = others.chain([session.analysis()]).collect();
    assert_eq!(each.len(), 2);
    for quantity in [Quantity::X, Quantity::Y] {
        let shared = |whole: Measured, own: Measured| {
            let scale = own.value * each[0].scale_error;
            (whole.sigma.powi(2) - own.sigma.powi(2) - scale.powi(2)).sqrt()
        };
        let own = quantity.of(&place.state).unwrap();
        let ours = shared(found.measured(place, quantity).unwrap(), own);
        let theirs = each.iter().map(|one| {
            let row = one.rows.iter().find(|row| row.frame == 40).unwrap();
            let own = quantity.of(&row.state).unwrap();
            shared(one.value(row, quantity).unwrap(), own)
        });
        let theirs = theirs.fold(0.0, f64::max);
        assert!(theirs > 1e-4, "{theirs}");
        assert!((ours - theirs).abs() < 1e-9, "{ours} {theirs}");
    }
}

#[test]
fn a_mass_that_is_not_sure_makes_the_place_less_sure() {
    let mut session = weighed(project(2, 5));
    let sigma = |session: &Session| {
        let found = found(session);
        let place = found.at(30).unwrap();
        found.measured(place, Quantity::X).unwrap().sigma
    };
    let (before, about) = (sigma(&session), found(&session).about);
    assert!(
        about.contains("masses of Red and Green have no ±"),
        "{about}"
    );
    weigh(&mut session, 0, Measured::new(0.2, 0.05));
    assert!(sigma(&session) > 1.5 * before);
    let about = found(&session).about;
    assert!(about.contains("The mass of Green has no ±"), "{about}");
    assert!(about.contains("± allows for small errors"), "{about}");
    assert!(about.contains("does not cover"), "{about}");
}

#[test]
fn a_followed_object_leaves_no_uncertainty() {
    let mut mixed = project(2, 6);
    let hand = found(&weighed(mixed.clone()));
    let marks = mixed.objects[1].marks.values_mut();
    marks.skip(40).for_each(|mark| mark.run = Some(3));
    for project in [mixed, followed(project(2, 6))] {
        let session = weighed(project);
        let found = found(&session);
        assert!(found.unknown.is_some());
        assert!(
            found.about.contains("often off together"),
            "{}",
            found.about
        );
        assert!(!found.about.contains("± allows"), "{}", found.about);
        let value = found.value(found.at(30).unwrap(), Quantity::X).unwrap();
        let same = hand.value(hand.at(30).unwrap(), Quantity::X).unwrap();
        assert!(value.is_not_known() && value.half().is_none());
        assert!((value.value() - same.value()).abs() < 1e-9);
        for column in &all_columns(&session)[..6] {
            assert!(column.value(30).unwrap().is_not_known(), "{}", column.name);
            assert!(column.note.contains("uncertainty is not known"));
        }
    }
}

/// How sure such a scale is changes from place to place, and the tool has one for all.
#[test]
fn a_camera_correction_leaves_no_uncertainty() {
    let mut project = project(2, 18);
    let corners = [
        (100.0, 440.0),
        (400.0, 440.0),
        (400.0, 140.0),
        (100.0, 140.0),
    ];
    project.calibration.scale = Some(Scale::Rectangle {
        corners: corners.map(|(x, y)| Point::new(x, y)),
        width: 1.0,
        height: 1.0,
    });
    let found = found(&weighed(project));
    assert!(found.unknown.is_some());
    assert!(
        found.about.contains("a camera correction"),
        "{}",
        found.about
    );
    let place = found.at(30).unwrap();
    let value = found.value(place, Quantity::X).unwrap();
    // The rectangle is seen squarely, so the place itself is as it was.
    let right = centre(2, 30.0 / RATE).x;
    assert!((value.value() - right).abs() < 0.01, "{value:?} {right}");
    assert!(value.is_not_known() && value.half().is_none());
}

/// Nothing is made up for a frame in which one of them was not seen.
#[test]
fn a_frame_without_all_of_them_has_none() {
    let mut project = project(3, 7);
    for frame in 20..25 {
        project.objects[1].marks.remove(&frame);
    }
    project.objects[2].marks.remove(&22);
    project.objects[0].left_out.insert(50);
    let session = weighed(project);
    let found = found(&session);
    assert_eq!((found.places.len(), found.incomplete), (FRAMES - 6, 6));
    assert!((20..25).all(|frame| found.at(frame).is_none()));
    let why = |frame| found.why_none(&session, frame);
    assert!(why(21).contains("because Green has no point here"));
    assert!(why(22).contains("Green and Blue have no point here"));
    assert!(why(50).contains("the point of Red here is not used"));

    // The line is broken there, and the rows are blank.
    assert!(!found.at(25).unwrap().is_joined && found.at(26).unwrap().is_joined);
    let line = found.line(Kind::Position, Way::Up);
    let gaps = line.iter().filter(|[_, value]| value.is_nan()).count();
    assert_eq!((line.len(), gaps), (FRAMES - 6 + 3, 3));
    for column in &all_columns(&session)[..6] {
        // Red is chosen, and frame 50 is no row of it.
        assert_eq!(column.len(), FRAMES - 1);
        let blank = (0..column.len()).filter(|row| column.value(*row).is_none());
        assert_eq!(blank.collect::<Vec<_>>(), [20, 21, 22, 23, 24]);
    }
}

/// A saved graph and a saved table have it too.
#[test]
fn what_is_saved_has_the_centre_of_mass_with_its_breaks() {
    let mut project = project(2, 17);
    project.objects[1].marks.remove(&20);
    let mut session = weighed(project);
    session.set_tool_columns(all_columns(&session));
    let table = session.table_to_save();
    let named = |c: &&Column| c.name == "Centre of mass: velocity along y (Red)";
    let column = table.columns().iter().find(named).unwrap();
    assert_eq!(column.unit, "m/s");
    assert!(column.value(20).is_none() && column.value(21).unwrap().half().is_some());
    assert!(column.note.contains("of Red (200 g) and Green (300 g)"));
    let lines = CentreOfMass::default().graph_lines(&session);
    assert_eq!((lines.len(), lines[0].name.as_str()), (1, NAME));
    assert!(lines[0].points.iter().all(|[time, _]| time.is_finite()));
}

/// Such as a few places put right by hand in a clip that was followed. A curve through
/// three of them would go across 60 frames, and through more it would miss them.
#[test]
fn places_far_apart_give_no_speed_and_stay_where_they_are() {
    const FAR: [usize; 4] = [10, 25, 40, 55];
    let mut project = followed(project(2, 19));
    for object in &mut project.objects {
        for frame in FAR {
            object.marks.get_mut(&frame).unwrap().run = None;
        }
    }
    let session = weighed(project);
    let found = found(&session);
    assert_eq!(found.places.len(), FRAMES);
    for place in &found.places {
        let is_far = FAR.contains(&place.frame);
        assert_eq!(place.state.velocity.is_none(), is_far, "{}", place.frame);
        assert_eq!(place.state.acceleration.is_none(), is_far);
        let right = centre(2, place.frame as f64 / RATE);
        let x = found.measured(place, Quantity::X).unwrap().value;
        assert!((x - right.x).abs() < 0.01, "{x} {right:?}");
    }
    let columns = all_columns(&session);
    let speed = &columns[2];
    assert!(speed.value(25).is_none() && speed.value(26).is_some());
}

/// Points by hand on both sides of a long gap still have a speed, with a ± that holds.
#[test]
fn the_uncertainties_hold_beside_a_long_gap_too() {
    let (mut held, mut all) = ([0; 6], 0);
    for seed in 100..160 {
        let mut project = project(2, seed);
        project.objects[1]
            .marks
            .retain(|f, _| !(20..35).contains(f));
        let found = found(&weighed(project));
        for frame in [19, 35] {
            let time = frame as f64 / RATE;
            let step = 1e-3;
            let [before, at, after] = [-step, 0.0, step].map(|by| centre(2, time + by));
            let speed = (after - before) * (0.5 / step);
            let gain = (after + before - at * 2.0) * (1.0 / (step * step));
            let right = [at.x, at.y, speed.x, speed.y, gain.x, gain.y];
            let place = found.at(frame).unwrap();
            for (k, (quantity, right)) in work::SHOWN.into_iter().zip(right).enumerate() {
                let Measured { value, sigma } = found.measured(place, quantity).unwrap();
                held[k] += usize::from((value - right).abs() < 1.96 * sigma);
            }
            all += 1;
        }
    }
    println!("{held:?} of {all}");
    for held in held {
        assert!(held as f64 > 0.88 * all as f64, "{held} of {all}");
    }
}

/// Otherwise its path, its columns and its line would stay for good.
#[test]
fn it_can_be_removed_and_brought_back() {
    let mut session = weighed(project(2, 20));
    let before = session.project().clone();
    model::remove(&mut session).unwrap();
    assert!(all_columns(&session).is_empty());
    assert!(CentreOfMass::default().graph_lines(&session).is_empty());
    assert!(lacking(&session).words.contains("Type the mass of each"));
    session.undo();
    assert_eq!(session.project(), &before);
    found(&session);

    // Masses that came with the project are not lost with it.
    let mut project = project(2, 20);
    for (object, mass) in project.objects.iter_mut().zip(MASSES) {
        object.mass = Some(Measured::new(mass, 0.0));
    }
    let mut session = open(project.clone());
    model::keep(&mut session).unwrap();
    found(&session);
    model::remove(&mut session).unwrap();
    assert_eq!(session.project(), &project);
    assert_eq!(lacking(&session).way_out, Some(WayOut::Show));
}

/// Every other frame is how somebody marked it, and no gap.
#[test]
fn a_line_goes_through_places_marked_every_few_frames() {
    let mut project = project(2, 8);
    let marks = &mut project.objects[1].marks;
    marks.retain(|frame, _| frame % 3 == 0);
    let found = found(&weighed(project));
    assert_eq!(found.places.len(), FRAMES / 3);
    assert!(found.places[1..].iter().all(|place| place.is_joined));
}

#[test]
fn a_place_to_check_makes_the_centre_one_to_check() {
    let mut project = followed(project(2, 9));
    project.objects[1].to_check = [30, 31].into();
    let session = weighed(project);
    let found = found(&session);
    let to_check = found.places.iter().filter(|place| place.to_check);
    assert_eq!(to_check.map(|at| at.frame).collect::<Vec<_>>(), [30, 31]);
    let told = found.warnings.join(" ");
    assert!(told.contains("Green: 2 places used here have not been checked"));
    let columns = all_columns(&session);
    let last = columns.last().unwrap();
    assert_eq!(last.name, "Centre of mass to check");
    let tracker_core::table::Cells::Text(words) = &last.cells else {
        panic!("words");
    };
    let yes: Vec<usize> = (0..FRAMES).filter(|row| words[*row] == "yes").collect();
    assert_eq!(yes, [30, 31]);
}

/// A click that is a little off would seem to be a jump.
#[test]
fn no_speed_reaches_across_a_new_click() {
    let mut project = followed(project(2, 10));
    let marks = project.objects[0].marks.values_mut();
    for mark in marks.skip(30) {
        mark.run = Some(7);
        mark.pixel.x += 12.0;
    }
    let found = found(&weighed(project));
    assert!(!found.at(30).unwrap().is_joined);
    for place in &found.places {
        let speed = place.state.velocity.unwrap().x.value;
        assert!(speed.abs() < 1.2, "{speed} in frame {}", place.frame);
    }
    let told = found.warnings.join(" ");
    assert!(told.contains("Red was clicked again"), "{told}");
}

#[test]
fn nothing_is_shown_until_every_mass_is_typed() {
    let mut session = open(project(3, 11));
    for (place, mass) in MASSES.into_iter().enumerate() {
        assert!(lacking(&session).words.contains("Type the mass of each"));
        assert!(all_columns(&session).is_empty());
        weigh(&mut session, place, Measured::new(mass, 0.0));
    }
    assert_eq!(found(&session).objects.len(), 3);
    session.undo();
    assert!(lacking(&session).words.contains("Type the mass of each"));
    session.redo();
    found(&session);

    let blue = session.objects()[2].number;
    include(&mut session, blue, false).unwrap();
    assert_eq!(found(&session).objects.len(), 2);
    let red = session.objects()[0].number;
    include(&mut session, red, false).unwrap();
    assert!(lacking(&session).words.contains("two objects or more"));
    session.undo();
    session.undo();
    assert_eq!(found(&session).objects.len(), 3);
}

/// Those are for the command line, and nobody has asked for a centre of mass.
#[test]
fn masses_that_came_with_the_project_wait_to_be_used() {
    let mut project = project(2, 12);
    for (object, mass) in project.objects.iter_mut().zip(MASSES) {
        object.mass = Some(Measured::new(mass, 0.0));
    }
    let mut session = open(project);
    assert_eq!(lacking(&session).way_out, Some(WayOut::Show));
    assert!(all_columns(&session).is_empty());
    model::keep(&mut session).unwrap();
    assert_eq!(found(&session).places.len(), FRAMES);
}

#[test]
fn objects_can_be_renamed_removed_and_started_again() {
    let mut session = weighed(project(3, 13));
    session.name_object(1, "Cart");
    assert!(all_columns(&session)[0].note.contains("Cart (300 g)"));

    session.restart_object(1);
    let why = lacking(&session);
    assert!(why.words.starts_with("Cart has no points now"), "{why:?}");
    assert!(all_columns(&session).is_empty());
    session.undo();
    found(&session);

    session.remove_object(1);
    let why = lacking(&session);
    assert!(why.words.contains("has been removed"), "{why:?}");
    assert_eq!(why.way_out, Some(WayOut::Without));
    assert!(all_columns(&session).is_empty());
    model::keep(&mut session).unwrap();
    let left = found(&session);
    assert_eq!(left.objects.len(), 2);
    assert_eq!(left.objects[1].0.name, "Blue");
    assert_eq!(left.objects[1].1.value, 0.5);

    session.remove_object(1);
    assert!(
        why_not(&session)
            .unwrap()
            .contains("two objects with points")
    );
}

/// One that is added later is not taken in without a word.
#[test]
fn another_object_stays_out_until_it_is_chosen() {
    let mut two = project(3, 14);
    let third = two.objects.pop().unwrap();
    let session = weighed(two);
    let mut project = session.project().clone();
    project.objects.push(third);
    let mut session = open(project);
    assert_eq!(found(&session).objects.len(), 2);
    session.choose_object(2);
    let note = &columns(&session, &found(&session))[0].note;
    assert!(note.contains("Blue is chosen beside the graph and is not part"));
}

#[test]
fn lengths_in_pixels_will_do() {
    let mut project = project(2, 15);
    project.calibration.scale = None;
    project.calibration.unit = String::new();
    let found = found(&weighed(project));
    let place = found.at(0).unwrap();
    let right = centre(2, 0.0).x * PIXELS_PER_METRE;
    let x = found.measured(place, Quantity::X).unwrap().value;
    assert!(
        (x - right).abs() < 5.0 * CLICK,
        "{x} {right} {}",
        found.unit
    );
}

#[test]
fn a_damaged_part_is_refused_and_kept() {
    /// As a newer version may have it.
    #[derive(Default, PartialEq, Serialize, Deserialize)]
    struct Newer {
        objects: [u32; 2],
        masses: BTreeMap<u32, Measured>,
        later: bool,
    }
    fn refuse<T: Serialize + DeserializeOwned + Default + PartialEq>(part: &T, what: &str) {
        let mut project = project(2, 16);
        project.set_part(model::KEY, part).unwrap();
        let mut session = open(project.clone());
        assert!(why_not(&session).unwrap().ends_with('.'), "{what}");
        assert!(all_columns(&session).is_empty(), "{what}");
        assert!(CentreOfMass::default().graph_lines(&session).is_empty());
        let object = session.objects()[0].clone();
        let mass = Measured::new(0.2, 0.0);
        assert!(set_mass(&mut session, &object, mass).is_err(), "{what}");
        assert!(include(&mut session, 0, false).is_err(), "{what}");
        assert_eq!(session.project(), &project, "{what}");
    }
    for (value, sigma) in [
        (1e10, 0.0),
        (0.0, 0.0),
        (-0.2, 0.0),
        (0.2, -1.0),
        (0.2, 0.3),
    ] {
        let choice = Choice {
            objects: None,
            masses: [(0, Measured::new(value, sigma))].into(),
        };
        refuse(&choice, &format!("{value} {sigma}"));
    }
    let long = Choice {
        objects: Some((0..51).collect()),
        ..Choice::default()
    };
    refuse(&long, "too many");
    let newer = Newer {
        objects: [0, 1],
        masses: BTreeMap::new(),
        later: true,
    };
    refuse(&newer, "newer");
    // An object that never was is as one that was removed.
    let mut project = project(2, 16);
    let choice = Choice {
        objects: Some([0, 99].into()),
        ..Choice::default()
    };
    project.set_part(model::KEY, &choice).unwrap();
    assert_eq!(lacking(&open(project)).way_out, Some(WayOut::Without));
}

/// Green is knocked to a stop between two frames. Each side of that is worked out by itself.
#[test]
fn a_marked_bounce_of_one_object_parts_the_speed_of_the_centre() {
    const HIT: f64 = 30.5 / RATE;
    let speed = |time: f64| if time < HIT { 1.0 } else { 0.0 };
    let mut made = project(2, 3);
    for (which, object) in made.objects.iter_mut().enumerate() {
        for mark in object.marks.values_mut() {
            let gone = if which == 1 { mark.time.min(HIT) } else { 0.0 };
            mark.pixel = Point::new(
                200.0 + gone * PIXELS_PER_METRE,
                100.0 + 100.0 * which as f64,
            );
        }
    }
    let mut session = weighed(made);
    let share = MASSES[1] / (MASSES[0] + MASSES[1]);
    let off = |session: &Session| {
        let found = Found::of(session).unwrap();
        let far = found.places.iter().filter_map(|place| {
            let vx = found.measured(place, Quantity::Vx)?;
            Some((vx.value - share * speed(place.state.time)).abs())
        });
        (far.clone().count(), far.fold(0.0, f64::max))
    };
    assert!(off(&session).1 > 0.1);
    let green = session.objects()[1].number;
    session.choose_object(1);
    assert_eq!(session.chosen_object().number, green);
    session.mark_bounce(Bounce::after(30), None).unwrap();
    // Also while another object is the chosen one.
    session.choose_object(0);
    let (count, far) = off(&session);
    assert_eq!(count, FRAMES);
    assert!(far < 1e-6, "{far}");
    let found = Found::of(&session).unwrap();
    assert!(
        found
            .warnings
            .iter()
            .any(|told| told.starts_with("Green has a marked bounce"))
    );
    session.choose_object(1);
    session.undo();
    session
        .mark_bounce(Bounce::during(30).unwrap(), None)
        .unwrap();
    assert_eq!(off(&session).0, FRAMES - 1);
    assert_eq!(Found::of(&session).unwrap().places.len(), FRAMES);
}
