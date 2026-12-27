//! A person playing the clip slower and over and over, going to a frame, going on by more
//! than one, and pointing at an enlarged picture.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Role, Shape,
};
use eframe::egui::{TouchPhase, Vec2, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::sync::Arc;
use tracker_app::model::{Aim, Opened, Session, Step};
use tracker_app::native::{Native, RULE};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

const CLOCK: &str = "Playing, steps and picture size";
const STEP: &str = "Step size, in frames";
const LAST: usize = demo::FRAMES - 1;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

fn see_picture(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
}

fn is_open(person: &Person<'_>) -> bool {
    person.window.query_by_label("Whole picture").is_some()
}

/// The words of the clock beside the tape.
fn told(person: &Person<'_>) -> String {
    let clock = person.window.get_by_label(CLOCK).rect();
    let on_it = person.window.get_by(|node| {
        node.role() == Role::Label && node.value().is_some_and(|text| text.ends_with(" s"))
    });
    assert!(clock.contains_rect(on_it.rect()));
    on_it.accesskit_node().value().unwrap()
}

/// Where the whole picture has been painted, also what of it is out of sight.
fn painted(person: &Person<'_>) -> Rect {
    let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let shapes = &person.window.output().shapes;
    let mut pictures = shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Rect(rect) if rect.brush.as_ref().is_some_and(|brush| brush.uv == all) => {
            Some(rect.rect)
        }
        Shape::Mesh(mesh) if mesh.vertices.len() == 4 && mesh.vertices[3].uv == pos2(1.0, 1.0) => {
            Some(mesh.calc_bounds())
        }
        _ => None,
    });
    pictures.next().expect("a picture")
}

/// Where a pixel of the video is, judged by the picture and not by the program.
fn place(person: &Person<'_>, at: Point) -> Pos2 {
    let (rect, clip) = (painted(person), &person.session().clip);
    let part = vec2(
        at.x as f32 / clip.width as f32,
        at.y as f32 / clip.height as f32,
    );
    rect.min + part * rect.size()
}

fn turn_wheel(person: &mut Person<'_>, at: Pos2, by: f32) {
    person.window.event(Event::PointerMoved(at));
    person.window.step();
    person.window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        source: MouseWheelSource::Wheel,
        delta: vec2(0.0, by),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    person.window.run_steps(12);
}

/// Drag with a button other than the usual one.
fn drag_with(person: &mut Person<'_>, button: PointerButton, from: Pos2, to: Pos2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    person.window.event(Event::PointerMoved(from));
    person.window.step();
    person.window.event(press(from, true));
    person.window.step();
    for part in [0.3, 0.7, 1.0] {
        person
            .window
            .event(Event::PointerMoved(from.lerp(to, part)));
        person.window.step();
    }
    person.window.event(press(to, false));
    person.look();
}

fn used(person: &Person<'_>) -> Vec<usize> {
    let graph = person.session().graph();
    graph.dots.iter().map(|dot| dot.frame).collect()
}

fn set_step(person: &mut Person<'_>, frames: usize) {
    if !is_open(person) {
        person.click(CLOCK);
    }
    person.click(STEP);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(&frames.to_string());
    person.press(Key::Enter);
    assert_eq!(person.session().step_size(), frames);
    person.press(Key::Escape);
    assert!(!is_open(person));
}

#[test]
fn the_box_is_whole_and_works_at_every_size() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click(CLOCK);
        // Finding it says whether it is cut off.
        for name in [
            "Frame to go to",
            "Time to go to, in seconds",
            "Play a tenth as fast",
            "Play a quarter as fast",
            "Play half as fast",
            "Play as fast as the file does",
            "Play twice as fast",
            "Over and over",
            STEP,
            "Larger picture",
        ] {
            person.find(name);
        }
        for words in ["Only for looking", "How far a step", "Or the keys"] {
            let text = person.window.get_by_label_contains(words).rect();
            assert!(person.window.ctx.content_rect().contains_rect(text));
        }
        person.press(Key::Escape);
        assert!(!is_open(&person));
        assert_eq!(person.session().step(), Step::Graph);
    }
}

/// It is not "filmed at", which makes every time shorter.
#[test]
fn playing_slower_and_over_and_over_changes_no_number() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let kept = |person: &Person<'_>| {
        let session = person.session();
        let (project, version) = (session.project().clone(), session.version(0));
        (project, version, session.analysis().clone())
    };
    let before = kept(&person);
    for name in [
        "Play a tenth as fast",
        "Play a quarter as fast",
        "Play twice as fast",
    ] {
        person.click(CLOCK);
        person.click(name);
        person.press(Key::Escape);
        person.press(Key::Home);
        see_picture(&mut person);
        person.press(Key::Space);
        person.wait("another frame", |p| p.session().frame() > 0);
        // It may have come to the end.
        if person.session().is_playing() {
            person.press(Key::Space);
        }
        assert!(!person.session().is_playing(), "{name}");
        assert_eq!(kept(&person), before);
    }
    person.click(CLOCK);
    person.click("Over and over");
    person.press(Key::Escape);
    person.press(Key::End);
    see_picture(&mut person);
    person.press(Key::Space);
    person.wait("the end and the start again", |p| {
        p.session().frame() > LAST / 2
    });
    person.wait("the start again", |p| p.session().frame() < LAST / 2);
    assert!(person.session().is_playing());
    assert_eq!(kept(&person), before);
}

#[test]
fn a_frame_and_a_time_are_gone_to_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text("40");
        person.press(Key::Enter);
        see_picture(&mut person);
        assert!(!is_open(&person), "at {size}");
        assert_eq!(person.session().frame(), 40);
        let time = person.session().clock(40);
        assert_eq!(told(&person), time);

        person.press(Key::Home);
        see_picture(&mut person);
        person.press_with(Modifiers::COMMAND, Key::G);
        person.press(Key::Tab);
        // As the clock says it. The frames of this clip are not evenly spaced.
        person.type_text(&time);
        person.press(Key::Enter);
        see_picture(&mut person);
        assert_eq!((person.session().frame(), is_open(&person)), (40, false));
    }
}

#[test]
fn what_cannot_be_gone_to_is_refused_in_words_and_escape_goes_nowhere() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text("5000");
        person.press(Key::Enter);
        assert!(person.sees(&format!("Type a whole number from 0 to {LAST}.")));
        // The keyboard is still there.
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("7");
        assert!(!person.sees("Type a whole number"));
        person.press(Key::Escape);
        assert_eq!((person.session().frame(), is_open(&person)), (0, false));
        person.press_with(Modifiers::COMMAND, Key::G);
        person.press(Key::Tab);
        person.type_text("NaN");
        person.press(Key::Enter);
        assert!(person.sees("Type a time from "));
        assert_eq!(person.session().frame(), 0);
        // What was half typed is gone the next time.
        person.press(Key::Escape);
        person.press_with(Modifiers::COMMAND, Key::G);
        person.press(Key::Enter);
        assert_eq!(person.session().frame(), 0);
    }
}

#[test]
fn the_clock_never_gives_one_picture_the_time_of_another() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    see_picture(&mut person);
    let mut before = person.session().clock(0);
    for frame in [50, 3, 45, 20] {
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text(&frame.to_string());
        person.window.key_press(Key::Enter);
        let after = person.session().clock(frame);
        let start = std::time::Instant::now();
        loop {
            assert!(start.elapsed().as_secs() < 60, "no picture");
            person.window.step();
            let has_come =
                person.session().frame() == frame && person.window.state().is_up_to_date();
            // The clock is drawn before the picture is known to be there.
            let is_right = told(&person) == if has_come { &*after } else { &*before };
            assert!(is_right, "{} for {frame}", told(&person));
            if has_come {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        before = after;
        person.look();
    }
}

#[test]
fn a_step_size_goes_for_the_buttons_the_keys_the_tape_and_undo() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        let before = person.session().project().clone();
        set_step(&mut person, 5);
        let every: Vec<usize> = (0..demo::FRAMES).step_by(5).collect();
        assert_eq!(used(&person), every);
        person.click("On 5 frames");
        assert_eq!(person.session().frame(), 5);
        person.press(Key::ArrowRight);
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        assert_eq!(person.session().frame(), LAST / 5 * 5);
        person.click("Back 5 frames");
        assert_eq!(person.session().frame(), LAST / 5 * 5 - 5);
        let tape = person.window.get_by_label("Frame").rect();
        for part in [0.13, 0.4, 0.77] {
            person.click_at(tape.left_center() + vec2(part * tape.width(), 0.0));
            assert_eq!(person.session().frame() % 5, 0);
        }
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
        person.find("On one frame");
    }
}

#[test]
fn a_marking_click_goes_on_by_the_step_size() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        set_step(&mut person, 8);
        person.click("Mark by hand");
        for n in 0..4 {
            assert_eq!(person.session().frame(), 8 * n, "at {size}");
            see_picture(&mut person);
            let time = person.session().clip.time(8 * n);
            person.click_on_video(demo::pixel(time));
        }
        assert_eq!(used(&person), [0, 8, 16, 24]);
        // Between two steps a click would put a point that is not on the graph.
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text("35");
        person.press(Key::Enter);
        see_picture(&mut person);
        assert!(person.sees("This frame is between two steps."), "at {size}");
        person.click_on_video(Point::new(300.0, 200.0));
        assert_eq!((person.session().frame(), used(&person).len()), (32, 4));
    }
}

/// Every frame is looked at, or the object could be lost between two steps.
#[test]
fn following_with_a_step_size_gives_the_same_places_at_fewer_frames() {
    let mut all = Person::at(LAPTOP);
    graph_the_sample(&mut all);
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    set_step(&mut person, 6);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    let every: Vec<usize> = (0..demo::FRAMES).step_by(6).collect();
    assert_eq!(used(&person), every);
    let marks = |person: &Person<'_>| {
        let marks = person.session().object().marks.iter();
        marks.map(|(n, mark)| (*n, mark.pixel)).collect::<Vec<_>>()
    };
    assert_eq!(marks(&person), marks(&all));
    let row = &person.session().analysis().rows[3].state;
    let real = demo::place(row.time);
    assert!((row.position.y.value - real.y).abs() < 0.01);
    // The points between are not on the graph, and come back.
    set_step(&mut person, 1);
    assert_eq!(used(&person).len(), demo::FRAMES);
}

#[test]
fn a_step_size_is_saved_and_the_way_of_playing_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    set_step(&mut person, 4);
    person.click(CLOCK);
    person.click("Play a quarter as fast");
    person.click("Larger picture");
    person.press(Key::Escape);
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    person.click(CLOCK);
    person.click("Play as fast as the file does");
    person.click("Whole picture");
    person.press(Key::Escape);
    assert!(!person.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
}

/// The box shows what a damaged file says and changes nothing by being looked at.
#[test]
fn a_file_with_a_step_that_is_too_long_can_be_put_right() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    set_step(&mut person, 4);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let text = std::fs::read_to_string(&file).unwrap();
    let damage = |step: &str| {
        let (before, after) = text.split_once("\"step\":").expect("the step size");
        let end = after.find(['}', ',']).unwrap();
        let text = format!("{before}\"step\": {step}{}", &after[end..]);
        std::fs::write(&file, text).unwrap();
    };
    for step in [
        "0",
        "-3",
        "2.5",
        "null",
        "1e99",
        "\"4\"",
        "18446744073709551616",
    ] {
        damage(step);
        assert!(Project::open(&file).is_err(), "{step}");
    }
    damage(&u64::MAX.to_string());
    let project = Project::open(&file).unwrap();
    let clip = person.session().clip.clone();
    drop(person);
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let opened = Opened {
        clip,
        project: project.clone(),
        file: None,
        recovered: None,
    };
    let desk = &mut person.window.state_mut().desk;
    *desk.session_mut().unwrap() = Session::new(opened);
    person.look();
    person.click(CLOCK);
    person.press(Key::Escape);
    for key in [Key::ArrowRight, Key::ArrowLeft, Key::End, Key::Home] {
        person.press(key);
        assert_eq!(person.session().frame(), 0);
    }
    assert_eq!(person.session().project(), &project);
    set_step(&mut person, 2);
    assert_eq!(used(&person).len(), demo::FRAMES.div_ceil(2));
}

/// Ready to put points by hand, with a click for each.
fn marking(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person
}

fn last_mark(person: &Person<'_>) -> Point {
    let marks = &person.session().object().marks;
    marks.last_key_value().expect("a mark").1.pixel
}

#[test]
fn a_click_means_the_pixel_under_it_however_large_the_picture_is() {
    for size in SIZES {
        let mut person = marking(size);
        let whole = painted(&person);
        let mut before = whole.width();
        for target in [
            Point::new(100.0, 400.0),
            Point::new(320.0, 240.0),
            Point::new(637.0, 2.0),
        ] {
            person.press(Key::Num0);
            assert_eq!(painted(&person), whole, "at {size}");
            for _ in 0..3 {
                let at = place(&person, target);
                turn_wheel(&mut person, at, 200.0);
                assert!(painted(&person).width() > 1.2 * before);
                before = painted(&person).width();
                // It did not move from under the pointer.
                assert!(place(&person, target).distance(at) < 0.5, "at {size}");
                see_picture(&mut person);
                let at = place(&person, target);
                person.click_at(at);
                let off = last_mark(&person).distance(target);
                assert!(off < 0.6, "{off} pixels off at {size}");
            }
            before = whole.width();
        }
    }
}

#[test]
fn the_other_buttons_move_the_picture_and_draw_nothing() {
    for button in [PointerButton::Secondary, PointerButton::Middle] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        assert_eq!(person.session().aim(), Aim::Length);
        let middle = place(&person, Point::new(320.0, 240.0));
        turn_wheel(&mut person, middle, 400.0);
        let before = painted(&person);
        drag_with(&mut person, button, middle, middle + vec2(60.0, -35.0));
        let by = painted(&person).min - before.min;
        assert!((by - vec2(60.0, -35.0)).length() < 0.5, "{by}");
        assert_eq!(painted(&person).size(), before.size());
        assert!(person.session().line().is_none(), "{button:?}");
        // No further than to the edge.
        drag_with(&mut person, button, middle, middle + vec2(5000.0, 0.0));
        let video = person.window.get_by_label_contains("Video. ").rect();
        assert!((painted(&person).left() - video.left()).abs() < 0.5);
    }
}

#[test]
fn a_line_drawn_on_the_enlarged_picture_has_the_right_length() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        let middle = RULE.0 + (RULE.1 - RULE.0) * 0.5;
        let at = place(&person, middle);
        turn_wheel(&mut person, at, 80.0);
        let (from, to) = (place(&person, RULE.0), place(&person, RULE.1));
        person.drag(from, to);
        let (a, b) = person.session().line().expect("a line");
        let off = a.distance(RULE.0).max(b.distance(RULE.1));
        assert!(off < 1.0, "{off} pixels off at {size}");
    }
}

#[test]
fn the_picture_is_enlarged_and_a_point_put_with_the_keyboard_alone() {
    for size in SIZES {
        let mut person = marking(size);
        let whole = painted(&person);
        for _ in 0..4 {
            person.press(Key::Plus);
        }
        let large = painted(&person);
        assert!((large.width() / whole.width() - 4.0).abs() < 0.01, "{size}");
        person.press_with(Modifiers::ALT, Key::ArrowRight);
        person.press_with(Modifiers::ALT, Key::ArrowDown);
        assert!(painted(&person).min.x < large.min.x && painted(&person).min.y < large.min.y);
        assert_eq!(
            person.session().frame(),
            0,
            "the arrows moved the picture only"
        );
        person.press_with(Modifiers::ALT, Key::ArrowLeft);
        person.press_with(Modifiers::ALT, Key::ArrowUp);
        person.press(Key::Minus);
        assert!((painted(&person).width() / whole.width() - 3.0).abs() < 0.01);
        // The cross takes the picture along when it goes out of sight.
        person.tab_to("Video. ");
        go_to(
            &mut person,
            Point::new(320.0, 240.0),
            Point::new(40.0, 450.0),
        );
        let video = person.window.get_by_label_contains("Video. ").rect();
        assert!(video.contains(place(&person, Point::new(40.0, 450.0))));
        person.press(Key::Enter);
        let off = last_mark(&person).distance(Point::new(40.0, 450.0));
        assert!(off < 1.5, "{off} at {size}");
        person.press(Key::Num0);
        assert_eq!(painted(&person), whole);
    }
}

#[test]
fn an_object_is_tracked_from_a_click_on_the_enlarged_picture() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    person.click("Skip");
    let ball = demo::pixel(0.0);
    let at = place(&person, ball);
    turn_wheel(&mut person, at, 300.0);
    let at = place(&person, ball);
    person.click_at(at);
    person.wait("an answer", |p| {
        p.session().is_asking() || !p.session().is_settled() || p.is_tracked()
    });
    if person.session().is_asking() {
        let shown = person.session().offered().expect("a circle");
        assert!(shown.centre.distance(ball) < 3.0, "{shown:?}");
        person.window.run_steps(4);
        person.click_at(at);
    }
    person.wait("tracking to end", |p| p.is_tracked());
    assert_eq!(used(&person).len(), demo::FRAMES);
}

#[test]
fn a_tool_is_used_on_the_enlarged_picture() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    let middle = RULE.0 + (RULE.1 - RULE.0) * 0.5;
    let at = place(&person, middle);
    turn_wheel(&mut person, at, 60.0);
    let (from, to) = (place(&person, RULE.0), place(&person, RULE.1));
    person.drag(from, to);
    let columns = person.session().tool_columns();
    let length = columns[0].value(0).expect("a length").value();
    assert!((length - 1.0).abs() < 0.02, "{length}");
}

/// Escape belongs to what is being done, and the keys to what is being typed.
#[test]
fn typing_and_escape_leave_the_picture_as_it_is() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.press(Key::Plus);
    let large = painted(&person);
    person.press(Key::Escape);
    assert_eq!(painted(&person), large);
    person.press_with(Modifiers::COMMAND, Key::G);
    person.type_text("10");
    person.press(Key::Num0);
    person.press(Key::Plus);
    person.press(Key::Enter);
    see_picture(&mut person);
    assert_eq!((person.session().frame(), painted(&person)), (10, large));
}

fn each_shape(person: &Person<'_>, mut look: impl FnMut(&Shape)) {
    fn go(shape: &Shape, look: &mut impl FnMut(&Shape)) {
        match shape {
            Shape::Vec(all) => all.iter().for_each(|shape| go(shape, look)),
            shape => look(shape),
        }
    }
    for clipped in &person.window.output().shapes {
        go(&clipped.shape, &mut look);
    }
}

/// The part of the picture that is seen.
fn video(person: &Person<'_>) -> Rect {
    let video = person.window.get_by(|node| {
        let name = node.label().unwrap_or_default();
        node.role() == Role::Canvas && name.starts_with("Video")
    });
    video.rect()
}

/// Where these words are written on the video.
fn written(person: &Person<'_>, words: &str) -> Vec<Rect> {
    let video = video(person);
    let mut found = Vec::new();
    each_shape(person, |shape| {
        if let Shape::Text(text) = shape
            && text.galley.text() == words
            && video.contains(text.pos)
        {
            found.push(shape.visual_bounding_rect());
        }
    });
    found
}

/// Enlarge about a place until the picture is at least so many times as large as now.
fn enlarge(person: &mut Person<'_>, about: Point, times: f32) {
    let whole = painted(person).width();
    while painted(person).width() < times * whole {
        let at = place(person, about);
        turn_wheel(person, at, 200.0);
    }
}

fn take(person: &mut Person<'_>, search: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(search);
    person.press(Key::Enter);
    assert!(person.session().in_hand().is_some(), "{search}");
}

/// The grid of a rectangle goes over the whole picture, and not only over as much of its
/// upper left corner as there is room for.
#[test]
fn the_grid_is_drawn_wherever_the_enlarged_picture_is_looked_at() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take(&mut person, "tilted");
    for (x, y) in [(18.0, 170.0), (44.0, 170.0), (44.0, 430.0), (18.0, 430.0)] {
        person.click_on_video(Point::new(x, y));
    }
    person.type_text("10 cm");
    person.press(Key::Enter);
    person.type_text("1");
    // Thin, light lines that cross what is seen.
    let lines = |person: &Person<'_>| {
        let video = video(person);
        let mut lines = 0;
        each_shape(person, |shape| {
            if let Shape::Path(path) = shape
                && (path.stroke.width - 1.0).abs() < 0.01
                && !path.closed
                && path.points.windows(2).any(|two| {
                    Rect::from_two_pos(two[0], two[1])
                        .expand(0.1)
                        .intersects(video)
                })
            {
                lines += 1;
            }
        });
        lines
    };
    assert!(lines(&person) > 10, "{}", lines(&person));
    enlarge(&mut person, Point::new(360.0, 460.0), 4.0);
    assert!(lines(&person) > 3, "{}", lines(&person));
}

/// Stuck to the edge, a label would seem to belong to what is there, and take its clicks.
#[test]
fn what_is_out_of_sight_has_no_label() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "tape");
    let ends = [Point::new(100.0, 100.0), Point::new(200.0, 100.0)];
    let (from, to) = (place(&person, ends[0]), place(&person, ends[1]));
    person.drag(from, to);
    let mut tape = String::new();
    each_shape(&person, |shape| {
        if let Shape::Text(text) = shape
            && text.galley.text().starts_with("Tape 1: ")
        {
            tape = text.galley.text().to_owned();
        }
    });
    assert_eq!(written(&person, &tape).len(), 1, "{tape}");
    assert_eq!(written(&person, "1 m").len(), 1);
    enlarge(&mut person, Point::new(630.0, 470.0), 4.0);
    assert!(written(&person, &tape).is_empty());
    assert!(written(&person, "1 m").is_empty());
    person.press(Key::Escape);
    let change = "Change the length, 1 m";
    assert!(person.window.query_by_label(change).is_none());
    person.press(Key::Num0);
    enlarge(&mut person, Point::new(31.0, 170.0), 3.0);
    assert_eq!(written(&person, "1 m").len(), 1);
    person.find(change);
}

#[test]
fn alt_and_an_arrow_never_move_a_point() {
    let mut person = marking(LAPTOP);
    person.click_on_video(demo::pixel(0.0));
    let before = person.session().project().clone();
    for key in [
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
    ] {
        person.press_with(Modifiers::ALT, key);
        assert_eq!(person.session().project(), &before, "{key:?}");
    }
    person.press(Key::ArrowLeft);
    assert_ne!(person.session().project(), &before);
}

/// Or a laptop would run hot for a clip that is left to play.
#[test]
fn between_two_frames_nothing_is_drawn() {
    // Drawn as often as on a real screen.
    let engine = Box::new(Native::new(Arc::new(|| {})));
    let mut person = Person::in_steps(1.0 / 60.0, LAPTOP, engine);
    open_sample(&mut person);
    person.click("Skip");
    person.click(CLOCK);
    person.click("Play a tenth as fast");
    person.click("Over and over");
    person.press(Key::Escape);
    person.press(Key::Home);
    see_picture(&mut person);
    person.press(Key::Space);
    let mut longest = std::time::Duration::ZERO;
    for _ in 0..40 {
        person.window.step();
        for view in person.window.output().viewport_output.values() {
            longest = longest.max(view.repaint_delay);
        }
    }
    assert!(person.session().is_playing());
    let most = std::time::Duration::from_millis(400);
    let least = std::time::Duration::from_millis(80);
    assert!((least..most).contains(&longest), "{longest:?}");
}

#[test]
fn the_first_click_counts_in_any_frame() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        set_step(&mut person, 5);
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text("7");
        person.press(Key::Enter);
        see_picture(&mut person);
        assert!(!person.sees("between two steps"), "at {size}");
        person.click_the_circle_at(demo::pixel(person.session().clip.time(7)));
        person.wait("tracking to end", |p| p.is_tracked());
        let every: Vec<usize> = (7..demo::FRAMES).step_by(5).collect();
        assert_eq!(used(&person), every, "at {size}");
        person.press_with(Modifiers::COMMAND, Key::G);
        person.type_text("7");
        person.press(Key::Enter);
        see_picture(&mut person);
        assert!(told(&person).starts_with("0.0"), "{}", told(&person));
    }
}

#[test]
fn an_arrow_out_of_sight_has_no_letter() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "vector");
    person.press(Key::Home);
    see_picture(&mut person);
    assert_eq!(written(&person, "v").len(), 1);
    enlarge(&mut person, Point::new(630.0, 100.0), 4.0);
    assert!(written(&person, "v").is_empty());
}

/// They are for whichever of the two is meant.
#[test]
fn the_graph_is_left_its_keys() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let video = video(&person);
    let graph = person.window.get_by(|node| {
        let name = node.label().unwrap_or_default();
        node.role() == Role::Canvas && name.starts_with("Graph")
    });
    let graph = graph.rect();
    let whole = painted(&person);
    let point_at = |person: &mut Person<'_>, at: Pos2| {
        person.window.event(Event::PointerMoved(at));
        person.look();
    };
    point_at(&mut person, graph.center());
    person.press(Key::Plus);
    assert_eq!(painted(&person), whole);
    point_at(&mut person, video.center());
    person.press(Key::Plus);
    let larger = painted(&person);
    assert!(larger.width() > whole.width());
    point_at(&mut person, graph.center());
    for key in [Key::Minus, Key::Num0] {
        person.press(key);
        assert_eq!(painted(&person), larger, "{key:?}");
    }
    // Only the video can mean these.
    person.press_with(Modifiers::ALT, Key::ArrowRight);
    assert_ne!(painted(&person), larger);

    // The keyboard is on the graph, and the pointer on neither.
    person.window.event(Event::PointerGone);
    person.tab_to("Graph of");
    let before = painted(&person);
    person.press(Key::Num0);
    assert_eq!(painted(&person), before);
}

/// What a line of the brightness tool measures is what it was drawn over.
#[test]
fn a_line_of_brightness_is_where_it_was_drawn_on_the_enlarged_picture() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take(&mut person, "fringes");
    let [from, to] = [Point::new(20.0, 200.0), Point::new(60.0, 260.0)];
    enlarge(&mut person, from, 4.0);
    let (a, b) = (place(&person, from), place(&person, to));
    person.drag(a, b);
    let part: serde_json::Value = person.session().part("brightness").unwrap();
    let line = &part["lines"][0];
    let end = |name: &str| {
        let number = |axis: &str| line[name][axis].as_f64().unwrap();
        Point::new(number("x"), number("y"))
    };
    assert!(end("from").distance(from) < 0.6, "{part}");
    assert!(end("to").distance(to) < 0.6, "{part}");
    assert_eq!(written(&person, "Line 1").len(), 1);

    person.press(Key::Num0);
    enlarge(&mut person, Point::new(600.0, 100.0), 4.0);
    assert!(written(&person, "Line 1").is_empty());
}

#[test]
fn a_changed_picture_stays_enlarged_and_takes_clicks_where_they_are() {
    for size in SIZES {
        let mut person = marking(size);
        enlarge(&mut person, Point::new(500.0, 120.0), 3.0);
        take(&mut person, "contrast");
        person.click("Add a filter");
        person.click("Negative");
        person.press(Key::Escape);
        person.click("Mark by hand");
        let is_changed = |p: &Person<'_>| {
            let labels = p.window.query_all_by(|node| {
                let label = node.label().unwrap_or_default();
                label.starts_with("Changed picture")
            });
            labels.count() > 0
        };
        person.wait("the changed picture", is_changed);
        // The bar that says so leaves the picture less room.
        let times = painted(&person).height() / video(&person).height();
        assert!(times > 2.9, "{times} at {size}");
        for target in [Point::new(500.0, 120.0), Point::new(520.0, 140.0)] {
            see_picture(&mut person);
            let at = place(&person, target);
            assert!(video(&person).contains(at), "{target:?} at {size}");
            person.click_at(at);
            assert!(last_mark(&person).distance(target) < 0.6, "at {size}");
        }
        assert!(is_changed(&person));
    }
}

fn drawn(person: &Person<'_>) -> serde_json::Value {
    person.session().project().tools["drawings"]["all"].clone()
}

fn is_there(value: &serde_json::Value, to: Point) {
    let at = |axis: &str| value[axis].as_f64().unwrap();
    let off = Point::new(at("x"), at("y")).distance(to);
    assert!(off < 1.0, "{value} is {off} from {to:?}");
}

/// With the mouse and with the keyboard, at each size of the window.
#[test]
fn drawings_are_made_and_changed_on_the_enlarged_picture() {
    for size in [person::SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "annotation");
        let about = Point::new(440.0, 330.0);
        enlarge(&mut person, about, 4.0);
        let by = |x: f64, y: f64| Point::new(440.0 + x, 330.0 + y);
        let drag = |person: &mut Person<'_>, from: Point, to: Point| {
            let (from, to) = (place(person, from), place(person, to));
            person.drag(from, to);
        };
        drag(&mut person, by(-20.0, -10.0), by(15.0, 12.0));
        let ends = |person: &Person<'_>| drawn(person)[0]["figure"]["arrow"]["ends"].clone();
        is_there(&ends(&person)[0], by(-20.0, -10.0));
        is_there(&ends(&person)[1], by(15.0, 12.0));
        person.window.get_by_label("Move").scroll_to_me();
        person.look();
        person.click("Move");
        drag(&mut person, by(15.0, 12.0), by(18.0, -8.0));
        is_there(&ends(&person)[1], by(18.0, -8.0));
        // By keys, and the picture comes along.
        person.tab_to("Arrow 1, end");
        for _ in 0..12 {
            person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        }
        is_there(&ends(&person)[1], by(138.0, -8.0));
        let at = place(&person, by(138.0, -8.0));
        assert!(video(&person).contains(at), "{size}: {at:?}");
        person.tab_to("Text");
        person.press(Key::Enter);
        person.tab_to("Video. ");
        person.press(Key::Enter);
        person.type_text("ramp, 20°");
        person.press(Key::Enter);
        assert_eq!(drawn(&person)[1]["figure"]["text"]["words"], "ramp, 20°");
        assert_eq!(written(&person, "ramp, 20°").len(), 1, "{size}");
    }
}
