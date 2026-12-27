//! The line of known length, once it has been drawn.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, PointerButton, vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Step, Unit};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

const MIDDLE: &str = "Middle of the line";
const NUMBER: &str = "Change the length, 1 m";

/// The acceleration of the ball, in units of the right one.
fn share_of_gravity(person: &Person<'_>) -> f64 {
    let fit = person.session().fit().expect("a curve was chosen").1;
    fit.as_ref().unwrap().parameters[2].value / -demo::G
}

fn is_near(a: f64, b: f64) -> bool {
    (a / b - 1.0).abs() < 0.02
}

fn line(person: &Person<'_>) -> (Point, Point) {
    person.session().line().unwrap()
}

fn graph_at(size: eframe::egui::Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    person.click("Parabola");
    assert!(is_near(share_of_gravity(&person), 1.0));
    person
}

#[test]
fn the_number_on_the_line_opens_the_box_for_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_at(size);
        person.click(NUMBER);
        assert_eq!(person.session().step(), Step::Length);
        // It takes the place of what the box says.
        person.type_text("200 cm");
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Graph);
        assert!(is_near(share_of_gravity(&person), 200.0), "at {size}");
        person.find("Change the length, 200 cm");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(is_near(share_of_gravity(&person), 1.0), "at {size}");
        person.find(NUMBER);
    }
}

#[test]
fn the_middle_moves_the_line_and_changes_no_results() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_at(size);
        let (before, g) = (line(&person), share_of_gravity(&person));
        let from = person.find(MIDDLE);
        person.drag(from, from + vec2(40.0, 10.0));
        let after = line(&person);
        let by = after.0 - before.0;
        assert!(by.x > 20.0 && by.y > 4.0, "{by:?} at {size}");
        assert!((after.1 - before.1).distance(by) < 1e-3, "at {size}");
        assert!((share_of_gravity(&person) / g - 1.0).abs() < 1e-6);
        assert_eq!(person.session().step(), Step::Graph);
        // Each movement is a step of its own to undo.
        let from = person.find(MIDDLE);
        person.drag(from, from + vec2(40.0, 10.0));
        assert_ne!(line(&person), after);
        person.click("Undo");
        assert_eq!(line(&person), after);
        person.click("Undo");
        assert_eq!(line(&person), before);
    }
}

/// A wrong scale is mostly noticed on the graph.
#[test]
fn an_end_can_be_moved_beside_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_at(size);
        let (end, middle) = (person.find("Second end of the line"), person.find(MIDDLE));
        person.drag(end, middle);
        // Half the line is a metre now, so everything is twice as long.
        let g = share_of_gravity(&person);
        assert!(is_near(g, 2.0), "{g} at {size}");
        person.find(NUMBER);
        person.click("Undo");
        assert!(is_near(share_of_gravity(&person), 1.0), "at {size}");
    }
}

#[test]
fn the_keyboard_can_do_all_of_it() {
    let mut person = graph_at(LAPTOP);
    let before = line(&person);
    person.tab_to(MIDDLE);
    person.press(Key::ArrowRight);
    person.press_with(Modifiers::SHIFT, Key::ArrowUp);
    let by = Point::new(1.0, -10.0);
    assert!((line(&person).0 - before.0).distance(by) < 1e-3);
    assert!((line(&person).1 - before.1).distance(by) < 1e-3);
    person.tab_to("Second end of the line");
    person.press(Key::ArrowUp);
    let longer = |(a, b): (Point, Point)| a.distance(b);
    assert!((longer(line(&person)) - longer(before) - 1.0).abs() < 1e-3);

    person.tab_to("Change the length");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Length);
    person.type_text("2");
    person.press(Key::Enter);
    assert!(is_near(share_of_gravity(&person), 2.0));
}

#[test]
fn the_line_can_be_hidden_and_still_be_changed() {
    let file = std::env::temp_dir().join(format!("tracker-line-{}.motion", std::process::id()));
    for size in [LAPTOP_AT_200, LAPTOP] {
        let shows = |person: &Person<'_>| {
            let has = |name| person.window.query_by_label(name).is_some();
            assert_eq!(has(MIDDLE), has(NUMBER));
            has(MIDDLE)
        };
        let mut person = graph_at(size);
        assert!(shows(&person));
        person.click("Menu");
        person.click("Show the length line");
        person.press(Key::Escape);
        assert!(!shows(&person), "at {size}");
        assert!(is_near(share_of_gravity(&person), 1.0));

        person.window.state_mut().desk.save_to(file.clone());
        person.wait("saving", |p| !p.session().is_unsaved());
        let mut again = Person::at(size);
        again.drop_file(&file);
        again.wait("the project to open", |p| p.shows_video());
        assert!(!shows(&again), "at {size}");
        // It has to be seen to be changed.
        again.click("Step: Length, done");
        assert!(shows(&again), "at {size}");

        person.click("Undo");
        assert!(shows(&person), "at {size}");
    }
    std::fs::remove_file(&file).unwrap();
}

/// A place on the line, as a part of the way along it.
fn along(person: &Person<'_>, part: f64) -> Point {
    let (a, b) = line(person);
    a + (b - a) * part
}

fn moved(before: (Point, Point), after: (Point, Point), by: Point) -> bool {
    let is_right = |a: Point, b: Point| (b - a).distance(by) < 0.01;
    is_right(before.0, after.0) && is_right(before.1, after.1)
}

/// A new line begins only away from the one there is.
#[test]
fn a_drag_on_the_line_moves_all_of_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = graph_at(size);
        person.click(NUMBER);
        let (before, by) = (line(&person), Point::new(60.0, 10.0));
        let from = along(&person, 0.25);
        person.drag_on_video(from, from + by);
        let after = line(&person);
        assert!(moved(before, after, by), "{after:?} at {size}");
        assert!(!person.session().is_drafting());
        assert!(is_near(share_of_gravity(&person), 1.0));
        person.drag_on_video(from + by, from + by + by);
        person.click("Undo");
        assert_eq!(line(&person), after);
        person.click("Undo");
        assert_eq!(line(&person), before);

        // On a slow computer the last movement comes with the release.
        let (start, end) = (person.on_screen(from), person.on_screen(from + by));
        person.drag_heard_late(start, end);
        let after = line(&person);
        assert!(moved(before, after, by), "{after:?} at {size}");
        person.click("Undo");

        let from = from + Point::new(100.0, 0.0);
        person.drag_on_video(from, from + by);
        assert!(person.session().is_drafting(), "at {size}");
        assert!(line(&person).0.distance(from) < 0.01);
        // The length in use is not that of the new line.
        assert!(person.window.query_by_label(NUMBER).is_none());
    }
}

/// The pointer can go further than the line, which then waits for it.
#[test]
fn the_line_stays_under_the_pointer_at_the_edge() {
    let mut person = graph_at(LAPTOP);
    person.click(NUMBER);
    let (before, from) = (line(&person), along(&person, 0.25));
    let by = Point::new(10.0, 0.0);
    let button = |person: &Person<'_>, at, pressed| Event::PointerButton {
        pos: person.on_screen(at),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let events = [
        Event::PointerMoved(person.on_screen(from)),
        button(&person, from, true),
        Event::PointerMoved(person.on_screen(from - Point::new(100.0, 0.0))),
        Event::PointerMoved(person.on_screen(from + by)),
        button(&person, from + by, false),
    ];
    for event in events {
        person.window.event(event);
        person.window.step();
    }
    person.look();
    let after = line(&person);
    assert!(moved(before, after, by), "{after:?}");
}

#[test]
fn without_a_line_there_is_none_to_hide() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Menu");
    person.find("Save project");
    let tick = "Show the length line";
    assert!(person.window.query_by_label(tick).is_none());
    person.press(Key::Escape);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click("Menu");
    person.find(tick);
}

/// The words above the video need less room once the new line has begun, so the picture
/// gets larger. That must wait until the button is let go.
#[test]
fn a_new_line_goes_from_where_the_button_went_down_to_where_it_was_let_go() {
    let aside = Point::new(120.0, 0.0);
    let (from, to) = (RULE.0 + aside, RULE.1 + aside);
    for size in [LAPTOP_AT_200, LAPTOP] {
        for heard_late in [false, true] {
            let mut person = Person::at(size);
            // Beside a graph there is more to say, and it takes three lines.
            graph_the_sample(&mut person);
            person.click(NUMBER);
            person.type_text("0.125");
            person.press(Key::Enter);
            person.click("Step: Length, done");
            person.click("Unit of length");
            person.click("cm");
            assert!(person.sees("0.125 m becomes 0.125 cm. Is that right?"));
            let (start, end) = (person.on_screen(from), person.on_screen(to));
            if heard_late {
                person.drag_heard_late(start, end);
            } else {
                person.drag(start, end);
            }
            assert!(person.session().is_drafting());
            let (a, b) = line(&person);
            assert!(a.distance(from) < 0.01, "{a:?} for {from:?} at {size}");
            assert!(b.distance(to) < 0.01, "{b:?} for {to:?} at {size}");
            let has_moved = person.on_screen(from) != start;
            assert!(has_moved || size == LAPTOP, "nothing was put to the test");
        }
    }
}

/// The number in the box was for the new line. The old one would be as long as that, and
/// every result wrong.
#[test]
fn a_new_line_that_is_undone_takes_its_length_with_it() {
    let aside = Point::new(120.0, 0.0);
    for size in [LAPTOP_AT_200, LAPTOP] {
        for way_back in ["Undo", "Redo"] {
            let mut person = graph_at(size);
            // So that there is something to do again. The line can be seen at its step.
            person.click("Menu");
            person.click("Show the length line");
            person.press(Key::Escape);
            person.click("Undo");
            person.click(NUMBER);
            let before = line(&person);
            person.drag_on_video(RULE.0 + aside, RULE.1 + aside);
            assert!(person.session().is_drafting());
            person.type_text("200 cm");
            person.click(way_back);
            assert_eq!(line(&person), before);
            person.click("Set length");
            assert_eq!(person.session().step(), Step::Graph);
            assert_eq!(person.session().unit(), Some(Unit::Metres), "{way_back}");
            let g = share_of_gravity(&person);
            assert!(is_near(g, 1.0), "{g} after {way_back} at {size}");
        }
    }
}

/// Two clicks at one place are too short for a line.
#[test]
fn a_slip_on_the_video_leaves_the_right_number_in_the_box() {
    let aside = Point::new(120.0, 0.0);
    for size in [LAPTOP_AT_200, LAPTOP] {
        for (is_new, share) in [(true, 1.0), (false, 2.0)] {
            let mut person = graph_at(size);
            person.click(NUMBER);
            let before = line(&person);
            if is_new {
                person.drag_on_video(RULE.0 + aside, RULE.1 + aside);
            }
            person.type_text("2");
            let slip = RULE.0 + aside + aside;
            person.click_on_video(slip);
            person.click_on_video(slip);
            assert!(!person.session().is_drafting());
            assert_eq!(line(&person), before);
            person.click("Set length");
            let g = share_of_gravity(&person);
            assert!(is_near(g, share), "{g} and not {share} at {size}");
        }
    }
}

/// Too short for a handle in the middle, and without a length yet.
#[test]
fn a_short_line_can_be_moved_too() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let from = Point::new(300.0, 100.0);
    let start = person.on_screen(from);
    let one = person.on_screen(from + Point::new(1.0, 0.0)).x - start.x;
    person.drag_on_video(from, from + Point::new(f64::from(40.0 / one), 0.0));
    assert!(person.window.query_by_label(MIDDLE).is_none());
    let (before, by) = (line(&person), Point::new(30.0, 40.0));
    let from = along(&person, 0.5);
    person.drag_on_video(from, from + by);
    assert!(moved(before, line(&person), by), "{:?}", line(&person));
    // The box is ready for its length.
    person.type_text("5 cm");
    person.press(Key::Enter);
    assert_eq!(person.session().unit(), Some(Unit::Centimetres));
}

/// There, a drag is about the object.
#[test]
fn a_drag_for_the_object_leaves_the_line_alone() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
    let (before, by) = (line(&person), Point::new(60.0, 10.0));
    let from = along(&person, 0.25);
    person.drag_on_video(from, from + by);
    assert_eq!(line(&person), before);
    // It drew a circle, and tracking what that holds comes first.
    person.wait("tracking to end", |p| p.session().is_settled());
    // The same drag is about the line where the line is what matters.
    person.click("Step: Length, done");
    person.drag_on_video(from, from + by);
    assert!(moved(before, line(&person), by), "{:?}", line(&person));
}

/// Only other programs set them, and nothing on the screen shows them.
#[test]
fn losing_the_marks_along_a_ruler_is_said_before_it_happens() {
    let told = "The marks on the old line go with it. They no longer correct the picture.";
    let file = std::env::temp_dir().join(format!("tracker-marks-{}.motion", std::process::id()));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut project = Project::open(&file).unwrap();
    let ruler = RULE.1 - RULE.0;
    let marks = [0.25, 0.5, 0.75].map(|part| RULE.0 + ruler * part);
    project.calibration.marks_between = marks.to_vec();
    std::fs::write(&file, project.to_bytes().unwrap()).unwrap();
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("the project to open", |p| p.shows_video());
        person.click("Step: Length, done");
        assert!(!person.sees(told), "at {size}");
        let aside = Point::new(120.0, 0.0);
        let (from, to) = (RULE.0 + aside, RULE.1 + aside);
        person.drag_on_video(from, to);
        assert!(person.session().is_drafting() && person.sees(told));
        // The words came during the drag, and must not move what is drawn.
        let (a, b) = line(&person);
        assert!(a.distance(from) < 0.01 && b.distance(to) < 0.01);
        let kept = &person.session().project().calibration.marks_between;
        assert_eq!(kept.len(), 3, "at {size}");
        person.find("Same distance away?");
        person.click("Set length");
        let kept = &person.session().project().calibration.marks_between;
        assert!(kept.is_empty() && !person.sees(told), "at {size}");
    }
    std::fs::remove_file(&file).unwrap();
}

/// Move the pointer, so that the line to it can be seen.
fn begin_a_line(person: &mut Person<'_>, from: Point) {
    person.click_on_video(from);
    let to = person.on_screen(from + Point::new(50.0, 0.0));
    person.window.event(Event::PointerMoved(to));
    person.look();
    assert!(person.session().is_drafting());
}

/// The line to the pointer used to stay, with the old number in the box, and "Set length"
/// then made a line of some pixels one metre long.
#[test]
fn escape_after_the_first_click_leaves_the_length_as_it_was() {
    let aside = Point::new(120.0, 0.0);
    for size in [LAPTOP_AT_200, LAPTOP] {
        for waits in [false, true] {
            let mut person = graph_at(size);
            person.click(NUMBER);
            if waits {
                person.drag_on_video(RULE.0 + aside, RULE.1 + aside);
            }
            let before = line(&person);
            begin_a_line(&mut person, RULE.0 + aside + aside);
            person.press(Key::Escape);
            assert_eq!(person.session().is_drafting(), waits, "at {size}");
            assert_eq!(line(&person), before, "at {size}");
            if !waits {
                person.click("Set length");
                let g = share_of_gravity(&person);
                assert!(is_near(g, 1.0), "{g} at {size}");
            }
        }
    }
}

#[test]
fn escape_after_the_first_click_of_all_leaves_no_line() {
    for has_object in [false, true] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        if has_object {
            person.click("Skip");
            person.click("Mark by hand");
            person.click_on_video(tracker_core::demo::pixel(0.0));
            person.click("Done");
            person.click("Step: Length");
        }
        begin_a_line(&mut person, Point::new(300.0, 100.0));
        person.press(Key::Escape);
        assert!(person.session().line().is_none(), "object: {has_object}");
        assert!(!person.sees("How long is it really?"));
        // The next click is a first one again.
        begin_a_line(&mut person, Point::new(300.0, 100.0));
        assert!(person.sees("Click the other end."));
    }
}

/// Nothing of a line that was skipped comes back later.
#[test]
fn a_line_that_was_skipped_stays_away() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    begin_a_line(&mut person, Point::new(300.0, 100.0));
    person.click("Skip");
    assert!(person.session().line().is_none());
    person.click("Step: Length");
    assert!(person.session().line().is_none());
    begin_a_line(&mut person, Point::new(300.0, 100.0));
    assert!(!person.sees("Did you mean the object?"));
    person.press(Key::Escape);
    assert!(person.session().line().is_none());
}
