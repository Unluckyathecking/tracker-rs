//! A person at the window, with real video, real tracking and real input events.

mod clips;
mod gap;
mod person;

use clips::phone;
use eframe::egui::{Key, Modifiers, Role, Vec2, pos2};
use egui_kittest::kittest::Queryable;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::model::{Aim, Kind, Step, Tool, Way};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::track::Miss;

/// From nothing to a correct graph in at most this many actions. An action is a
/// click, a drag, a key pressed, a file dropped, or typing into one box.
const MOST_ACTIONS: usize = 6;

fn open_sample(person: &mut Person<'_>) {
    person.click("Try the sample clip");
    person.wait("the clip to open", |p| p.shows_video());
}

fn graph_the_sample(person: &mut Person<'_>) {
    open_sample(person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
}

fn gravity(person: &Person<'_>) -> f64 {
    let (_, fit) = person.session().fit().expect("a curve was chosen");
    let fit = fit.as_ref().expect("it fits");
    assert_eq!(fit.model, Model::Parabola);
    -fit.parameters[2].value
}

fn assert_graph_is_right(person: &Person<'_>) {
    let session = person.session();
    assert_eq!(session.trouble(), None);
    assert_eq!(session.graph().label, "Position up, y (m)");
    let rows = &session.analysis().rows;
    assert_eq!(rows.len(), demo::FRAMES);
    for row in rows {
        let (at, real) = (row.state.position, demo::place(row.state.time));
        let (dx, dy) = (at.x.value - real.x, at.y.value - real.y);
        assert!(dx.hypot(dy) < 0.01, "frame {}: {dx} {dy}", row.frame);
    }
}

/// In the smallest window that has to work and in a full one.
#[test]
fn a_clip_becomes_a_correct_graph_in_a_few_actions() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert_graph_is_right(&person);
        println!("to the graph: {} {:#?}", person.did.len(), person.did);
        assert!(person.did.len() <= MOST_ACTIONS, "{:#?}", person.did);

        person.click("Parabola");
        assert!(person.did.len() <= MOST_ACTIONS, "{:#?}", person.did);
        let g = gravity(&person);
        assert!((g / demo::G - 1.0).abs() < 0.005, "{g}");
    }
}

/// No mouse at all.
#[test]
fn the_keyboard_is_enough() {
    let mut person = Person::at(LAPTOP);
    person.tab_to("Try the sample clip");
    person.press(Key::Enter);
    person.wait("the clip to open", |p| p.shows_video());

    person.tab_to("Video. ");
    go_to(&mut person, Point::new(320.0, 240.0), RULE.0);
    person.press(Key::Enter);
    go_to(&mut person, RULE.0, RULE.1);
    person.press(Key::Enter);
    person.type_text("1");
    person.press(Key::Enter);

    person.tab_to("Video. ");
    let ball = demo::pixel(0.0);
    go_to(&mut person, Point::new(320.0, 240.0), ball);
    person.press(Key::Enter);
    person.wait("tracking to end", |p| p.is_tracked());
    assert_graph_is_right(&person);

    person.tab_to("Parabola");
    person.press(Key::Space);
    let g = gravity(&person);
    assert!((g / demo::G - 1.0).abs() < 0.005, "{g}");

    person.tab_to("Zero point");
    person.press(Key::ArrowUp);
    let zero = person.session().project().zero().place;
    let start = person.session().object().marks[&0].pixel;
    assert!((start.y - zero.y - 1.0).abs() < 1e-3, "{start:?} {zero:?}");
}

/// Move the cross with the arrow keys, ten pixels at a time and then one.
fn go_to(person: &mut Person<'_>, from: Point, to: Point) {
    let ways = [
        (to.x - from.x, Key::ArrowRight, Key::ArrowLeft),
        (to.y - from.y, Key::ArrowDown, Key::ArrowUp),
    ];
    for (far, on, back) in ways {
        let key = if far > 0.0 { on } else { back };
        let far = far.abs().round() as usize;
        for _ in 0..far / 10 {
            person.press_with(Modifiers::SHIFT, key);
        }
        for _ in 0..far % 10 {
            person.press(key);
        }
    }
}

#[test]
fn every_step_can_be_done_again_and_undone() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");

    person.click("Step: Length, done");
    person.click("Length");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("2");
    person.click("Set length");
    assert_eq!(person.session().step(), Step::Graph);
    let g = gravity(&person);
    assert!((g / (2.0 * demo::G) - 1.0).abs() < 0.005, "{g}");

    person.press_with(Modifiers::COMMAND, Key::Z);
    let g = gravity(&person);
    assert!((g / demo::G - 1.0).abs() < 0.005, "{g}");
    for _ in 0..3 {
        person.click("Undo");
    }
    assert_eq!(person.session().step(), Step::Length);
    for _ in 0..3 {
        person.press_with(Modifiers::COMMAND, Key::Y);
    }
    assert_eq!(person.session().step(), Step::Graph);
    assert!((gravity(&person) / demo::G - 1.0).abs() < 0.005);
}

/// The other way to a graph, for clips where nothing can be followed.
#[test]
fn a_clip_can_be_marked_by_hand() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        person.click("Mark by hand");
        let clicks = mark_all(&mut person);
        assert!((10..=35).contains(&clicks), "{clicks}");
        assert_eq!(person.session().object().marks.len(), clicks);
        person.click("Parabola");
        let g = gravity(&person);
        assert!((g / demo::G - 1.0).abs() < 0.01, "{g}");
    }
}

/// Click the ball in each frame that comes up, until there are no more.
fn mark_all(person: &mut Person<'_>) -> usize {
    let mut clicks = 0;
    while person.session().aim() == Aim::Object(Tool::Mark) {
        person.wait("the next picture", |p| p.window.state().is_up_to_date());
        let time = person.session().clip.time(person.session().frame());
        person.click_on_video(demo::pixel(time));
        clicks += 1;
        assert!(clicks <= demo::FRAMES, "marking never ends");
    }
    clicks
}

#[test]
fn keys_mend_what_was_marked_by_hand() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person.click_on_video(demo::pixel(0.0));
    let every = person.session().every();
    assert_eq!(person.session().frame(), every);
    let before = person.session().object().marks[&0].pixel;

    person.press(Key::ArrowRight);
    person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    let after = person.session().object().marks[&0].pixel;
    assert!((after - before).distance(Point::new(1.0, 10.0)) < 1e-6);
    // Both belong to one step of undo, and marking goes on.
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().object().marks[&0].pixel, before);
    assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));

    person.press(Key::Enter);
    assert_eq!(person.session().frame(), every);
    person.click("Skip this frame");
    assert_eq!(person.session().frame(), 2 * every);
    person.press(Key::Backspace);
    assert_eq!(person.session().frame(), 0);
    person.click("Done");
    assert_eq!(person.session().object().marks.len(), 1);
}

#[test]
fn a_frame_without_a_picture_is_named_and_passed_over() {
    let mut person = Person::with(LAPTOP_AT_200, Box::new(gap::Gap::new()));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    for frame in 0..gap::MISSING {
        assert_eq!(person.session().frame(), frame);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click_on_video(Point::new(20.0, 20.0));
    }
    person.wait("the gap", |p| p.window.state().is_up_to_date());
    person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text == "This frame has no picture."
    });
    // Nobody can see where the object is, so a click there is a slip.
    person.click_on_video(Point::new(30.0, 30.0));
    assert_eq!(person.session().object().marks.len(), gap::MISSING);
    person.click("Skip this frame");
    person.wait("the next picture", |p| p.window.state().is_up_to_date());
    person.click_on_video(Point::new(30.0, 30.0));
    let marks = &person.session().object().marks;
    assert!(marks.contains_key(&(gap::MISSING + 1)) && !marks.contains_key(&gap::MISSING));

    person.click("Done");
    person.press(Key::Home);
    person.press(Key::Space);
    person.wait("the end of the clip", |p| {
        p.session().frame() == gap::FRAMES - 1
    });
}

#[test]
fn the_graph_leads_back_to_the_video() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let plot = person.window.get_by(|node| {
        let label = node.label();
        label.is_some_and(|l| l.starts_with("Graph of Position up"))
    });
    let rect = plot.rect();
    let middle = pos2(rect.left() + 0.55 * rect.width(), rect.center().y);
    person.click_at(middle);
    let frame = person.session().frame();
    assert!((25..=35).contains(&frame), "{frame}");
    person.wait("its picture", |p| p.window.state().is_up_to_date());

    person.click("Move point");
    assert_eq!(person.session().tool(), Some(Tool::Mark));
    let at = person.session().object().marks[&frame].pixel;
    person.click_on_video(at);
    let marks = &person.session().object().marks;
    assert!(marks[&frame].run.is_none() && marks[&frame].pixel.distance(at) < 1.0);
    let every = person.session().every();
    assert_eq!(person.session().frame(), frame + every);
    person.click("Done");
}

#[test]
fn points_after_it_went_wrong_are_tracked_again() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let first_run = person.session().object().marks[&0].run;
        person.press(Key::Home);
        for _ in 0..20 {
            person.press(Key::ArrowRight);
        }
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click("It went wrong here");
        assert_eq!(person.session().object().marks.len(), 20);
        let time = person.session().clip.time(20);
        person.click_on_video(demo::pixel(time));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_graph_is_right(&person);
        let marks = &person.session().object().marks;
        assert!(marks[&19].run == first_run && marks[&20].run != first_run);
    }
}

/// With 1366 by 768 pixels, less the bar with the window's title. What makes the
/// result doubtful has to stay in sight there too.
#[test]
fn the_graph_is_large_enough_on_a_small_screen() {
    let mut heights = Vec::new();
    for scale in [2.0, 1.5, 1.25] {
        let size = Vec2::new(1366.0, 748.0) / scale;
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        heights.push((scale, "points", scale * person.graph_height()));
        person.click("Parabola");
        heights.push((scale, "curve", scale * person.graph_height()));
        let session = person.window.state_mut().desk.session_mut().unwrap();
        session.draw(Kind::Velocity, Way::Up);
        person.look();
        heights.push((scale, "velocity", scale * person.graph_height()));

        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        person.click("Parabola");
        person.find("No scale is set, so lengths are in pixels.");
        heights.push((scale, "a warning", scale * person.graph_height()));
    }
    println!("{heights:#?}");
    let least = heights.iter().map(|h| h.2).fold(f32::INFINITY, f32::min);
    assert!(least >= 250.0, "{heights:#?}");
}

#[test]
fn more_detail_says_nothing_twice_and_keeps_each_number_on_one_line() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        let window = &person.window;
        let more = window.query_by_label("More detail");
        assert!(more.is_none(), "at {size} there is nothing more to say");
        // There is no room for all of it beside the buttons in the smaller window.
        let hint = window.query_by_label("Click a point to see that moment.");
        assert_eq!(hint.is_some(), size == LAPTOP, "at {size}");

        person.click("Parabola");
        if size == LAPTOP_AT_200 {
            person.click("More detail");
        }
        let window = &person.window;
        let warning = "No scale is set, so lengths are in pixels.";
        assert_eq!(window.get_all_by_label(warning).count(), 1, "at {size}");
        for name in ["Start position", "Start velocity"] {
            let number = window.get_by_label_contains(name);
            let height = number.rect().height();
            // One row is at most 28 high, and a second line makes it 38 or more.
            assert!(height < 32.0, "{name} is {height} high at {size}");
        }
    }
}

fn new_folder(name: &str) -> PathBuf {
    let name = format!("tracker-app-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Windows refuses while a file is still being read, which ends soon after its
/// window has closed.
fn once_free(act: impl Fn() -> std::io::Result<()>) {
    let start = Instant::now();
    while let Err(why) = act() {
        assert!(start.elapsed() < Duration::from_secs(20), "{why}");
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn losing_the_object_stops_and_one_click_carries_on() {
    let folder = new_folder("lost");
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&clips::hidden(&folder));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to stop", |p| p.is_tracked());

    let trouble = person.session().trouble().expect("the post hides it");
    assert!((20..30).contains(&trouble.frame), "{trouble:?}");
    assert!(matches!(trouble.why, Miss::Unlike | Miss::Ambiguous));
    assert_eq!(person.session().frame(), trouble.frame);
    person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text.starts_with("Tracking stopped at")
    });
    person.find("Finish here");

    // Move along to where it shows again, and click it.
    let seen = 50;
    let tape = person.window.get_by_label("Frame").rect();
    let part = seen as f32 / (demo::FRAMES - 1) as f32;
    let x = tape.left() + 8.0 + part * (tape.width() - 16.0);
    person.click_at(pos2(x, tape.center().y));
    assert_eq!(person.session().frame(), seen);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    person.click_on_video(demo::pixel(seen as f64 / 60.0));
    person.wait("tracking to end", |p| p.is_tracked());
    assert_eq!(person.session().trouble(), None);
    let marks = &person.session().object().marks;
    assert!(marks.contains_key(&0) && marks.contains_key(&(demo::FRAMES - 1)));
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn a_saved_project_opens_as_it_was() {
    let folder = new_folder("saved");
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let project = person.session().project().clone();
    let saved = |p: &Person<'_>| !p.session().is_unsaved();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", saved);

    let table = folder.join("throw.csv");
    person.window.state_mut().desk.save_table_to(table.clone());
    person.wait("the table", |_| table.is_file());
    let lines = std::fs::read_to_string(&table).unwrap().lines().count();
    assert!(lines > demo::FRAMES, "{lines}");

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(person.session().step(), Step::Graph);
    assert!((gravity(&person) / demo::G - 1.0).abs() < 0.005);
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn a_project_whose_video_moved_asks_where_it_is() {
    let folder = new_folder("moved");
    let (video, file) = (folder.join("throw.mp4"), folder.join("throw.motion"));
    demo::write(&video).unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&video);
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    let marks = person.session().object().marks.clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());

    drop(person);
    let moved = folder.join("somewhere else.mp4");
    once_free(|| std::fs::rename(&video, &moved));
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&file);
    person.wait("the question", |p| {
        p.window.state().desk.missing().is_some()
    });
    person.find("Find the video");
    person.drop_file(&moved);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().object().marks, marks);
    assert!(person.is_tracked());
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// Large upright pictures and hundreds of points, in the smallest window.
#[test]
fn a_long_clip_from_a_phone_stays_quick() {
    let folder = new_folder("phone");
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&phone::write(&folder));
    person.wait("the clip to open", |p| p.shows_video());
    let foot = Point::new(900.0, 1700.0);
    let top = Point::new(foot.x, foot.y - phone::PIXELS_PER_METRE);
    person.drag_on_video(foot, top);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_on_video(phone::pixel(0.0));
    let start = Instant::now();
    person.wait("tracking to end", |p| p.is_tracked());
    let tracking = start.elapsed();
    assert_eq!(person.session().trouble(), None);
    assert_eq!(person.session().object().marks.len(), phone::FRAMES);

    person.click("Parabola");
    let g = gravity(&person);
    assert!((g / demo::G - 1.0).abs() < 0.01, "{g}");
    for name in ["It went wrong here", "Move point", "Slow motion?", "Menu"] {
        person.find(name);
    }

    // With everything worked out again each time, as when a point is moved.
    let mut slowest = Duration::ZERO;
    for _ in 0..5 {
        let start = Instant::now();
        person.press_with(Modifiers::COMMAND, Key::Z);
        person.press_with(Modifiers::COMMAND, Key::Y);
        slowest = slowest.max(start.elapsed());
    }
    println!("tracked in {tracking:?}, undone and redone in {slowest:?}, g = {g}");
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// Everything that can be drawn, in a small window and a large one. The harness
/// fails on a control without a name and on a letter that no font has.
#[test]
fn every_graph_and_dialog_can_be_drawn() {
    for size in [LAPTOP_AT_200, LAPTOP, Vec2::new(480.0, 320.0)] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for model in Model::ALL {
            for kind in Kind::ALL {
                for way in [Way::Across, Way::Up, Way::Overall] {
                    let desk = &mut person.window.state_mut().desk;
                    let session = desk.session_mut().unwrap();
                    session.set_curve(Some(model));
                    session.draw(kind, way);
                    person.look();
                }
            }
        }
        for dialog in ["Keyboard shortcuts", "About Open Physics Tracker"] {
            person.click("Menu");
            person.click(dialog);
            if dialog.starts_with("About") {
                person
                    .window
                    .get_by_label("Not connected with Open Source Physics or its Tracker program.");
            }
            person.click("Close");
        }
    }
}
