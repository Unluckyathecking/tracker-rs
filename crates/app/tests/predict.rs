//! A person who says how the ball should move, and compares that with how it did.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Pos2, Role, Shape, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use serde::Deserialize;
use tracker_app::model::{Aim, Kind, Way};
use tracker_core::demo;
use tracker_core::geom::Point;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const FITS: &str = "That does not prove the model";
const MISSES: &str = "which is more than the ± can explain";

fn take_model(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("predict");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("predict"));
}

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

/// Whether a label says this, in sight or not.
fn says(person: &Person<'_>, words: &str) -> bool {
    let has = |text: String| text.replace('\u{a0}', " ").contains(words);
    let all = person
        .window
        .query_all_by(|node| node.role() == Role::Label && node.value().is_some_and(has));
    all.count() > 0
}

/// The lines of text end inside the window, whatever wide thing is among them.
fn assert_nothing_is_cut_off(person: &Person<'_>, size: Vec2) {
    let labels = person.window.query_all_by_role(Role::Label);
    for label in labels {
        let right = label.rect().right();
        assert!(right <= size.x, "{:?} to {right} at {size}", label.value());
    }
}

/// How many dashes there are of the line on the graph and of that on the video.
fn dashes(person: &Person<'_>) -> [usize; 2] {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .query_by(|node| node.label().is_some_and(is_graph))
        .map(|node| node.rect());
    let mut found = [0, 0];
    for shape in &person.window.output().shapes {
        let Shape::LineSegment { points, stroke } = &shape.shape else {
            continue;
        };
        if points[0].distance(points[1]) > 7.01 {
            continue;
        }
        if stroke.width == 1.8 && graph.is_some_and(|graph| graph.expand(4.0).contains(points[0])) {
            found[0] += 1;
        } else if [2.0, 1.3].contains(&stroke.width) {
            found[1] += 1;
        }
    }
    found
}

/// Where the name of the model is on the video, which is left of the graph.
fn name_on_video(person: &Person<'_>) -> Pos2 {
    let shapes = person.window.output().shapes.iter();
    let names = shapes.filter_map(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == "Model" => Some(text.pos),
        _ => None,
    });
    let video = person.on_screen(Point::new(0.0, 0.0)).y;
    let is_on_video = |at: &Pos2| at.y > video - 1.0;
    names
        .filter(is_on_video)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("it has its name")
}

/// What a project file has of a model.
#[derive(Default, Deserialize)]
struct Saved {
    all: Vec<Made>,
}

#[derive(Deserialize)]
struct Made {
    formulas: [String; 2],
    numbers: Vec<Number>,
}

#[derive(Deserialize)]
struct Number {
    name: String,
    value: f64,
}

fn made(person: &Person<'_>) -> Made {
    let mut saved: Saved = person.session().part("predict").unwrap();
    saved.all.remove(0)
}

fn numbers(person: &Person<'_>) -> Vec<(String, f64)> {
    let numbers = made(person).numbers.into_iter();
    numbers.map(|number| (number.name, number.value)).collect()
}

#[test]
fn a_throw_is_drawn_beside_the_points_and_stays() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        let table = person.session().table_text();
        take_model(&mut person);
        assert_eq!(dashes(&person), [0, 0]);
        person.click("Throw");
        assert!(
            says(
                &person,
                "The model is within the ± of the points and the start: x at "
            ),
            "{size}"
        );
        assert!(says(&person, FITS), "{size}");
        assert_nothing_is_cut_off(&person, size);
        let [graph, video] = dashes(&person);
        assert!(graph > 10 && video > 10, "{graph} and {video} at {size}");
        for (kind, way) in [
            (Kind::Velocity, Way::Overall),
            (Kind::Acceleration, Way::Up),
        ] {
            draw(&mut person, kind, way);
            assert!(dashes(&person)[0] > 5, "{kind:?} at {size}");
        }
        assert_eq!(person.session().table_text(), table);

        // It stays when the tool is put away, and goes with an undo.
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        let [graph, video] = dashes(&person);
        assert!(graph > 5 && video > 10, "{graph} and {video} at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(dashes(&person), [0, 0]);
    }
}

#[test]
fn a_wrong_model_is_changed_until_it_fits() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_model(&mut person);
    person.click("Constant speed");
    assert!(says(&person, MISSES));
    // It has left the picture by now, so its name is at the line and not at the ball.
    let ball = person.on_screen(demo::pixel(demo::time(person.session().frame())));
    assert!(name_on_video(&person).distance(ball) > 100.0);

    // Without a mouse: gravity is put into the formula.
    let steps = |person: &Person<'_>| person.session().revision();
    let before = steps(&person);
    person.tab_to("y =");
    person.press(Key::End);
    person.type_text(" - 0.5*g*(t - t0)^2");
    assert_eq!(steps(&person), before);
    person.press(Key::Enter);
    assert_eq!(numbers(&person), [("g".to_owned(), 9.81)]);
    assert!(says(&person, FITS));

    // On the moon it would not have come down so soon.
    person.tab_to("g =");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("1,62");
    person.press(Key::Enter);
    assert_eq!(numbers(&person), [("g".to_owned(), 1.62)]);
    assert!(says(&person, MISSES));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(numbers(&person), [("g".to_owned(), demo::G)]);
    assert!(says(&person, FITS));
}

#[test]
fn a_number_is_dragged_in_one_step_to_undo() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_model(&mut person);
    person.click("Throw");
    let boxes = person.window.query_all_by_role(Role::SpinButton);
    let g = boxes.map(|node| node.rect().center()).next().unwrap();
    person.drag_slowly(g, g + eframe::egui::vec2(60.0, 0.0));
    let [(_, now)] = &numbers(&person)[..] else {
        panic!();
    };
    assert!(*now > 9.9, "{now}");
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(numbers(&person), [("g".to_owned(), demo::G)]);
}

#[test]
fn a_wrong_formula_is_told_and_the_last_one_stays() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_model(&mut person);
    person.click("Throw");
    let before = person.session().project().clone();
    person.tab_to("x =");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("x + 1");
    person.press(Key::Enter);
    assert!(says(&person, "can only use the time t, not x"));
    assert!(says(
        &person,
        "The last formulas that worked are still drawn."
    ));
    assert_eq!(person.session().project(), &before);
    assert!(dashes(&person)[1] > 10);
    // The keyboard is back in the box, at the fault.
    person.press(Key::Delete);
    person.type_text("x0");
    person.press(Key::Enter);
    assert!(!says(&person, "can only use the time t, not x"));
    assert_eq!(made(&person).formulas[0], "x0 + 1");

    // A number that is none leaves the old one, with a word on it.
    person.tab_to("g =");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("ten");
    person.press(Key::Enter);
    assert!(says(&person, "That is not a number"));
    assert_eq!(numbers(&person), [("g".to_owned(), demo::G)]);
}

#[test]
fn forces_are_worked_out_and_it_says_how_well() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_model(&mut person);
    person.click("Throw");
    person.click("What the formulas give");
    person.click("Formulas for the force");
    let names: Vec<String> = numbers(&person).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["m", "g"]);
    assert!(says(&person, FITS));
    assert!(says(
        &person,
        "It is worked out in small steps, which put it out by less than 0.000001 m."
    ));
}

#[test]
fn it_is_saved_with_the_project_and_not_in_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let table = folder.path().join("throw.csv");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    // One saved without a model opens as before.
    let old = person.session().project().clone();
    assert!(old.tools.is_empty());
    take_model(&mut person);
    person.click("Pendulum");
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(!text.to_lowercase().contains("model"), "{text}");
}

#[test]
fn it_waits_for_a_graph_and_a_length() {
    let mut person = Person::at(LAPTOP);
    person::sample::open_sample(&mut person);
    person.click("Tools");
    person.type_text("predict");
    assert!(says(&person, "Go to the graph first."));
}

/// Points move with the axes, and numbers that somebody typed don't.
#[test]
fn it_says_when_the_axes_have_moved_under_typed_numbers() {
    const OLD: &str = "The points have moved and those numbers have not";
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_model(&mut person);
        person.click("Throw");
        let turn = |person: &mut Person<'_>, angle: f64| {
            let desk = &mut person.window.state_mut().desk;
            let session = desk.session_mut().unwrap();
            session.turn_axes(angle);
            session.settle();
            person.look();
        };
        const TURNED: &str = "These formulas take y as straight up";
        assert!(!says(&person, TURNED));
        turn(&mut person, 0.2);
        assert!(says(&person, TURNED) && !says(&person, OLD), "{size}");
        turn(&mut person, 0.0);
        assert!(says(&person, FITS), "{size}");
        person.tab_to("vx0 =");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("1.5");
        person.press(Key::Enter);
        assert!(!says(&person, OLD), "{size}");
        turn(&mut person, 0.2);
        assert!(says(&person, OLD), "{size}");
        assert_nothing_is_cut_off(&person, size);
        person.tab_to("The numbers are right");
        person.press(Key::Enter);
        assert!(!says(&person, OLD), "{size}");
    }
}

/// Under the verdict, the notes and the menus they were far down a panel of a few lines.
#[test]
fn the_first_number_is_in_sight_in_a_low_window() {
    for size in [SMALLEST, LAPTOP_AT_200] {
        for (model, number) in [("Throw", "g ="), ("Constant speed", "t0 =")] {
            let mut person = Person::at(size);
            graph_the_sample(&mut person);
            take_model(&mut person);
            person.window.get_by_label(model).scroll_to_me();
            person.look();
            person.click(model);
            let play = person.window.get_by_label("Play").rect();
            let all = person.window.query_all_by_label(number);
            let boxes: Vec<_> = all
                .filter(|n| n.accesskit_node().role() == Role::SpinButton)
                .collect();
            let there = boxes.first().expect("a box").rect();
            assert!(there.bottom() < play.top(), "{model}: {there:?} at {size}");
        }
    }
}
