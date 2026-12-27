//! A person who measures how something turns about a point.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::{Aim, Session};
use tracker_core::geom::Point;
use tracker_core::project::Project;
use tracker_core::table::Column;

/// Below the throw, so that the ball goes round it by less than a turn.
const PIVOT: Point = Point::new(330.0, 400.0);

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

/// Of the turning tool, whichever unit it is in.
fn column(session: &Session, name: &str) -> Column {
    let mut columns = session.tool_columns().iter();
    let column = columns.find(|column| column.name.trim_end_matches(" in degrees") == name);
    column.expect("the tool has a column").clone()
}

/// The angle in the first row, in the unit of the column.
fn first(session: &Session) -> f64 {
    let angle = column(session, "Angle about the point").value(0).unwrap();
    assert!(angle.half().is_some_and(|half| half > 0.0));
    angle.value()
}

/// Where the first mark is from there, in degrees. The camera is level and faces it.
fn truth(session: &Session, pivot: Point) -> f64 {
    let mark = session.object().marks.values().next().unwrap();
    let to = mark.pixel - pivot;
    (-to.y).atan2(to.x).to_degrees()
}

/// Find it by another word than its name.
fn take_it(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("angular");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("turning"));
}

#[test]
fn a_point_is_clicked_read_undone_and_left() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        take_it(&mut person);
        assert!(person.sees("Click the point on the video"), "at {size}");
        assert!(person.session().tool_columns().is_empty());

        person.click_on_video(PIVOT);
        let session = person.session();
        assert!((first(session) - truth(session, PIVOT)).abs() < 0.5);
        assert_eq!(session.tool_columns().len(), 3);
        assert!(person.sees("Angle θ: "), "at {size}");
        assert!(person.sees("Angular velocity ω: "), "at {size}");
        assert!(person.sees("Angular acceleration α: "), "at {size}");
        assert!(person.sees("once the object has gone all the way round"));
        person.window.get_by_label("Small graph of θ against time");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().tool_columns().is_empty());
        assert!(!person.session().object().marks.is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().tool_columns().len(), 3);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(person.session().tool_columns().len(), 3);
    }
}

/// The first things in the panel are in sight without scrolling, in every window.
#[test]
fn the_angle_is_in_sight_in_every_window() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        take_it(&mut person);
        person.click_on_video(PIVOT);
        let angle = person.window.get_by_label_contains("Angle θ: ").rect();
        let play = person.window.get_by_label("Play").rect();
        let all = person.window.ctx.content_rect();
        assert!(all.contains_rect(angle), "{angle:?} at {size}");
        assert!(
            angle.bottom() <= play.top() || angle.left() >= play.right(),
            "{angle:?} under {play:?} at {size}"
        );
    }
}

#[test]
fn degrees_become_radians_and_back() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_it(&mut person);
        person.click_on_video(PIVOT);
        let degrees = first(person.session());
        person.click("Radians");
        let radians = first(person.session());
        assert!((radians.to_degrees() - degrees).abs() < 1e-9);
        let unit = |name| column(person.session(), name).unit;
        assert_eq!(unit("Angular velocity"), "rad s⁻¹");
        assert!(person.sees("rad\u{a0}s⁻¹"));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(first(person.session()), degrees);
    }
}

/// A formula has the name of a column in it and not its unit. It must not go on with numbers
/// that are 57 times as large.
#[test]
fn a_formula_for_one_unit_stops_in_the_other() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_it(&mut person);
    person.click_on_video(PIVOT);
    person.click("Radians");
    person.press(Key::Escape);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("formula");
    person.press(Key::Enter);
    for text in ["Rim speed", "m/s", "Angular_velocity*0.15"] {
        person.type_text(text);
        person.press(Key::Tab);
    }
    person.press_with(Modifiers::SHIFT, Key::Tab);
    person.press(Key::Enter);
    let speed = |session: &Session| column(session, "Rim speed").value(20).map(|v| v.value());
    let turning = column(person.session(), "Angular velocity").value(20);
    let right = turning.unwrap().value() * 0.15;
    assert!((speed(person.session()).unwrap() - right).abs() < 1e-9);

    take_it(&mut person);
    person.click("Degrees");
    assert_eq!(speed(person.session()), None);
    person.press(Key::Escape);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("formula");
    person.press(Key::Enter);
    assert!(person.sees("There is nothing called Angular_velocity."));
    person.press(Key::Escape);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(speed(person.session()), Some(right));
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_it(&mut person);
    person.tab_to("Video. ");
    go_to(&mut person, Point::new(320.0, 240.0), PIVOT);
    person.press(Key::Enter);
    let before = first(person.session());
    assert!((before - truth(person.session(), PIVOT)).abs() < 0.5);

    // The point can be moved, and all of that is one step to undo.
    person.tab_to("Point it turns about");
    for _ in 0..3 {
        person.press_with(Modifiers::SHIFT, Key::ArrowUp);
    }
    let moved = PIVOT - Point::new(0.0, 30.0);
    let after = first(person.session());
    assert!((after - truth(person.session(), moved)).abs() < 0.5);
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(first(person.session()), before);

    take_it(&mut person);
    person.tab_to("Radians");
    person.press(Key::Space);
    assert!((first(person.session()).to_degrees() - before).abs() < 1e-9);
}

#[test]
fn the_point_can_be_dragged() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_it(&mut person);
        person.click_on_video(PIVOT);
        let before = first(person.session());
        let moved = PIVOT - Point::new(60.0, 0.0);
        person.drag_on_video(PIVOT, moved);
        let off = first(person.session()) - truth(person.session(), moved);
        assert!(off.abs() < 1.0, "{off} at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(first(person.session()), before, "at {size}");
    }
}

/// The axes begin where the object does, and nobody means that.
#[test]
fn the_origin_can_be_chosen_from_the_menu() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        take_it(&mut person);
        person.click("Point to turn about");
        person.click("Origin of the axes");
        assert_eq!(person.session().tool_columns().len(), 3, "at {size}");
        assert!(person.sees("where the first object started"));
        assert!(person.sees("too close to the point here"));
        assert_eq!(
            column(person.session(), "Angle about the point").value(0),
            None
        );
        // And be taken away again.
        person.click("Point to turn about");
        person.click("Nothing");
        assert!(person.session().tool_columns().is_empty());
    }
}

#[test]
fn a_click_on_the_small_graph_goes_to_that_frame() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    take_it(&mut person);
    person.click_on_video(PIVOT);
    person.click("ω");
    let graph = person.window.get_by_label("Small graph of ω against time");
    let middle = graph.rect().center();
    person.click_at(middle);
    let (frame, last) = (person.session().frame(), person.session().clip.last());
    assert!(frame > last / 4 && frame < last * 3 / 4, "{frame}");
}

#[test]
fn it_is_saved_with_the_project_and_put_in_the_table() {
    let folder = std::env::temp_dir().join(format!("tracker-turning-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_it(&mut person);
    person.click_on_video(PIVOT);
    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());

    let text = std::fs::read_to_string(&table).unwrap();
    let head = text.lines().next().unwrap();
    for name in ["θ / °", "± θ / °", "ω / ° s⁻¹", "α / ° s⁻²"] {
        assert!(head.contains(name), "{name}: {head}");
    }
    assert!(text.contains("angles are about a point clicked at"));
    assert!(text.contains("a camera that did not face the turning squarely"));
    let saved = Project::open(&file).unwrap();
    assert_eq!(saved, project);
    assert_eq!(saved.tools.len(), 1);
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The point can be chosen first, and the panel says what is still to do.
#[test]
fn without_points_it_says_what_to_do() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_it(&mut person);
        person.click_on_video(PIVOT);
        assert!(person.sees("Follow the object, and its angles come here"));
        assert!(!person.sees("Graph of"));
    }
}
