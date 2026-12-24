//! A person who puts the axes where the physics needs them.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::Aim;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project};

const BOTH: [eframe::egui::Vec2; 2] = [LAPTOP_AT_200, LAPTOP];

/// Find the tool by another word than its name.
fn take_axes(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("slope");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("axes"));
}

/// Go to a box with the keyboard, which scrolls to it, and type something else there.
fn type_in(person: &mut Person<'_>, name: &str, text: &str) {
    person.tab_to(name);
    person.type_text(text);
}

/// Press a button that may have to be scrolled to.
fn press_button(person: &mut Person<'_>, name: &str) {
    person.tab_to(name);
    // It has come into sight.
    person.click(name);
}

fn degrees(person: &Person<'_>) -> f64 {
    let angle = person.session().project().calibration.angle;
    angle.to_degrees()
}

fn zero(person: &Person<'_>) -> Point {
    person.session().project().zero().place
}

/// Pixels to the metre, from the line that was drawn along the 1 m rule.
fn scale(person: &Person<'_>) -> f64 {
    let (from, to) = person.session().line().unwrap();
    from.distance(to)
}

/// What the box with this name has in it.
fn in_box(person: &Person<'_>, name: &str) -> String {
    let node = person.window.get_by_role_and_label(Role::TextInput, name);
    node.accesskit_node().value().unwrap_or_default()
}

/// The acceleration along each axis from a parabola, with what the graph and the table
/// for a spreadsheet have in their last rows.
#[derive(Debug, PartialEq)]
struct Results {
    acceleration: [f64; 2],
    label: String,
    drawn: f64,
    last: [f64; 2],
    table: String,
}

fn results(person: &mut Person<'_>) -> Results {
    let mut session = person.session().clone();
    let acceleration = [Axis::X, Axis::Y].map(|axis| {
        session.draw(tracker_app::model::Kind::Position, axis.into());
        session.set_curve(Some(Model::Parabola));
        let (_, fit) = session.fit().expect("a curve was chosen");
        fit.as_ref().expect("it fits").parameters[2].value
    });
    let session = person.session();
    let (graph, rows) = (session.graph(), &session.analysis().rows);
    let last = rows.last().unwrap().state.position;
    Results {
        acceleration,
        label: graph.label,
        drawn: graph.dots.last().unwrap().value,
        last: [last.x.value, last.y.value],
        table: session.table_text(),
    }
}

/// Everything agrees with a ball that falls along axes turned by `angle` degrees.
fn assert_all_turned(person: &mut Person<'_>, angle: f64) {
    let now = results(person);
    let turn = f64::to_radians(angle);
    let expected = [-demo::G * turn.sin(), -demo::G * turn.cos()];
    for (found, expected) in now.acceleration.into_iter().zip(expected) {
        assert!((found - expected).abs() < 0.1, "{found}, not {expected}");
    }
    let place = person.session().object().marks.values().next_back();
    let mapping = person.session().project().mapping().unwrap();
    let place = mapping.to_world(place.unwrap().pixel);
    assert!((now.last[0] - place.x).abs() < 1e-9 && (now.last[1] - place.y).abs() < 1e-9);
    assert!(now.last.contains(&now.drawn), "{now:?}");
    // The table is written with fewer digits.
    let last = now.table.lines().last().unwrap().to_owned();
    let has = |value: f64| {
        let cells = last.split(',').filter_map(|cell| cell.parse::<f64>().ok());
        cells.into_iter().any(|cell| (cell - value).abs() < 2e-3)
    };
    assert!(now.last.into_iter().all(has), "{last}: {:?}", now.last);
    assert_eq!(now.label.contains("along"), angle != 0.0, "{}", now.label);
    let left_out = "how the axes were turned is not included";
    assert!(now.table.contains(left_out), "{}", now.table);
}

#[test]
fn a_typed_angle_turns_all_results_together() {
    for size in BOTH {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let level = results(&mut person);
        assert_all_turned(&mut person, 0.0);
        take_axes(&mut person);
        assert_eq!(in_box(&person, "Angle of the axes in degrees"), "0");
        type_in(&mut person, "Angle of the axes in degrees", "-30°");
        person.press(Key::Enter);
        assert!((degrees(&person) + 30.0).abs() < 1e-9);
        assert_eq!(in_box(&person, "Angle of the axes in degrees"), "−30");
        assert!(person.sees("x is positive to the right and downwards."));
        assert!(person.sees("Anticlockwise is positive."));
        assert!(person.sees("from the bottom edge of the picture"));
        assert!(person.sees("does not include how the axes were placed or turned"));
        assert_all_turned(&mut person, -30.0);

        person.click("Undo");
        assert_eq!(results(&mut person), level);
        // The box follows.
        assert_eq!(in_box(&person, "Angle of the axes in degrees"), "0");
        person.click("Redo");
        assert_all_turned(&mut person, -30.0);
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(person.window.state().desk.session().is_some());
    }
}

#[test]
fn zero_can_be_typed_outside_the_picture_and_is_saved() {
    let folder = std::env::temp_dir().join(format!("tracker-axes-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for size in BOTH {
        let file = folder.join(format!("{}.motion", size.x));
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let first = zero(&person);
        let before = results(&mut person);
        take_axes(&mut person);
        type_in(&mut person, "Zero from the left edge", "−180");
        person.press(Key::Tab);
        assert_eq!(zero(&person), Point::new(-180.0, first.y));
        type_in(&mut person, "Zero from the top edge", "600,5");
        person.press(Key::Enter);
        assert_eq!(zero(&person), Point::new(-180.0, 600.5));
        let after = results(&mut person);
        let scale = scale(&person);
        let moved = (first.x + 180.0) / scale;
        let far = after.last[0] - before.last[0];
        assert!((far - moved).abs() < 1e-3, "{far}, not {moved}");
        // It is only counted from somewhere else.
        for (a, b) in after.acceleration.into_iter().zip(before.acceleration) {
            assert!((a - b).abs() < 1e-6, "{a} {b}");
        }

        // By real distances, in another unit.
        type_in(&mut person, "Move zero along x", "50 cm");
        person.press(Key::Enter);
        assert!(zero(&person).distance(Point::new(-180.0 + 0.5 * scale, 600.5)) < 1e-6);

        type_in(&mut person, "Angle of the axes in degrees", "-12.5");
        person.press(Key::Enter);
        press_button(&mut person, "Show a grid");
        press_button(&mut person, "Show the axes");
        person.press(Key::Escape);
        let project = person.session().project().clone();
        person.window.state_mut().desk.save_to(file.clone());
        person.wait("saving", |p| !p.session().is_unsaved());
        assert_eq!(Project::open(&file).unwrap(), project);
        let expected = results(&mut person);
        let mut again = Person::at(size);
        again.drop_file(&file);
        again.wait("the project to open", |p| p.shows_video());
        assert_eq!(results(&mut again), expected);
        take_axes(&mut again);
        assert!((degrees(&again) + 12.5).abs() < 1e-9);
        assert_eq!(zero(&again), project.zero().place);
        assert!(again.sees("Each square is "), "the grid is on show");
        assert!(again.sees("The graph and the table still use them."));
        assert!(again.window.query_by_label("Zero point").is_none());
        press_button(&mut again, "Put zero at the first point");
        assert_eq!(zero(&again), first);
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The ends of a line at this angle that keeps clear of the ball and the rule.
fn sloping(angle: f64) -> (Point, Point) {
    let (from, turn) = (Point::new(230.0, 330.0), f64::to_radians(angle));
    let to = from + Point::new(240.0 * turn.cos(), -240.0 * turn.sin());
    (from, to)
}

#[test]
fn a_line_in_the_picture_turns_the_axes() {
    for size in BOTH {
        for (line, button, expected) in [
            (4.0, "This line is level", 4.0),
            (94.0, "This line is upright", 4.0),
            (-160.0, "x goes along this line", -160.0),
        ] {
            let mut person = Person::at(size);
            graph_the_sample(&mut person);
            take_axes(&mut person);
            press_button(&mut person, "Turn them by a line");
            let (from, to) = sloping(line);
            person.drag_on_video(from, to);
            assert_eq!(degrees(&person), 0.0, "nothing turns before it is said");
            assert!(person.sees("The line is at "));
            person.click(button);
            let told = degrees(&person);
            assert!((told - expected).abs() < 0.3, "{line}: {told} at {size}");
            assert!(person.sees("The axes are turned so that"));
            assert_all_turned(&mut person, told);
            person.click("Undo");
            assert_eq!(degrees(&person), 0.0);
            assert!(!person.sees("The axes are turned so that"));
        }
    }
}

/// A ramp often starts where zero is.
#[test]
fn a_line_can_start_at_zero_without_moving_it() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let first = zero(&person);
    take_axes(&mut person);
    person.click("Turn them by a line");
    person.click_on_video(first);
    assert_eq!(zero(&person), first);
    person.click_on_video(first + Point::new(300.0, -100.0));
    person.click("x goes along this line");
    let expected = 100_f64.atan2(300.0).to_degrees();
    assert!((degrees(&person) - expected).abs() < 0.3);
    assert_eq!(person.session().project().calibration.origin, None);
}

/// No mouse at all.
#[test]
fn a_line_can_be_drawn_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("axes");
    person.press(Key::Enter);
    person.tab_to("Turn them by a line");
    person.press(Key::Enter);
    person.tab_to("Video. ");
    let (middle, from) = (Point::new(320.0, 240.0), Point::new(220.0, 330.0));
    go_to(&mut person, middle, from);
    person.press(Key::Enter);
    go_to(&mut person, from, Point::new(420.0, 310.0));
    person.press(Key::Enter);
    person.tab_to("Drawn line, last end");
    person.press_with(Modifiers::SHIFT, Key::ArrowUp);
    person.tab_to("This line is level");
    person.press(Key::Space);
    let expected = 30_f64.atan2(200.0).to_degrees();
    assert!((degrees(&person) - expected).abs() < 1e-6);
}

/// It was drawn upright, so the axes are likely meant to be as well.
#[test]
fn the_known_length_is_offered_when_it_is_almost_along_an_axis() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_axes(&mut person);
    assert!(!person.sees("away from the y axis"));
    type_in(&mut person, "Angle of the axes in degrees", "2");
    person.press(Key::Enter);
    assert!(person.sees("away from the y axis"));
    person.click("Match the known length");
    assert!(degrees(&person).abs() < 0.3, "{}", degrees(&person));
    assert!(!person.sees("away from the y axis"));
}

#[test]
fn what_cannot_be_used_is_told_and_changes_nothing() {
    for size in BOTH {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let before = person.session().revision();
        take_axes(&mut person);
        for (name, text, told) in [
            (
                "Angle of the axes in degrees",
                "up",
                "Type an angle in degrees",
            ),
            (
                "Angle of the axes in degrees",
                "400",
                "Type an angle in degrees",
            ),
            (
                "Zero from the left edge",
                "1,250",
                "1,250 could mean 1250 or 1.250.",
            ),
            (
                "Zero from the left edge",
                "99999",
                "too far from the picture",
            ),
            ("Move zero along x", "3 px", "Type a distance in m"),
        ] {
            type_in(&mut person, name, text);
            person.press(Key::Enter);
            assert!(person.sees(told), "{text} at {size}");
            // It is not scrolled away, whichever box it is about.
            person.window.run_steps(30);
            let told = person.window.get_by_label_contains(told).rect();
            let (above, below) = (person.find("Done").y, person.find("Slow motion?").y);
            assert!(
                told.top() > above && told.bottom() < below,
                "{text}: {told:?}"
            );
            assert_eq!(person.session().revision(), before, "{text}");
        }
        // Going through every box changes nothing either.
        person.tab_to("Angle of the axes in degrees");
        person.tab_to("Show the axes");
        assert_eq!(person.session().revision(), before);
        type_in(&mut person, "Angle of the axes in degrees", "45");
        person.press(Key::Escape);
        assert_eq!(person.session().revision(), before);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn hidden_axes_still_count_and_can_be_shown_again() {
    for size in BOTH {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let before = results(&mut person);
        take_axes(&mut person);
        press_button(&mut person, "Show the axes");
        let handle = |person: &Person<'_>| person.window.query_by_label("Zero point").is_some();
        assert!(!handle(&person));
        assert!(person.sees("The graph and the table still use them."));
        assert_eq!(results(&mut person), before);
        person.press(Key::Escape);
        assert!(!handle(&person), "at {size}");
        person.click("Undo");
        assert!(handle(&person), "at {size}");
    }
}

/// It takes the place of what was there, for the mouse as for the keyboard.
#[test]
fn a_box_can_be_clicked_and_typed_in() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_axes(&mut person);
    person.click("Angle of the axes in degrees");
    person.type_text("30");
    // Clicking somewhere else takes it.
    person.click("Zero from the left edge");
    assert!((degrees(&person) - 30.0).abs() < 1e-9);
    person.type_text("−12");
    person.click("Move zero along y");
    assert!((zero(&person).x + 12.0).abs() < 1e-9);
    person.type_text("0.1");
    person.click("Move zero by this much");
    let turn = 30_f64.to_radians();
    let x = -12.0 - 0.1 * scale(&person) * turn.sin();
    assert!((zero(&person).x - x).abs() < 1e-6, "{:?}", zero(&person));
}

/// What is typed is taken as the button goes down, and the button still works.
#[test]
fn a_button_can_be_clicked_straight_after_typing() {
    for size in BOTH {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_axes(&mut person);
        type_in(&mut person, "Angle of the axes in degrees", "2");
        person.click("Turn right round");
        let told = degrees(&person);
        assert!((told + 178.0).abs() < 1e-9, "{told} at {size}");
        type_in(&mut person, "Angle of the axes in degrees", "50");
        person.click("Undo");
        let told = degrees(&person);
        assert!((told + 178.0).abs() < 1e-9, "{told} at {size}");
        type_in(&mut person, "Angle of the axes in degrees", "20");
        person.click("Done");
        let told = degrees(&person);
        assert!((told - 20.0).abs() < 1e-9, "{told} at {size}");
        assert_eq!(person.session().in_hand(), None);
    }
}

/// Its lines start from zero, whichever way the axes go.
#[test]
fn a_grid_can_be_shown_and_undone() {
    for size in BOTH {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let before = results(&mut person);
        take_axes(&mut person);
        press_button(&mut person, "Show a grid");
        // 260 pixels to the metre, on a picture that is smaller at 200 %.
        let square = if size == LAPTOP { "0.2 m" } else { "0.5 m" };
        let told = format!("Each square is {square}.");
        assert!(person.sees(&told), "{told} at {size}");
        assert_eq!(results(&mut person), before);
        let part = person.session().project().clone();
        assert_eq!(part.tools.len(), 1);
        person.click("Undo");
        assert!(!person.sees("Each square is"), "at {size}");
        assert!(person.session().project().tools.is_empty());
    }
}

/// Before there is a graph the axes show only while they are in hand.
#[test]
fn the_axes_can_be_set_before_tracking() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    assert!(person.window.query_by_label("Zero point").is_none());
    take_axes(&mut person);
    person.find("Direction of the axes");
    type_in(&mut person, "Angle of the axes in degrees", "10");
    person.press(Key::Enter);
    person.press(Key::Escape);
    assert!(person.window.query_by_label("Zero point").is_none());
    assert_eq!(person.session().aim(), Aim::Length);
    assert!((degrees(&person) - 10.0).abs() < 1e-9);
}

/// An arrow that is not drawn must not be there to catch a click on the picture.
#[test]
fn axes_with_zero_out_of_sight_cannot_be_turned_by_accident() {
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    take_axes(&mut person);
    person.find("Direction of the axes");
    type_in(&mut person, "Zero from the left edge", "-60");
    person.press(Key::Enter);
    let arrow = person.window.query_by_label("Direction of the axes");
    assert!(arrow.is_none());
    person.click("Undo");
    person.find("Direction of the axes");
}

#[test]
fn zero_can_be_dragged_past_the_edge_of_the_picture() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_axes(&mut person);
    let (at, edge) = (
        person.find("Zero point"),
        person.on_screen(Point::default()),
    );
    person.drag(at, eframe::egui::pos2(edge.x - 20.0, edge.y + 60.0));
    let now = zero(&person);
    assert!(now.x < 0.0, "{now:?}");
    // It can be taken hold of again.
    let at = person.find("Zero point");
    person.drag(at, person.on_screen(Point::new(100.0, 100.0)));
    assert!(zero(&person).distance(Point::new(100.0, 100.0)) < 2.0);
    person.click("Undo");
    assert!(zero(&person).distance(now) < 1e-9);
}

#[test]
fn the_curve_on_show_goes_with_the_axes() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let chosen: Option<FitChoice> = person.session().object().fit;
    take_axes(&mut person);
    type_in(&mut person, "Angle of the axes in degrees", "180");
    person.press(Key::Enter);
    person.click("Done");
    assert_eq!(person.session().object().fit, chosen);
    let (_, fit) = person.session().fit().unwrap();
    let down = fit.as_ref().unwrap().parameters[2].value;
    // y points down now, so falling is positive.
    assert!((down - demo::G).abs() < 0.05, "{down}");
}
