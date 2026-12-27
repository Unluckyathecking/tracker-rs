//! A person looking closer at the graph.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect,
    TouchDeviceId, TouchId, TouchPhase, Vec2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::sync::Arc;
use tempfile::tempdir;
use tracker_app::model::{Kind, Limits, Session, Way};
use tracker_app::native::Native;
use tracker_app::tools;
use tracker_app::ui::Window;

const SIGN: &str = "Zoom and limits of the axes";
const ALL: &str = "Show all points";
const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const PLAIN: Modifiers = Modifiers::NONE;

/// Drawn often enough for several steps of the wheel to be one movement.
fn quick(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    let engine = Box::new(Native::new(Arc::new(|| {})));
    let other = Window::with_tools(engine, tools::all);
    let window = std::mem::replace(person.window.state_mut(), other);
    Person::at_window(0.05, size, window)
}

fn session<'a>(person: &'a mut Person<'_>) -> &'a mut Session {
    person.window.state_mut().desk.session_mut().unwrap()
}

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    session(person).draw(kind, way);
    person.look();
}

fn graph(person: &Person<'_>) -> (Rect, String) {
    let node = person.window.get_by(|node| {
        node.label()
            .is_some_and(|label| label.starts_with("Graph of"))
    });
    (node.rect(), node.accesskit_node().label().unwrap())
}

/// Go to the graph with the keyboard alone.
fn go_to_graph(person: &mut Person<'_>) {
    let name = graph(person).1;
    person.tab_to(&name);
}

/// A place on the graph, by how far along and up it is.
fn at(person: &Person<'_>, across: f32, up: f32) -> Pos2 {
    let rect = graph(person).0;
    rect.left_bottom() + vec2(across * rect.width(), -up * rect.height())
}

fn pause(person: &mut Person<'_>) {
    person.window.run_steps(20);
}

/// Turn the wheel by this many steps, one after another.
fn wheel(person: &mut Person<'_>, at: Pos2, steps: i32, modifiers: Modifiers) {
    person.did.push(format!("wheel {steps} at {at}"));
    person.window.event(Event::PointerMoved(at));
    person.window.step();
    for _ in 0..steps.abs() {
        person.window.event(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, steps.signum() as f32),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers,
        });
        person.window.step();
    }
    person.window.run_steps(8);
}

fn drag_with(person: &mut Person<'_>, button: PointerButton, from: Pos2, to: Pos2) {
    person.did.push(format!("drag with {button:?} {from} {to}"));
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: PLAIN,
    };
    person.window.event(Event::PointerMoved(from));
    person.window.event(press(from, true));
    for part in [0.2, 0.6, 1.0] {
        person
            .window
            .event(Event::PointerMoved(from.lerp(to, part)));
        person.window.step();
    }
    person.window.event(press(to, false));
    person.look();
}

/// The points between the limits, and all of them.
fn points(person: &Person<'_>) -> (usize, usize) {
    let session = person.session();
    let limits = session.limits();
    let dots = session.graph().dots;
    let seen = dots.iter().filter(|dot| limits.hold([dot.time, dot.value]));
    (seen.count(), dots.len())
}

fn span([low, high]: [f64; 2]) -> f64 {
    high - low
}

/// Write in one of the boxes, in the place of what it says.
fn write(person: &mut Person<'_>, name: &str, text: &str) {
    person.click(name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
}

fn assert_says_how_many(person: &Person<'_>) {
    let (seen, all) = points(person);
    let count = format!("{seen} of {all}");
    assert!(person.sees(&count), "{count} after {:#?}", person.did);
    let (graph, name) = graph(person);
    assert!(name.ends_with(&format!("{seen} in view")), "{name}");
    let button = person.window.get_by_label(ALL).rect();
    assert!(graph.contains_rect(button), "{button} in {graph}");
}

#[test]
fn the_wheel_zooms_around_the_pointer_and_one_press_shows_all() {
    for size in SIZES {
        let mut person = quick(size);
        assert!(person.session().limits().is_none());
        assert!(person.window.query_by_label(ALL).is_none());
        let before = person.session().can_undo();
        let frame = person.session().frame();
        let there = at(&person, 0.3, 0.6);
        wheel(&mut person, there, 3, PLAIN);
        let Limits {
            x: Some(x),
            y: Some(y),
        } = person.session().limits()
        else {
            panic!("no limits at {size}");
        };
        let (seen, all) = points(&person);
        assert!(0 < seen && seen < all, "{seen} of {all} at {size}");
        assert_says_how_many(&person);
        // What was under the pointer still is.
        let times: Vec<f64> = session(&mut person)
            .graph()
            .dots
            .iter()
            .map(|dot| dot.time)
            .collect();
        let whole = times[times.len() - 1] - times[0];
        let was = times[0] - 0.04 * whole + 0.3 * 1.08 * whole;
        assert!((x[0] + 0.3 * span(x) - was).abs() < 0.02 * whole, "{x:?}");
        assert!(span(y) > 0.0);
        // Nothing else has happened.
        assert_eq!(person.session().frame(), frame);

        // All those steps are one to undo.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().limits().is_none());
        assert_eq!(person.session().can_undo(), before);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().limits().x, Some(x));

        person.click(ALL);
        assert!(person.session().limits().is_none());
        assert!(person.window.query_by_label(ALL).is_none());
        assert_eq!(
            person.session().frame(),
            frame,
            "the press was for the button"
        );
        // That can be undone as well.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().limits().x, Some(x));
    }
}

#[test]
fn after_a_pause_the_wheel_begins_another_step() {
    let mut person = quick(LAPTOP);
    let there = at(&person, 0.5, 0.5);
    wheel(&mut person, there, 1, PLAIN);
    let first = person.session().limits();
    pause(&mut person);
    wheel(&mut person, there, 1, PLAIN);
    let second = person.session().limits();
    // One step of the wheel is a small one.
    let part = span(second.x.unwrap()) / span(first.x.unwrap());
    assert!((0.75..0.85).contains(&part), "{part}");
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().limits(), first);
}

/// Over the numbers of an axis, the wheel and a drag are for that axis. Shift moves the
/// graph, as it does in other programs.
#[test]
fn each_axis_can_be_zoomed_and_moved_by_itself() {
    for size in SIZES {
        let mut person = quick(size);
        let below = at(&person, 0.5, 0.0) + vec2(0.0, 8.0);
        wheel(&mut person, below, 2, PLAIN);
        let limits = person.session().limits();
        let x = limits.x.expect("time has limits");
        assert_eq!(limits.y, None, "at {size}");
        drag_with(
            &mut person,
            PointerButton::Primary,
            below,
            below - vec2(60.0, 0.0),
        );
        let later = person.session().limits().x.unwrap();
        assert!(later[0] > x[0] && (span(later) - span(x)).abs() < 1e-3 * span(x));

        let left = at(&person, 0.0, 0.5) - vec2(12.0, 0.0);
        wheel(&mut person, left, 2, PLAIN);
        let limits = person.session().limits();
        assert_eq!(limits.x, Some(later));
        assert!(limits.y.is_some());

        let middle = at(&person, 0.5, 0.5);
        wheel(&mut person, middle, 1, Modifiers::SHIFT);
        let moved = person.session().limits();
        assert_eq!(moved.y, limits.y);
        let moved = moved.x.unwrap();
        assert!(moved != later && (span(moved) - span(later)).abs() < 1e-3 * span(later));
    }
}

fn touch(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch {
        device_id: TouchDeviceId(1),
        id: TouchId(id),
        phase,
        pos,
        force: None,
    }
}

#[test]
fn a_pinch_zooms_and_two_fingers_move_the_graph() {
    let mut person = quick(LAPTOP);
    let (frame, middle) = (person.session().frame(), at(&person, 0.5, 0.5));
    // As a trackpad tells it.
    person.window.event(Event::PointerMoved(middle));
    person.window.event(Event::Zoom(1.5));
    person.look();
    let first = person.session().limits().x.expect("the pinch zooms");

    let fingers = |by: f32, shift: f32| {
        let across = |side: f32| middle + vec2(side * by + shift, 0.0);
        [across(-1.0), across(1.0)]
    };
    let [a, b] = fingers(40.0, 0.0);
    person.window.event(touch(1, TouchPhase::Start, a));
    person.window.event(touch(2, TouchPhase::Start, b));
    for (by, shift) in [(50.0, 0.0), (60.0, 0.0), (70.0, 20.0), (80.0, 40.0)] {
        let [a, b] = fingers(by, shift);
        person.window.event(touch(1, TouchPhase::Move, a));
        person.window.event(touch(2, TouchPhase::Move, b));
    }
    let [a, b] = fingers(80.0, 40.0);
    person.window.event(touch(1, TouchPhase::End, a));
    person.window.event(touch(2, TouchPhase::End, b));
    person.look();
    let second = person.session().limits().x.unwrap();
    assert!(span(second) < 0.8 * span(first), "{first:?} {second:?}");
    assert_eq!(person.session().frame(), frame);
}

#[test]
fn the_keyboard_does_all_of_it() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let frame = person.session().frame();
        go_to_graph(&mut person);
        person.press(Key::Plus);
        person.press(Key::Equals);
        let near = person.session().limits().x.expect("it zooms in");
        assert_says_how_many(&person);
        person.press_with(Modifiers::COMMAND, Key::ArrowRight);
        let later = person.session().limits().x.unwrap();
        assert!(later[0] > near[0]);
        let y = person.session().limits().y.unwrap();
        person.press_with(Modifiers::COMMAND, Key::ArrowUp);
        assert!(person.session().limits().y.unwrap()[0] > y[0]);
        // The arrows alone still go through the clip.
        assert_eq!(person.session().frame(), frame);
        person.press(Key::ArrowLeft);
        assert_ne!(person.session().frame(), frame);
        person.press(Key::Minus);
        assert!(span(person.session().limits().x.unwrap()) > span(later));
        person.press(Key::Num0);
        assert!(person.session().limits().is_none());

        // The menu, without the mouse.
        person.tab_to(SIGN);
        person.press(Key::Enter);
        person.tab_to("Time from");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0,1");
        person.press(Key::Tab);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0.2");
        // A letter or a number in a box is no key for the graph.
        assert_eq!(person.session().limits().y, None);
        person.press(Key::Enter);
        assert_eq!(person.session().limits().x, Some([0.1, 0.2]));
        person.press(Key::Escape);
        assert!(person.window.query_by_label("Time from").is_none());
        person.tab_to(ALL);
        person.press(Key::Enter);
        assert!(person.session().limits().is_none());
    }
}

#[test]
fn typed_limits_are_checked_and_escape_takes_them_back() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click(SIGN);
        for name in ["Time to", "Value from", "Value to", "Zoom out", "Move down"] {
            person.find(name);
        }
        write(&mut person, "Time from", "5");
        // The other number may still be coming.
        assert!(!person.sees("has to be smaller"));
        person.press(Key::Enter);
        assert!(person.sees("has to be smaller"), "at {size}");
        assert!(person.session().limits().is_none());
        write(&mut person, "Time to", "7");
        person.press(Key::Enter);
        assert_eq!(person.session().limits().x, Some([5.0, 7.0]));
        assert!(!person.sees("has to be smaller"));
        for wrong in ["fast", "1,000", "2 m", "NaN", "inf", "1e300", ""] {
            write(&mut person, "Value to", wrong);
            person.press(Key::Enter);
            assert_eq!(person.session().limits().y, None, "{wrong}");
            let is_told = person.sees("Type a number") || person.sees("could mean");
            assert!(is_told, "{wrong}");
        }
        // Clicking elsewhere takes a number as Enter does.
        write(&mut person, "Value to", "−1");
        write(&mut person, "Value from", "-2.5");
        person.click("Zoom in");
        let y = person.session().limits().y.unwrap();
        assert!(-2.5 < y[0] && y[1] < -1.0, "{y:?}");
        person.click("All points");
        assert!(person.session().limits().is_none());

        write(&mut person, "Time to", "0.1");
        person.press(Key::Escape);
        assert!(person.session().limits().is_none(), "at {size}");
    }
}

/// Escape leaves the menu, and says nothing to a tool that is in use behind it.
#[test]
fn a_tool_that_has_the_graph_still_hears_its_drags() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for (tool, handle) in [
            ("gradient", "Start of the part to read"),
            ("statistics", "Start of the part to sum up"),
        ] {
            let mut person = quick(size);
            draw(&mut person, Kind::Velocity, Way::Up);
            person.click("Tools");
            person.type_text(tool);
            person.press(Key::Enter);
            assert_eq!(person.session().in_hand(), Some(tool));
            let before = person.session().project().tools.clone();
            let (from, to) = (at(&person, 0.4, 0.5), at(&person, 0.6, 0.5));

            // The other button moves the graph and does not choose a part.
            wheel(&mut person, from, 2, PLAIN);
            let limits = person.session().limits();
            drag_with(&mut person, PointerButton::Secondary, from, to);
            assert_ne!(person.session().limits(), limits);
            let kept = |tools: &std::collections::BTreeMap<_, _>| {
                let mut tools = tools.clone();
                tools.remove("limits");
                tools
            };
            let now = kept(&person.session().project().tools);
            assert_eq!(now, before, "{tool}");

            let limits = person.session().limits();
            let frame = person.session().frame();
            person.drag(from, to);
            assert_eq!(person.session().limits(), limits);
            assert_ne!(person.session().frame(), frame);
            person.find(handle);

            person.click(SIGN);
            person.press(Key::Escape);
            assert_eq!(person.session().in_hand(), Some(tool));
            assert_eq!(person.session().limits(), limits);
            person.press(Key::Escape);
            assert_eq!(person.session().in_hand(), None);
            assert_eq!(person.session().limits(), limits);
        }
    }
}

#[test]
fn a_click_on_a_point_goes_to_its_frame_from_close_by() {
    for size in SIZES {
        let mut person = quick(size);
        let dots = person.session().graph().dots;
        // Near the edge, as the note covers much of a small graph.
        let dot = dots[dots.len() / 3];
        let (x, y) = (
            [dot.time - 0.015, dot.time + 0.085],
            [dot.value - 0.1, dot.value + 0.1],
        );
        let limits = Limits {
            x: Some(x),
            y: Some(y),
        };
        session(&mut person).set_limits("y", limits).unwrap();
        person.look();
        let part = |at: f64, ends: [f64; 2]| ((at - ends[0]) / span(ends)) as f32;
        let place = at(&person, part(dot.time, x), part(dot.value, y));
        person.click_at(place);
        assert_eq!(person.session().frame(), dot.frame, "at {size}");
    }
}

#[test]
fn every_graph_has_its_own_limits_and_the_project_keeps_them() {
    let folder = tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let set = |x, y| Limits { x, y };
    let position = set(Some([0.1, 0.3]), None);
    let velocity = set(None, Some([-1.0, 2.0]));
    session(&mut person).set_limits("y", position).unwrap();
    draw(&mut person, Kind::Velocity, Way::Up);
    assert!(person.session().limits().is_none());
    session(&mut person).set_limits("vy", velocity).unwrap();
    draw(&mut person, Kind::Position, Way::Up);
    assert_eq!(person.session().limits(), position);

    // Undo shows the graph that it changes.
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().kind(), Kind::Velocity);
    assert!(person.session().limits().is_none());
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert_eq!(person.session().limits(), velocity);

    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(&saved, person.session().project());
    // The graph is part of what is saved.
    go_to_graph(&mut person);
    person.press(Key::Plus);
    assert!(person.session().is_unsaved());
}

/// Values are in metres or in centimetres, and the same points stay in view.
#[test]
fn another_unit_leaves_the_same_points_in_view() {
    let mut person = quick(LAPTOP);
    let there = at(&person, 0.5, 0.5);
    wheel(&mut person, there, 3, PLAIN);
    let (before, limits) = (points(&person), person.session().limits());
    session(&mut person).change_unit(tracker_app::model::Unit::Centimetres);
    person.look();
    assert_eq!(points(&person), before);
    assert_eq!(person.session().limits().x, limits.x);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().limits(), limits);
}

/// Each graph can still be used, whatever a file says.
#[test]
fn damaged_limits_in_a_file_do_no_harm() {
    let folder = tempdir().unwrap();
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    session(&mut person)
        .set_limits(
            "y",
            Limits {
                x: Some([0.125, 0.375]),
                y: Some([0.0, 1.0]),
            },
        )
        .unwrap();
    let file = folder.path().join("whole.motion");
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let text = std::fs::read_to_string(&file).unwrap();
    let number = text.rfind("0.125").unwrap();
    let start = text[..number].rfind('[').unwrap();
    let end = number + text[number..].find(']').unwrap() + 1;

    // What is only wrong is passed over, and what cannot be read is kept.
    for (x, is_read, is_used) in [
        ("[0.375, 0.125]", true, false),
        ("[0.125, 0.125]", true, false),
        ("[-1e16, 1e16]", true, false),
        ("[1e14, 100000000000001]", true, false),
        ("[-1e15, 1e15]", true, true),
        ("[0.125, 0.1250001]", true, true),
        ("[7, 9]", true, true),
        ("[null, 1]", false, false),
        ("[1, 2, 3]", false, false),
        ("\"wide\"", false, false),
        ("{\"low\": 1}", false, false),
    ] {
        let file = folder.path().join("damaged.motion");
        let damaged = format!("{}{x}{}", &text[..start], &text[end..]);
        std::fs::write(&file, damaged).unwrap();
        let project = tracker_core::project::Project::open(&file).unwrap();
        let old = person.session();
        let opened = tracker_app::model::Opened {
            clip: old.clip.clone(),
            project,
            file: None,
            recovered: None,
        };
        *session(&mut person) = Session::new(opened);
        person.look();
        assert_eq!(person.session().limits().x.is_some(), is_used, "{x}");
        let kept = person.session().project().clone();
        let middle = at(&person, 0.5, 0.5);
        wheel(&mut person, middle, 1, PLAIN);
        assert_eq!(person.session().project() != &kept, is_read, "{x}");
        if is_read {
            person.press(Key::Num0);
            assert!(person.session().limits().is_none(), "{x}");
        } else {
            assert!(person.sees("cannot be read"), "{x}");
            person.press(Key::Escape);
        }
    }
}

/// People save what they see. The picture says that it is not everything.
#[test]
fn a_picture_has_the_limits_of_the_graph() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let svg = |person: &Person<'_>| {
        let picture = person.session().picture(true).unwrap();
        let format = &tracker_core::export::PICTURES[1];
        String::from_utf8((format.write)(&picture).unwrap()).unwrap()
    };
    let whole = svg(&person);
    assert!(!whole.contains("points are in view"));
    go_to_graph(&mut person);
    person.press(Key::Plus);
    person.press(Key::Plus);
    let (seen, all) = points(&person);
    let near = svg(&person);
    assert!(near.contains(&format!("{seen} of {all} points are in view")));
    assert!(near.matches("<circle").count() < whole.matches("<circle").count());
}

/// The video can be made larger as well, so the graph only takes what is meant for it.
#[test]
fn the_signs_are_for_the_graph_only_on_the_graph() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let on_graph = at(&person, 0.5, 0.5);
        let on_video = Pos2::new(60.0, on_graph.y);
        let move_to = |person: &mut Person<'_>, at| {
            person.window.event(Event::PointerMoved(at));
            person.look();
        };
        move_to(&mut person, on_video);
        for key in [Key::Plus, Key::Equals, Key::Minus] {
            person.press(key);
            assert!(person.session().limits().is_none(), "{key:?} at {size}");
        }
        move_to(&mut person, on_graph);
        person.press(Key::Plus);
        assert!(!person.session().limits().is_none(), "at {size}");
        move_to(&mut person, on_video);
        person.press(Key::Num0);
        assert!(!person.session().limits().is_none(), "at {size}");
        // The keyboard on the sign is as good as the pointer.
        person.tab_to(SIGN);
        person.press(Key::Num0);
        assert!(person.session().limits().is_none(), "at {size}");
    }
}

/// Nobody lifts two fingers at the same moment.
#[test]
fn the_last_finger_of_a_pinch_chooses_nothing() {
    let mut person = quick(LAPTOP);
    draw(&mut person, Kind::Velocity, Way::Up);
    person.click("Tools");
    person.type_text("gradient");
    person.press(Key::Enter);
    let kept = |person: &Person<'_>| {
        let mut tools = person.session().project().tools.clone();
        tools.remove("limits");
        (tools, person.session().frame())
    };
    let before = kept(&person);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: PLAIN,
    };
    let (a, b) = (at(&person, 0.3, 0.5), at(&person, 0.5, 0.5));
    // The first finger is the pointer as well.
    person.window.event(Event::PointerMoved(a));
    person.window.event(touch(1, TouchPhase::Start, a));
    person.window.event(touch(2, TouchPhase::Start, b));
    person.window.event(button(a, true));
    person.window.step();
    person.window.event(touch(2, TouchPhase::End, b));
    person.window.step();
    for across in [0.4, 0.6, 0.8] {
        let to = at(&person, across, 0.5);
        person.window.event(touch(1, TouchPhase::Move, to));
        person.window.event(Event::PointerMoved(to));
        person.window.step();
    }
    let end = at(&person, 0.8, 0.5);
    person.window.event(touch(1, TouchPhase::End, end));
    person.window.event(button(end, false));
    person.look();
    assert_eq!(kept(&person), before);
    // The next finger means something again.
    let (from, to) = (at(&person, 0.3, 0.5), at(&person, 0.7, 0.5));
    person.drag(from, to);
    assert_ne!(kept(&person), before);
}

/// The tool that draws the most on the graph.
#[test]
fn your_own_curve_uses_every_point_of_a_graph_seen_from_close_by() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = quick(size);
        draw(&mut person, Kind::Position, Way::Up);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("own curve");
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some("own_curve"));
        person.tab_to("y =");
        person.type_text("h + u*t - g*t^2/2");
        person.press(Key::Enter);
        person.wait("the fit", |p| !p.session().is_working("own_curve"));
        let kept = |person: &Person<'_>| person.session().project().tools["own_curve"].clone();
        let (whole, revision) = (kept(&person), person.session().revision());
        let ends = ["Start of your curve", "End of your curve"];
        let count = |person: &Person<'_>, name| person.window.query_all_by_label(name).count();
        assert_eq!(ends.map(|name| count(&person, name)), [1, 1]);

        let middle = at(&person, 0.5, 0.5);
        wheel(&mut person, middle, 3, PLAIN);
        assert_says_how_many(&person);
        // Its ends are out of view, and nothing is fitted again.
        assert_eq!(ends.map(|name| count(&person, name)), [0, 0]);
        assert_eq!(kept(&person), whole);
        assert_eq!(person.session().revision(), revision);
        assert!(!person.session().is_working("own_curve"));

        let limits = person.session().limits();
        let (from, to) = (at(&person, 0.2, 0.5), at(&person, 0.8, 0.5));
        person.drag(from, to);
        person.wait("the fit", |p| !p.session().is_working("own_curve"));
        assert_eq!(person.session().limits(), limits);
        assert_ne!(kept(&person), whole, "at {size}");
        assert_eq!(ends.map(|name| count(&person, name)), [1, 1]);
    }
}
