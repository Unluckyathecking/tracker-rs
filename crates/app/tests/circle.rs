//! A person with the circle.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::f64::consts::TAU;
use std::sync::Arc;
use tracker_app::model::{Aim, Session, Step};
use tracker_app::native::Native;
use tracker_app::tools;
use tracker_app::ui::{Plugin, Window};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

const CENTRE: Point = Point::new(320.0, 240.0);
const RADIUS: f64 = 150.0;

fn round(count: usize) -> Vec<Point> {
    let turn = |k: usize| 0.2 + TAU * k as f64 / count as f64;
    (0..count)
        .map(|k| CENTRE + Point::new(RADIUS, 0.0).rotated(turn(k)))
        .collect()
}

fn take_circle(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("circle");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("circle"));
}

/// How many points it has, as they are saved.
fn count(session: &Session) -> usize {
    let part = session.project().tools.get("circle");
    part.map_or(0, |part| part["clicks"].as_array().unwrap().len())
}

/// Scroll the panel until a control is all in sight, as with a wheel over the panel.
fn bring(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
}

fn press(person: &mut Person<'_>, name: &str) {
    bring(person, name);
    person.click(name);
    // Nobody presses the next button in the same half second.
    person.window.run_steps(4);
}

#[test]
fn a_circle_is_clicked_read_undone_and_left() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_circle(&mut person);
        let places = round(6);
        for (k, at) in places.iter().enumerate() {
            assert_eq!(count(person.session()), k, "at {size}");
            person.click_on_video(*at);
        }
        assert_eq!(count(person.session()), 6, "at {size}");
        assert!(
            person.sees("Radius = ") && person.sees("Centre: x = "),
            "at {size}"
        );
        assert!(person.sees("The points go 300° round it"), "at {size}");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(count(person.session()), 5);
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(count(person.session()), 6);

        press(&mut person, "Remove the last point");
        assert_eq!(count(person.session()), 5);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(person.session().step(), Step::Graph);
        assert_eq!(count(person.session()), 5);
        // It can be taken away for good.
        take_circle(&mut person);
        press(&mut person, "Delete the circle");
        assert!(!person.session().project().tools.contains_key("circle"));
        assert!(person.sees("Click at least 3 points"), "at {size}");
        // And another one begun at once.
        person.click_on_video(places[0]);
        assert_eq!(count(person.session()), 1);
    }
}

#[test]
fn a_message_goes_when_its_reason_has_gone() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take_circle(&mut person);
    for at in round(50) {
        person.click_on_video(at);
    }
    assert!(!person.sees("There is no room"));
    person.click_on_video(CENTRE);
    assert!(person.sees("There is no room for more points."));
    // It stays until something changes.
    person.window.run_steps(4);
    assert!(person.sees("There is no room for more points."));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(count(person.session()), 49);
    assert!(!person.sees("There is no room"));
}

/// Points close to each other have to be possible in a small window too.
#[test]
fn points_that_are_there_do_not_take_the_clicks_beside_them() {
    let mut person = Person::at(SMALLEST);
    open_sample(&mut person);
    take_circle(&mut person);
    let mut places = round(12);
    places.push(places[0] + Point::new(6.0, 6.0));
    for at in &places {
        person.click_on_video(*at);
    }
    assert_eq!(count(person.session()), places.len());
}

#[test]
fn a_point_is_dragged_once_the_points_are_to_be_moved() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_circle(&mut person);
        let places = round(4);
        for at in &places {
            person.click_on_video(*at);
        }
        let before = person.session().project().clone();
        press(&mut person, "Move the points");
        let to = places[1] + Point::new(-60.0, 40.0);
        person.drag_on_video(places[1], to);
        let part = &person.session().project().tools["circle"]["clicks"][1];
        let x = part["x"].as_f64().unwrap();
        assert!((x - to.x).abs() < 3.0, "{x} for {to:?} at {size}");
        assert_eq!(count(person.session()), 4);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(*person.session().project(), before);
        press(&mut person, "Add more points");
        person.click_on_video(CENTRE + Point::new(0.0, RADIUS));
        assert_eq!(count(person.session()), 5);
    }
}

/// No mouse at all.
#[test]
fn a_circle_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_circle(&mut person);
        person.tab_to("Video. ");
        let mut from = CENTRE;
        for at in round(4) {
            go_to(&mut person, from, at);
            person.press(Key::Enter);
            from = at;
        }
        assert_eq!(count(person.session()), 4);

        person.tab_to("Put the zero at the centre");
        person.press(Key::Enter);
        let origin = person.session().project().calibration.origin.unwrap();
        assert!(origin.distance(CENTRE) < 2.0, "{origin:?}");
        assert!(person.sees("The axes count from this centre."));

        person.tab_to("Real radius of the circle");
        person.type_text("30 cm");
        assert!(
            person.sees("It takes the place of your line of 1 m."),
            "at {size}"
        );
        person.press(Key::Enter);
        let calibration = &person.session().project().calibration;
        assert_eq!(calibration.unit(), "cm");
        let Some(Scale::Line { a, b, length }) = calibration.scale else {
            panic!("{calibration:?}");
        };
        let radius = length_of(person.session());
        assert!((radius - 30.0).abs() < 0.3, "{radius}");
        assert!((length / a.distance(b) - 30.0 / RADIUS).abs() < 0.01);
        // It stays in use, to look at what has become of the numbers.
        assert_eq!(person.session().in_hand(), Some("circle"));
        assert!(person.sees("Radius = 30"));

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().calibration.unit(), "m");
        assert!(person.session().project().calibration.origin.is_some());
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().project().calibration.origin.is_none());

        person.tab_to("Move the points");
        person.press(Key::Space);
        person.tab_to("Circle, point 2");
        let before = person.session().project().clone();
        person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
        assert_ne!(*person.session().project(), before);
        person.press(Key::Escape);
        if person.session().in_hand().is_some() {
            person.press(Key::Escape);
        }
        assert_eq!(person.session().in_hand(), None);
    }
}

/// The radius of the circle that was clicked, from the scale alone.
fn length_of(session: &Session) -> f64 {
    let mapping = session.project().mapping().unwrap();
    let edge = CENTRE + Point::new(RADIUS, 0.0);
    mapping.to_world(edge).distance(mapping.to_world(CENTRE))
}

#[test]
fn the_path_of_an_object_gives_a_circle_or_a_reason() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_circle(&mut person);
        let object = person.session().chosen_object().name.clone();
        let path = format!("Path of {object}");
        let node = person.window.get_by_label(&path);
        assert!(node.accesskit_node().is_disabled(), "it has no points yet");

        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_circle(&mut person);
        press(&mut person, &path);
        // Something thrown does not go round a circle.
        assert!(
            person.sees("These points are not on a circle."),
            "at {size}"
        );
        assert!(person.sees("Radius = about"), "at {size}");
        // A click on the video does nothing now.
        let before = person.session().project().clone();
        person.click_on_video(CENTRE);
        assert_eq!(*person.session().project(), before);
        press(&mut person, "Stop at this frame");
        let part = &person.session().project().tools["circle"]["part"];
        assert_eq!(part[1].as_u64().unwrap() as usize, person.session().frame());
        press(&mut person, "All of the path");
        press(&mut person, "Points I click");
        assert!(person.sees("Click at least 3 points"), "at {size}");
        // Without any points of its own, there is nothing left to keep.
        assert!(!person.session().project().tools.contains_key("circle"));
    }
}

#[test]
fn it_is_saved_with_the_project_and_a_damaged_one_is_refused_in_words() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("wheel.motion");
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    take_circle(&mut person);
    for at in round(5) {
        person.click_on_video(at);
    }
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);

    let text = std::fs::read_to_string(&file).unwrap();
    // The first number after the name of the clicks.
    let clicks = text.find("\"clicks\"").unwrap();
    let from = clicks + text[clicks..].find("\"x\"").unwrap() + 4;
    let to = from + text[from..].find([',', '}']).unwrap();
    std::fs::write(&file, format!("{} 1e9{}", &text[..from], &text[to..])).unwrap();
    let damaged = Project::open(&file).unwrap().tools["circle"].clone();
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&file);
    person.wait("the clip to open", |p| p.shows_video());
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("circle");
    assert!(person.sees("The circle in this project makes no sense, so it is not shown."));
    // Enter passes it over, for another tool that has to do with circles.
    person.press(Key::Enter);
    assert_ne!(person.session().in_hand(), Some("circle"));
    // Whatever it was, it is not thrown away.
    assert_eq!(person.session().project().tools["circle"], damaged);
}

fn others() -> Vec<Box<dyn Plugin>> {
    let mut all = tools::all();
    all.retain(|tool| tool.key() != "circle");
    all
}

/// The tool that Enter takes for these words.
fn led_to(person: &mut Person<'_>, words: &str) -> Option<&'static str> {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(words);
    person.press(Key::Enter);
    let taken = person.session().in_hand();
    person.press(Key::Escape);
    if person.session().in_hand().is_some() || taken.is_none() {
        person.press(Key::Escape);
    }
    taken
}

#[test]
fn its_words_lead_to_it_and_every_other_word_leads_where_it_did() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    for word in ["circle", "radius", "centre", "center", "diameter"] {
        assert_eq!(led_to(&mut person, word), Some("circle"), "for {word}");
    }
    let engine = Box::new(Native::new(Arc::new(|| {})));
    let mut before = Person::at_window(0.25, LAPTOP, Window::with_tools(engine, others));
    graph_the_sample(&mut before);
    let all = others();
    let mut words: Vec<&str> = all
        .iter()
        .flat_map(|tool| tool.search().split(' ').chain([tool.name()]))
        .collect();
    words.sort_unstable();
    words.dedup();
    assert!(words.len() > 50);
    for word in words {
        let (now, then) = (led_to(&mut person, word), led_to(&mut before, word));
        // Words that it shares with a tool that cannot be used yet are its own until then.
        let shared = ["center", "diameter"].contains(&word);
        let is_free = shared && then.is_none() && now == Some("circle");
        // A tool's whole name comes before the words of others.
        let is_name = word == "circle" && now == Some("circle");
        assert!(
            now == then || is_free || is_name,
            "{now:?}, not {then:?}, for {word}"
        );
    }
    // Once there are two objects, they have a centre of mass.
    for person in [&mut person, &mut before] {
        person.click("Add another object");
        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_eq!(led_to(person, "center"), Some("centre_of_mass"));
    }
}
