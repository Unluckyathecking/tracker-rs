//! A person choosing which part of the clip to use, and where time counts from.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Shape, pos2, vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::Path;
use tracker_app::model::Step;
use tracker_core::demo;
use tracker_core::fit::Model;

const START: &str = "Start of the part used";
const END: &str = "End of the part used";
const MENU: &str = "Start, end and time zero";
const LAST: usize = demo::FRAMES - 1;

/// Where a frame is on the tape.
fn on_tape(person: &Person<'_>, frame: usize) -> Pos2 {
    let tape = person.window.get_by_label("Frame").rect();
    let part = frame as f32 / LAST as f32;
    let x = tape.left() + 8.0 + part * (tape.width() - 16.0);
    pos2(x, tape.center().y)
}

/// Where to let go of a handle that was at one frame, to bring it to another.
fn dragged(person: &Person<'_>, name: &str, from: usize, to: usize) -> (Pos2, Pos2) {
    // Not by its middle, as nobody hits that exactly.
    let hand = person.find(name) + vec2(3.0, 2.0);
    let by = on_tape(person, to) - on_tape(person, from);
    (hand, hand + by)
}

fn drag_end(person: &mut Person<'_>, name: &str, from: usize, to: usize) {
    let (from, to) = dragged(person, name, from, to);
    person.drag_slowly(from, to);
}

/// Press or let go. A click is quick, so nothing waits in between.
fn button(person: &mut Person<'_>, pos: Pos2, button: PointerButton, pressed: bool) {
    person.window.event(Event::PointerMoved(pos));
    person.window.step();
    person.window.event(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    });
    person.window.step();
}

fn used(person: &Person<'_>) -> Vec<usize> {
    let graph = person.session().graph();
    graph.dots.iter().map(|dot| dot.frame).collect()
}

fn see_picture(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
}

fn gravity(person: &Person<'_>) -> f64 {
    let (_, fit) = person.session().fit().expect("a curve was chosen");
    -fit.as_ref().expect("it fits").parameters[2].value
}

/// The clock beside the tape and the graph agree about the frame on show.
fn assert_clock_is_the_graphs(person: &Person<'_>) {
    let session = person.session();
    let frame = session.frame();
    let dots = session.graph().dots;
    let dot = dots.iter().find(|dot| dot.frame == frame).unwrap();
    let clock = session.clock(frame);
    assert!(person.sees(&clock), "{clock} is not on show");
    let told = clock.replace('−', "-");
    let told: f64 = told.trim_end_matches(" s").parse().unwrap();
    assert!((told - dot.time).abs() < 0.0006, "{told} {}", dot.time);
}

#[test]
fn the_ends_are_dragged_and_undone_and_nothing_is_lost() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let whole = person.session().project().clone();
        let tape = |p: &Person<'_>| p.window.get_by_label("Frame").rect();
        let place = tape(&person);
        drag_end(&mut person, START, 0, 12);
        assert_eq!(person.session().frame(), 12, "at {size}");
        // It keeps still under the hand, though time zero moves with the start.
        assert_eq!(tape(&person), place, "at {size}");
        see_picture(&mut person);
        assert_clock_is_the_graphs(&person);
        drag_end(&mut person, END, LAST, 45);
        assert_eq!(used(&person), Vec::from_iter(12..=45), "at {size}");
        assert_eq!(person.session().object().marks, whole.objects[0].marks);
        let (_, fit) = person.session().fit().unwrap();
        assert_eq!(fit.as_ref().unwrap().model, Model::Parabola);
        assert!((gravity(&person) / demo::G - 1.0).abs() < 0.02);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().used_part(), (12, LAST));
        person.click("Undo");
        assert_eq!(person.session().project(), &whole);
        person.click("Redo");
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().used_part(), (12, 45));

        // It has a point, so "no point" would be wrong. The handle covers the frames
        // just before the start.
        person.click_at(on_tape(&person, 2));
        see_picture(&mut person);
        assert!(person.sees("ot used"), "at {size}");
        assert!(!person.sees("No point"), "at {size}");

        // Wider again, by hand.
        drag_end(&mut person, START, 12, 4);
        drag_end(&mut person, END, 45, LAST);
        assert_eq!(used(&person), Vec::from_iter(4..=LAST));
        person.click(MENU);
        person.click("Use the whole clip");
        assert_eq!(person.session().project(), &whole);
    }
}

/// The points on the video that are filled in, or that are empty in the middle.
fn dots(person: &Person<'_>, is_filled: bool) -> Vec<usize> {
    let shapes = &person.window.output().shapes;
    let is_there = |at: Pos2| {
        let middles = shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Circle(dot) if dot.radius < 3.0 => Some(dot),
            _ => None,
        });
        let middle = middles.filter(|dot| dot.center.distance(at) < 0.5).last();
        middle.is_some_and(|dot| (dot.fill != Color32::WHITE) == is_filled)
    };
    let marks = &person.session().object().marks;
    let shown = marks
        .iter()
        .filter(|(_, mark)| is_there(person.on_screen(mark.pixel)));
    shown.map(|(frame, _)| *frame).collect()
}

#[test]
fn points_that_are_not_used_are_empty_on_the_video() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert_eq!(dots(&person, true), Vec::from_iter(0..=LAST), "at {size}");
        assert!(dots(&person, false).is_empty(), "at {size}");
        drag_end(&mut person, START, 0, 12);
        drag_end(&mut person, END, LAST, 45);
        assert_eq!(dots(&person, true), Vec::from_iter(12..=45), "at {size}");
        let empty = Vec::from_iter((0..12).chain(46..=LAST));
        assert_eq!(dots(&person, false), empty, "at {size}");
    }
}

#[test]
fn a_fitted_stretch_outside_the_part_gives_way_and_comes_back() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let ends = ["Start of the fitted part", "End of the fitted part"];
        let [from, to] = ends.map(|end| person.find(end));
        person.drag_slowly(to, from.lerp(to, 0.3));
        let stretch = person.session().fitted_stretch();
        assert!(stretch.unwrap().1 < person.session().clip.time(30));

        drag_end(&mut person, START, 0, 30);
        // The handles say that all of it is fitted now.
        let [start, end] = ends.map(|end| person.find(end));
        assert!((start.x - from.x).abs() < 40.0 && (end.x - to.x).abs() < 40.0);
        assert!((gravity(&person) / demo::G - 1.0).abs() < 0.05, "at {size}");
        assert!(!person.sees("at least 4 points"), "at {size}");
        let said = "The stretch chosen for the curve has no points in use";
        assert!(person.sees(said), "at {size}");
        person.click(MENU);
        person.click("Use the whole clip");
        assert_eq!(person.session().fitted_stretch(), stretch);
        assert!(!person.sees(said), "at {size}");
    }
}

#[test]
fn only_points_in_the_part_are_counted_and_the_others_stay() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    drag_end(&mut person, END, LAST, 40);
    person.click_at(on_tape(&person, 30));
    see_picture(&mut person);
    let at = person.find("It went wrong here");
    person.window.hover_at(at);
    person.window.run_steps(120);
    assert!(person.sees("from this frame to the end of the part you use"));
    person.click("It went wrong here");
    let left = Vec::from_iter((0..30).chain(41..=LAST));
    let marks = &person.session().object().marks;
    assert_eq!(Vec::from_iter(marks.keys().copied()), left);
    person.click("Done");
    person.click("Add point");
    assert!(person.sees("30 points so far."));
}

#[test]
fn the_picture_follows_the_handle_while_it_is_held() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let (from, to) = dragged(&person, END, LAST, 30);
    button(&mut person, from, PointerButton::Primary, true);
    person.window.event(Event::PointerMoved(to));
    person.wait("the picture", |p| {
        p.session().frame() == 30 && p.window.state().is_up_to_date()
    });
    button(&mut person, to, PointerButton::Primary, false);
    person.look();
    assert_eq!(person.session().used_part(), (0, 30));
}

/// No mouse at all.
#[test]
fn the_ends_and_time_zero_are_set_with_the_keyboard() {
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    person.tab_to(START);
    person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    person.press(Key::ArrowRight);
    person.press(Key::ArrowRight);
    assert_eq!(person.session().used_part(), (12, LAST));
    person.tab_to(END);
    person.press(Key::ArrowLeft);
    assert_eq!(person.session().used_part(), (12, LAST - 1));
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(!person.session().is_trimmed());

    person.tab_to("Frame");
    person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    let frame = person.session().frame();
    person.tab_to(MENU);
    person.press(Key::Enter);
    person.tab_to("Time zero here");
    person.press(Key::Enter);
    assert_eq!(person.session().time_zero_frame(), Some(frame));
    see_picture(&mut person);
    assert_clock_is_the_graphs(&person);
}

#[test]
fn the_right_button_on_the_tape_offers_what_can_be_set_there() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for (frame, name) in [(10, "Start here"), (50, "End here"), (20, "Time zero here")] {
            let at = on_tape(&person, frame);
            button(&mut person, at, PointerButton::Secondary, true);
            button(&mut person, at, PointerButton::Secondary, false);
            person.look();
            assert_eq!(person.session().frame(), frame);
            person.click(name);
            assert!(person.window.query_by_label(name).is_none(), "at {size}");
        }
        assert_eq!(person.session().used_part(), (10, 50));
        assert_eq!(used(&person), Vec::from_iter(10..=50));
        see_picture(&mut person);
        assert_eq!(person.session().clock(20), "0.000 s");
        assert_clock_is_the_graphs(&person);
        // Times before zero are less than nothing, on the graph too.
        assert!(person.session().graph().dots[0].time < 0.0);
        for part in [(10, 50), (10, LAST), (0, LAST)] {
            person.click("Undo");
            assert_eq!(person.session().used_part(), part);
        }
        assert!(!person.session().has_own_time_zero());
    }
}

#[test]
fn following_and_playing_keep_to_the_part() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        drag_end(&mut person, END, LAST, 40);
        drag_end(&mut person, START, 0, 10);
        // Outside it a click only leads back.
        person.click_at(on_tape(&person, 3));
        see_picture(&mut person);
        assert!(person.sees("outside the part you use"), "at {size}");
        person.click_on_video(demo::pixel(demo::time(3)));
        assert_eq!(person.session().frame(), 10);
        assert_eq!(person.session().step(), Step::Object);
        see_picture(&mut person);
        person.click_the_circle_at(demo::pixel(demo::time(10)));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_eq!(person.session().trouble(), None);
        let marks = person.session().object().marks.keys().copied();
        assert!(marks.eq(10..=40));

        person.press(Key::End);
        assert_eq!(person.session().frame(), 40);
        person.press(Key::Home);
        assert_eq!(person.session().frame(), 10);
        see_picture(&mut person);
        person.press(Key::Space);
        assert!(person.session().is_playing());
        person.wait("the end of the part", |p| !p.session().is_playing());
        assert_eq!(person.session().frame(), 40);
        person.press(Key::Space);
        assert!(person.session().frame() < 40);
    }
}

fn rows(table: &Path) -> Vec<(usize, f64)> {
    let mut table = csv::Reader::from_path(table).unwrap();
    let names = table.headers().unwrap().clone();
    let place = |start: &str| names.iter().position(|name| name.starts_with(start));
    let (frame, time) = (place("Frame").unwrap(), place("t / s").unwrap());
    let rows = table.records().map(|row| {
        let row = row.unwrap();
        (row[frame].parse().unwrap(), row[time].parse().unwrap())
    });
    rows.collect()
}

#[test]
fn the_part_and_time_zero_are_saved_and_the_table_agrees_with_the_graph() {
    let folder = std::env::temp_dir().join(format!("tracker-trim-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (file, table) = (folder.join("throw.motion"), folder.join("throw.csv"));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    drag_end(&mut person, START, 0, 12);
    drag_end(&mut person, END, LAST, 45);
    person.click_at(on_tape(&person, 20));
    person.click(MENU);
    person.click("Time zero here");
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.save_table_to(table.clone());
    person.wait("saving", |p| !p.session().is_unsaved() && table.is_file());
    let dots = person.session().graph().dots;
    let rows = rows(&table);
    assert_eq!((dots.len(), rows.len()), (34, 34));
    assert!(rows.contains(&(20, 0.0)));
    for (dot, (frame, time)) in dots.iter().zip(&rows) {
        assert_eq!(dot.frame, *frame);
        assert!((dot.time - time).abs() < 1e-3, "{} {time}", dot.time);
    }

    let project = person.session().project().clone();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(
        (person.session().used_part(), person.session().frame()),
        ((12, 45), 12)
    );
    assert_eq!(person.session().clock(20), "0.000 s");
    person.click(MENU);
    person.click("Time zero at the first point");
    assert_eq!(person.session().clock(12), "0.000 s");
    assert_eq!(person.session().graph().dots[0].time, 0.0);
    person.click(MENU);
    person.click("Use the whole clip");
    assert_eq!(used(&person).len(), demo::FRAMES);
    drop(person);
    // Windows refuses for a moment, while the video is still being read.
    let _ = std::fs::remove_dir_all(&folder);
}
