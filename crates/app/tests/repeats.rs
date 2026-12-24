//! A person who films the same thing again.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Role};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::{go_to, graph_the_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::{Path, PathBuf};
use tracker_app::model::{Aim, Step};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

/// How much faster time goes in the second clip. Its acceleration is this squared times
/// that of the sample.
const FASTER: f64 = 1.02;

/// The sample throw with everything faster, beside the same rule.
fn second_throw(folder: &Path) -> PathBuf {
    let path = folder.join("second throw.mp4");
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let pictures = (0..demo::FRAMES).map(|frame| {
        let t = FASTER * frame as f64 / 60.0;
        let (centre, angle) = (demo::pixel(t), 5.0 * t);
        let mut picture = scene.render(Pose { centre, angle }, frame as u64);
        let rows = picture.data.chunks_mut(scene.width);
        for row in rows.take(430).skip(170) {
            row[18..44].fill(230);
        }
        picture
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

/// A folder of its own for each test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("tracker-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn take_tool(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("average");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("repeats"));
}

/// The first number in the panel that has this unit.
fn number(person: &Person<'_>, unit: &str) -> f64 {
    let has = |node: &AccessKitNode<'_>| {
        node.role() == Role::Label && node.value().is_some_and(|value| value.ends_with(unit))
    };
    let found = person.window.query_all_by(has).next();
    let text = found.and_then(|node| node.accesskit_node().value());
    let text = text.unwrap_or_else(|| panic!("nothing in {unit}"));
    let number = text.trim_start_matches('(').replace('−', "-");
    let number = number.split_whitespace().next().unwrap().parse();
    number.unwrap_or_else(|why| panic!("{text}: {why}"))
}

/// A first run with its curve, and the tool in hand.
fn first_run(person: &mut Person<'_>) {
    graph_the_sample(person);
    person.click("Parabola");
    take_tool(person);
    assert!(person.sees("An average needs two runs or more."));
}

fn wait_for_second(person: &mut Person<'_>, path: &Path) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    person.wait("the next clip", |p| {
        p.shows_video() && p.session().clip.name == name
    });
}

/// The sample has 9.81, and the next clip 4 % more.
fn average() -> f64 {
    -demo::G * (1.0 + FASTER.powi(2)) / 2.0
}

#[test]
fn the_next_clip_needs_only_a_look_at_the_line_and_a_click() {
    let folder = folder("repeats");
    let clip = second_throw(&folder);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        first_run(&mut person);
        person.click("Another run like this");
        let question = person.question();
        person.answer(question, &clip);
        // The first run is not lost by accident.
        assert!(person.sees("Its numbers stay in the list of runs."));
        person.click("Open without saving");
        wait_for_second(&mut person, &clip);

        // The old line is on show, and counts for nothing yet.
        assert_eq!(person.session().step(), Step::Length);
        assert!(person.session().is_drafting());
        assert_eq!(person.session().project().calibration.scale, None);
        assert!(person.sees("Does this line still fit?"), "at {size}");
        // What was said of the last line does not hold for this one.
        person.find("Same distance away?");
        person.find("First end of the line");
        person.click("Set length");
        assert_eq!(person.session().step(), Step::Object);
        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());

        take_tool(&mut person);
        assert!(person.sees("Average of 2 runs"), "at {size}");
        let found = number(&person, "m s⁻²");
        assert!((found - average()).abs() < 0.1, "{found}");
        assert!(person.sees("from how much the runs differ"));
        assert!(person.sees("from placing the line on the known length"));

        assert!(!person.sees("where t = 0 is"));
        person.click("Number to average");
        person.click("Velocity at t = 0, v0");
        assert!(person.sees("where t = 0 is"));
        assert!(!person.sees("where the zero of the axes is"));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(!person.sees("where t = 0 is"));
        person.click("Number to average");
        person.click("Position at t = 0, y0");
        assert!(person.sees("where t = 0 is") && person.sees("where the zero of the axes is"));
        person.press_with(Modifiers::COMMAND, Key::Z);

        person.click("Run 1");
        assert!(person.sees("Left out: Run 1."));
        assert!(person.sees("An average needs two runs or more."));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("Average of 2 runs"));
        person.press(Key::Escape);
        person.find("What to draw");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The tool must not take one of them without a word.
#[test]
fn a_clip_with_a_second_object_says_that_it_is_no_run_yet() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        first_run(&mut person);
        assert!(person.sees("Object in "), "at {size}");
        person.press(Key::Escape);
        person.click("Add another object");
        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        take_tool(&mut person);
        assert!(person.sees("Only a clip with one object"), "at {size}");
        assert!(!person.sees("An average needs"), "at {size}");

        person.press(Key::Escape);
        person.click("Change Object B");
        person.click("Remove object");
        take_tool(&mut person);
        assert!(person.sees("Object A in "), "at {size}");
        assert!(person.sees("An average needs two runs or more."));
    }
}

/// A straight line through a fall. The panel has no ± anywhere then.
#[test]
fn an_average_of_curves_that_miss_their_points_has_no_plus_or_minus() {
    let folder = folder("repeats-misses");
    let clip = second_throw(&folder);
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Straight line");
    take_tool(&mut person);
    person.click("Another run like this");
    let question = person.question();
    person.answer(question, &clip);
    person.click("Open without saving");
    wait_for_second(&mut person, &clip);
    person.click("Set length");
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    take_tool(&mut person);
    assert!(person.sees("Average of 2 runs."));
    assert!(
        person.sees("points in Run 1 and Run 2, so the uncertainty of the average is not known.")
    );
    let ends = |node: &AccessKitNode<'_>| {
        node.role() == Role::Label
            && node
                .value()
                .is_some_and(|value| value.ends_with(", uncertainty not known"))
    };
    // The average and both runs.
    assert_eq!(person.window.query_all_by(ends).count(), 3);
    assert!(!person.sees("±"));
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Go on from a run with tilted axes and slow motion, which the next clip asks about.
fn go_on_with_old_axes(person: &mut Person<'_>, clip: &Path) {
    first_run(person);
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.turn_axes(0.1);
    session.set_filmed_at(Some(240.0));
    person.look();
    person.click("Another run like this");
    let question = person.question();
    person.answer(question, clip);
    person.click("Open without saving");
    wait_for_second(person, clip);
}

/// The longest question there is leaves room for the length and its button.
#[test]
fn axes_and_slow_motion_from_the_last_clip_are_asked_about() {
    let folder = folder("repeats-axes");
    let clip = second_throw(&folder);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        go_on_with_old_axes(&mut person, &clip);
        let project = person.session().project();
        assert_eq!(project.calibration.angle, 0.1);
        assert_eq!(project.filmed_at, Some(240.0));
        let asked = "Does the line fit, and was this filmed at 240 frames a second too?";
        assert!(person.sees(asked), "at {size}");
        assert!(person.sees("Check the axes on the graph step too."));
        person.find("First end of the line");
        person.find("Second end of the line");
        person.click("Set length");
        assert_eq!(person.session().step(), Step::Object);
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The question gets shorter at the first movement, which leaves more room for the video.
#[test]
fn a_new_line_begins_and_ends_where_it_was_drawn() {
    let folder = folder("repeats-redrawn");
    let clip = second_throw(&folder);
    let ends = [170.0, 430.0].map(|y| Point::new(131.0, y));
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        go_on_with_old_axes(&mut person, &clip);
        let before = person.on_screen(ends[0]);
        person.drag_on_video(ends[0], ends[1]);
        assert!(person.sees("How long is it really?"), "at {size}");
        if size == LAPTOP_AT_200 {
            assert_ne!(person.on_screen(ends[0]), before);
        }
        let (a, b) = person.session().line().expect("a line");
        assert!(a.distance(ends[0]) < 0.01, "{a:?} at {size}");
        assert!(b.distance(ends[1]) < 0.01, "{b:?} at {size}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// No mouse at all.
#[test]
fn the_next_clip_can_be_done_with_the_keyboard() {
    let folder = folder("repeats-keys");
    let clip = second_throw(&folder);
    let mut person = Person::at(LAPTOP);
    first_run(&mut person);
    person.tab_to("Another run like this");
    person.press(Key::Enter);
    let question = person.question();
    person.answer(question, &clip);
    person.tab_to("Open without saving");
    person.press(Key::Enter);
    wait_for_second(&mut person, &clip);
    person.tab_to("Set length");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
    person.tab_to("Video. ");
    go_to(&mut person, Point::new(320.0, 240.0), demo::pixel(0.0));
    person.press(Key::Enter);
    // The first shows what would be tracked, and the second says yes to it.
    person.wait("the circle", |p| p.session().aim() == Aim::Outline);
    person.press(Key::Enter);
    person.wait("tracking to end", |p| p.is_tracked());

    take_tool(&mut person);
    assert!(person.sees("Average of 2 runs"));
    person.tab_to("Run 2, this clip");
    person.press(Key::Enter);
    assert!(person.sees("Left out: Run 2."));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_runs_are_saved_with_the_last_clip() {
    let folder = folder("repeats-saved");
    let clip = second_throw(&folder);
    let mut person = Person::at(LAPTOP);
    first_run(&mut person);
    person.click("Another run like this");
    let question = person.question();
    person.answer(question, &clip);
    // The first run gets a file of its own, and the next clip opens after that.
    person.click("Save");
    let question = person.question();
    let first = folder.join("first throw.motion");
    person.answer(question, &first);
    wait_for_second(&mut person, &clip);
    person.click("Set length");
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    take_tool(&mut person);
    let before = number(&person, "m s⁻²");
    let first = Project::open(&first).unwrap();
    assert_eq!(first.objects[0].marks.len(), demo::FRAMES);
    assert_eq!(first.tools.len(), 0);
    // The file dialog that the window has asked for.
    let file = folder.join("second throw.motion");
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(&Project::open(&file).unwrap(), person.session().project());
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.window.state_mut().desk.open_file(file);
    person.wait("the project to open", |p| p.shows_video());
    take_tool(&mut person);
    assert_eq!(number(&person, "m s⁻²"), before);
    assert!(person.sees("Earlier runs are as they were"));
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A wrong clip must not be the end of the list.
#[test]
fn a_wrong_clip_can_be_passed_over() {
    let folder = folder("repeats-wrong");
    let clip = second_throw(&folder);
    let wrong = folder.join("wrong clip.mp4");
    std::fs::copy(&clip, &wrong).unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    first_run(&mut person);
    person.click("Another run like this");
    let question = person.question();
    person.answer(question, &wrong);
    person.click("Open without saving");
    wait_for_second(&mut person, &wrong);

    take_tool(&mut person);
    assert!(person.sees("This clip has no points yet."));
    person.click("Go on without this clip");
    let question = person.question();
    person.answer(question, &clip);
    assert!(person.sees("The runs before it are kept."));
    person.click("Open without saving");
    wait_for_second(&mut person, &clip);
    assert!(person.sees("Does this line still fit?"));
    person.click("Set length");
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    take_tool(&mut person);
    assert!(person.sees("Average of 2 runs"));
    assert!(person.sees("sample throw.mp4") && !person.sees("wrong clip.mp4"));
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
