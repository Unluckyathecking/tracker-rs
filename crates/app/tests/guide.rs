//! A student who is led through a practical.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;
mod swings;

use eframe::egui::{Key, Modifiers, Role, Vec2, vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::Path;
use swings::{G, LENGTH, MASS, RULE, STIFFNESS};
use tempfile::tempdir;
use tracker_app::model::{Aim, Step};
use tracker_core::analysis::Distance;
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

fn open(person: &mut Person<'_>, path: &Path) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    person.drop_file(path);
    person.wait("the clip", |p| {
        p.shows_video() && p.session().clip.name == name
    });
}

fn take_guide(person: &mut Person<'_>, practical: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("practical");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("guide"));
    press(person, practical);
}

/// Type into the box with this name, in place of what it says.
fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    press(person, name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
    person.press(Key::Enter);
}

/// Press a button of the panel, which scrolls when there is little room.
fn press(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.click(name);
}

/// Whether there is a button with this name now.
fn has(person: &Person<'_>, name: &str) -> bool {
    person.window.query_by_label(name).is_some()
}

/// The line with the result, its value and its ±.
fn result(person: &Person<'_>, symbol: &str) -> (String, f64, f64) {
    let start = format!("{symbol} = ");
    let is_it = |node: &AccessKitNode<'_>| {
        let text = node.value();
        node.role() == Role::Label && text.is_some_and(|text| text.starts_with(&start))
    };
    let all: Vec<_> = person.window.query_all_by(is_it).collect();
    let texts = all.iter().filter_map(|node| node.accesskit_node().value());
    let mut texts = texts.map(|text| text.replace('\u{a0}', " "));
    // That of the equation has no ±.
    let told = texts.find(|text| text.contains('±') || text.contains("not known"));
    let told = told.expect("a result");
    let numbers = told.trim_start_matches(&start).split(' ');
    let numbers: Vec<f64> = numbers.filter_map(|word| word.parse().ok()).collect();
    let half = numbers.get(1).copied().unwrap_or(f64::NAN);
    (told, numbers[0], half)
}

fn set_length(person: &mut Person<'_>) {
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    assert!(person.session().is_done(Step::Length));
}

fn follow(person: &mut Person<'_>, at: Point) {
    person.click_the_circle_at(at);
    person.wait("tracking to end", |p| p.is_tracked());
}

/// From the clip to g, with nothing done but what the guide says.
#[test]
fn a_pendulum_is_led_from_the_clip_to_g() {
    let folder = tempdir().unwrap();
    let clip = swings::pendulum(folder.path(), 6.0);
    for size in SIZES {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        take_guide(&mut person, "Pendulum");
        assert!(person.sees("Step 1 of 5: Set a known length."), "at {size}");

        press(&mut person, "Go and set it");
        assert_eq!(person.session().step(), Step::Length);
        assert_eq!(person.session().in_hand(), None);
        person.find("Guide");
        assert!(!has(&person, "Next step"));
        set_length(&mut person);
        // The object is next, and can be clicked at once. The guide is there to look at.
        assert_eq!(person.session().step(), Step::Object);
        assert!(!has(&person, "Next step"), "at {size}");
        person.click("Guide");
        assert!(person.sees("Step 2 of 5: Follow the object."), "at {size}");
        let has_room = size.y > 400.0;
        assert_eq!(person.sees("1. Set a known length: done"), has_room);
        person.press(Key::Escape);
        follow(&mut person, swings::bob(6.0)(0.0));
        person.click("Next step");
        assert!(person.sees("Step 3 of 5"), "at {size}");

        // Every swing dies away a little, so the plain one does not fit.
        press(&mut person, "Fit “Sine wave”");
        assert!(person.sees("The curve misses the points"), "at {size}");
        press(&mut person, "Fit “Fading sine wave”");
        assert!(person.sees("Step 5 of 5: Type L."), "at {size}");
        assert!(!person.sees("misses the points"));
        fill(&mut person, "Length of the pendulum, L", "70 cm");
        let (_, _, alone) = result(&person, "g");
        assert!(person.sees("You typed no ± for L"));
        fill(&mut person, "± on L", "2 mm");
        let (told, g, half) = result(&person, "g");
        assert!((g / G - 1.0).abs() < 0.005, "{told} at {size}");
        assert!(half > 1.5 * alone, "{told}, but {alone} without the ± of L");
        assert!(told.ends_with("m s⁻²"), "{told}");
        assert!(!person.sees("You typed no ± for L"));
        assert!(!person.sees("too wide"));

        fill(&mut person, "Compare g with", "9.81");
        assert!(
            person.sees("Your g agrees with 9.81 within the ±."),
            "{told}"
        );
        fill(&mut person, "Compare g with", "9.6");
        assert!(person.sees("Your g does not agree with 9.6"), "{told}");
        assert!(!person.sees("agrees with"), "{told}");
        let own = &person.session().project().objects[0];
        assert_eq!(own.marks.len(), 180);
        assert!((LENGTH - 0.7).abs() < 1e-12);
    }
}

#[test]
fn a_wide_swing_gets_a_remark_and_no_agreement() {
    let folder = tempdir().unwrap();
    let clip = swings::pendulum(folder.path(), 30.0);
    let mut person = Person::at(LAPTOP);
    open(&mut person, &clip);
    set_length(&mut person);
    follow(&mut person, swings::bob(30.0)(0.0));
    take_guide(&mut person, "Pendulum");
    press(&mut person, "Fit “Fading sine wave”");
    fill(&mut person, "Length of the pendulum, L", "0.7");
    fill(&mut person, "± on L", "2 mm");
    fill(&mut person, "Compare g with", "9.81");
    let (told, g, _) = result(&person, "g");
    assert!(g < 0.98 * G, "{told}");
    assert!(person.sees("That is too wide for the simple formula"));
    assert!(person.sees("% too small, which the ± does not count"));
    assert!(!person.sees("agrees with 9.81 within"), "{told}");
}

/// It needs no length, so the guide does not ask for one.
#[test]
fn a_mass_on_a_spring_gives_k_without_a_known_length() {
    let folder = tempdir().unwrap();
    let clip = swings::spring(folder.path());
    for size in SIZES {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        take_guide(&mut person, "Mass on a spring");
        assert!(person.sees("Step 1 of 4: Follow the object."), "at {size}");
        press(&mut person, "Go and click it");
        follow(&mut person, swings::weight(0.0));
        person.click("Next step");
        press(&mut person, "Fit “Sine wave”");
        fill(&mut person, "Mass on the spring, m", "200 g");
        fill(&mut person, "± on m", "1 g");
        let (told, k, half) = result(&person, "k");
        assert!((k / STIFFNESS - 1.0).abs() < 0.01, "{told} at {size}");
        assert!(half > 0.1 && told.ends_with("N m⁻¹"), "{told}");
        assert!((MASS - 0.2).abs() < 1e-12);
        fill(&mut person, "Compare k with", "25");
        assert!(person.sees("Your k agrees with 25 within the ±."), "{told}");
    }
}

/// The ball is held at first. The guide sees by itself when that is cut off.
#[test]
fn a_fall_needs_the_right_part_of_the_clip() {
    let folder = tempdir().unwrap();
    let clip = swings::fall(folder.path(), "fall.mp4");
    for size in SIZES {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        set_length(&mut person);
        follow(&mut person, swings::ball(0.0));
        take_guide(&mut person, "g by free fall");
        assert!(
            person.sees("Step 3 of 4: Choose the right part."),
            "at {size}"
        );
        press(&mut person, "Fit “Parabola”");
        // A result, but none that looks sure.
        assert!(result(&person, "g").0.contains("not known"), "at {size}");
        fill(&mut person, "Compare g with", "9.81");
        assert!(person.sees("nobody can say whether g agrees with 9.81"));
        assert!(!person.sees("within the ±"));

        press(&mut person, "Go and choose it");
        assert_eq!(person.session().step(), Step::Graph);
        assert!(!has(&person, "Next step"), "at {size}");
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.show(21);
        session.start_here();
        person.look();
        person.click("Next step");
        let (told, g, half) = result(&person, "g");
        assert!((g / G - 1.0).abs() < 0.01, "{told} at {size}");
        assert!(half < 0.15, "{told}");
        assert!(
            person.sees("Your g agrees with 9.81 within the ±."),
            "{told}"
        );
        // What the ± leaves out is in sight with the result, with nothing opened or moved.
        person.press(Key::Escape);
        person.click("Guide");
        let session = person.session();
        let said = session.left_out().expect("a length is in it").to_owned();
        for text in [&said, "g = 9"] {
            let there = person.window.get_by(|node| {
                let value = node.value().unwrap_or_default().replace('\u{a0}', " ");
                node.role() == Role::Label && value.contains(text) && !value.contains("Your")
            });
            let (there, play) = (there.rect(), person.window.get_by_label("Play").rect());
            let is_inside = person.window.ctx.content_rect().contains_rect(there);
            assert!(is_inside && !there.intersects(play), "{text} at {size}");
        }
    }
}

#[test]
fn it_can_be_left_at_any_time_and_nothing_is_lost() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        take_guide(&mut person, "g by free fall");
        press(&mut person, "Fit “Parabola”");
        fill(&mut person, "Compare g with", "9.81");
        let before = person.session().project().clone();
        let (told, g, _) = result(&person, "g");
        assert!((g / demo::G - 1.0).abs() < 0.02, "{told}");

        // Escape leaves it, and it waits.
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(!person.sees("g = 9"), "at {size}");
        person.click("Guide");
        assert_eq!(result(&person, "g").0, told);

        // Leaving for good takes its button away too.
        press(&mut person, "Leave the guide");
        assert_eq!(person.session().in_hand(), None);
        assert!(!has(&person, "Guide"), "at {size}");
        assert_eq!(person.session().project(), &before);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("practical");
        person.press(Key::Enter);
        assert_eq!(result(&person, "g").0, told);

        // Another practical keeps its own, and undo goes back to this one.
        press(&mut person, "Other practicals");
        press(&mut person, "Mass on a spring");
        assert!(person.sees("Step 2 of 4"), "at {size}");
        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert_eq!(result(&person, "g").0, told);

        // A step that is undone is to do again.
        person.press_with(Modifiers::COMMAND, Key::Z);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("3. Choose the right part"), "at {size}");
        assert!(!person.sees("g = 9"));
    }
}

/// The button that leads back finds the strip above the graph nearly full.
#[test]
fn its_button_leaves_room_for_the_others_and_for_warnings() {
    let folder = tempdir().unwrap();
    let clip = swings::fall(folder.path(), "fall.mp4");
    let mut person = Person::at(SMALLEST);
    open(&mut person, &clip);
    take_guide(&mut person, "g by free fall");
    press(&mut person, "Go and set it");
    set_length(&mut person);
    follow(&mut person, swings::ball(0.0));
    let buttons = |person: &Person<'_>| {
        let names = [
            "It went wrong here",
            "Move point",
            "Delete point",
            "Next step",
        ];
        names.map(|name| person.window.get_by_label(name).rect())
    };
    let is_free = |person: &Person<'_>| {
        let all = buttons(person);
        for pair in all.windows(2) {
            assert!(pair[0].right() < pair[1].left(), "{pair:?}");
        }
        assert!(all[0].left() > 0.0 && all[3].right() < SMALLEST.x);
        for node in person
            .window
            .query_all_by(|node| node.role() == Role::Label)
        {
            let over = all
                .iter()
                .find(|rect| rect.shrink(1.0).intersects(node.rect()));
            let said = node.accesskit_node().value();
            assert!(
                over.is_none() || said.is_none(),
                "{said:?} is over {over:?}"
            );
        }
    };
    is_free(&person);
    // A warning is not pushed out of sight.
    let session = person.window.state_mut().desk.session_mut().unwrap();
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    person.look();
    is_free(&person);
    let warning = person.session().warnings()[0].clone();
    let start: String = warning.chars().take(20).collect();
    assert!(person.sees(&start), "{warning}");
}

/// What cannot be read stays in its box, and the project keeps what it had.
#[test]
fn a_slip_in_a_box_says_what_to_type() {
    let folder = tempdir().unwrap();
    let clip = swings::spring(folder.path());
    let mut person = Person::at(LAPTOP);
    open(&mut person, &clip);
    person.click("Skip");
    follow(&mut person, swings::weight(0.0));
    take_guide(&mut person, "Mass on a spring");
    press(&mut person, "Fit “Sine wave”");
    fill(&mut person, "Mass on the spring, m", "two");
    assert!(person.sees("such as 200 g"));
    fill(&mut person, "± on m", "1 g");
    assert!(person.sees("Type the value itself first."));
    fill(&mut person, "Mass on the spring, m", "1,200 g");
    assert!(person.sees("could mean 1200 or 1.200"));
    fill(&mut person, "Mass on the spring, m", "0.2");
    let (told, _, half) = result(&person, "k");
    assert!(half > 0.1, "the ± typed before the mass counts: {told}");
    fill(&mut person, "± on m", "300 g");
    assert!(person.sees("has to be smaller"));
    assert_eq!(result(&person, "k").0, told);
}

/// Three clips of the same fall, the first two kept while the third is open.
#[test]
fn several_clips_give_one_result() {
    let folder = tempdir().unwrap();
    let names = ["first.mp4", "second.mp4"];
    let clips = names.map(|name| swings::fall(folder.path(), name));
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open(&mut person, &clips[0]);
        set_length(&mut person);
        follow(&mut person, swings::ball(0.0));
        cut_the_wait(&mut person);
        take_guide(&mut person, "g by free fall");
        press(&mut person, "Fit “Parabola”");
        fill(&mut person, "Compare g with", "9.81");
        let (_, first, alone) = result(&person, "g");
        press(&mut person, "Do it again");
        let question = person.question();
        person.answer(question, &clips[1]);
        person.click("Open without saving");
        person.wait("the next clip", |p| {
            p.shows_video() && p.session().clip.name == names[1]
        });

        // The guide has come along, and the usual steps are done in their places.
        person.click("Set length");
        follow(&mut person, swings::ball(0.0));
        cut_the_wait(&mut person);
        person.click("Guide");
        assert!(person.sees("This is the average of 2 clips."), "at {size}");
        let (told, g, half) = result(&person, "g");
        assert!((g / G - 1.0).abs() < 0.01 && half < 1.5 * alone, "{told}");
        assert!(
            person.sees("Your g agrees with 9.81 within the ±."),
            "{told}"
        );
        assert!(person.sees("from first.mp4") && person.sees("from second.mp4"));

        press(&mut person, "Clip 2, open now");
        assert!(!person.sees("This is the average"), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("This is the average of 2 clips."));
        assert!(first > 0.0);
    }
}

/// Go on with this video, and make a run of it like the ones before.
fn next_fall(person: &mut Person<'_>, clip: &Path) {
    let question = person.question();
    person.answer(question, clip);
    person.click("Open without saving");
    let name = clip.file_name().unwrap().to_string_lossy().into_owned();
    person.wait("the next clip", |p| {
        p.shows_video() && p.session().clip.name == name
    });
    person.click("Set length");
    follow(person, swings::ball(0.0));
    cut_the_wait(person);
}

fn cut_the_wait(person: &mut Person<'_>) {
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.show(21);
    session.start_here();
    person.look();
}

/// The clips before the open one that the guide and "Repeat runs" have.
fn lists(person: &Person<'_>) -> (usize, usize) {
    let tools = &person.session().project().tools;
    let guide = tools.get("guide");
    let guide = guide.and_then(|part| part["own"][0]["earlier"].as_array());
    let runs = tools.get("repeats");
    let runs = runs.and_then(|part| part["earlier"].as_array());
    (guide.map_or(0, Vec::len), runs.map_or(0, Vec::len))
}

/// Without a save there is no way back to the clip before, so nothing may be left there.
#[test]
fn going_on_loses_neither_what_was_just_typed_nor_the_list_of_another_tool() {
    let folder = tempdir().unwrap();
    let clips = ["one.mp4", "two.mp4", "three.mp4", "four.mp4"];
    let clips = clips.map(|name| swings::fall(folder.path(), name));
    let mut person = Person::at(LAPTOP);
    open(&mut person, &clips[0]);
    set_length(&mut person);
    follow(&mut person, swings::ball(0.0));
    cut_the_wait(&mut person);
    take_guide(&mut person, "g by free fall");
    press(&mut person, "Fit “Parabola”");

    // What cannot be read would be gone.
    fill(&mut person, "Compare g with", "ten");
    press(&mut person, "Do it again");
    assert!(person.sees("could not be read"));
    assert!(person.window.state_mut().desk.take_requests().is_empty());

    // Nobody has to press Enter first.
    press(&mut person, "Compare g with");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("9.7");
    press(&mut person, "Do it again");
    next_fall(&mut person, &clips[1]);
    let known = |person: &Person<'_>| {
        let guide = &person.session().project().tools["guide"];
        guide["own"][0]["known"].as_f64()
    };
    assert_eq!((known(&person), lists(&person)), (Some(9.7), (1, 0)));

    let take_runs = |person: &mut Person<'_>| {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("average");
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some("repeats"));
    };
    take_runs(&mut person);
    press(&mut person, "Another run like this");
    next_fall(&mut person, &clips[2]);
    assert_eq!((known(&person), lists(&person)), (Some(9.7), (2, 1)));

    person.click("Guide");
    assert!(person.sees("This is the average of 3 clips."));
    press(&mut person, "Do it again");
    next_fall(&mut person, &clips[3]);
    assert_eq!(lists(&person), (3, 2));
    take_runs(&mut person);
    assert!(person.sees("Average of 3 runs"));
}

#[test]
fn a_saved_project_goes_on_where_it_was() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_guide(&mut person, "g by free fall");
    press(&mut person, "Fit “Parabola”");
    fill(&mut person, "Compare g with", "9.81");
    let (told, _, _) = result(&person, "g");
    let folder = tempdir().unwrap();
    let file = folder.path().join("fall.motion");
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let project = person.session().project().clone();
    let again = Project::open(&file).unwrap();
    assert_eq!(again, project);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("free fall") && text.contains("9.81"),
        "{text}"
    );
    assert!(told.starts_with("g = 9"), "{told}");
}

/// In a narrow window that is not low, the words beside four buttons had two letters to a
/// line, and pushed the graph out of sight.
#[test]
fn its_button_leaves_room_for_the_graph_in_a_narrow_window() {
    let folder = tempdir().unwrap();
    let clip = swings::fall(folder.path(), "fall.mp4");
    for size in [vec2(480.0, 700.0), vec2(540.0, 640.0), vec2(600.0, 700.0)] {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        set_length(&mut person);
        follow(&mut person, swings::ball(0.0));
        take_guide(&mut person, "g by free fall");
        press(&mut person, "Go and choose it");
        person.find("Guide");
        let title = person.window.get_by_label("Here is your graph.").rect();
        assert!(title.height() < 30.0, "{title:?} at {size}");
        let button = person.window.get_by_label("It went wrong here").rect();
        assert!(!button.intersects(title), "{title:?} at {size}");
        let is_graph = |node: &AccessKitNode<'_>| {
            let label = node.label();
            label.is_some_and(|label| label.starts_with("Graph of"))
        };
        let graph = person.window.get_by(is_graph).rect().top();
        let below = person.window.get_by_label("Parabola").rect().top();
        assert!(below - graph > 60.0, "{graph} to {below} at {size}");
    }
}

/// The panel was left scrolled down to where the button was, below the result.
#[test]
fn the_result_comes_into_sight_and_the_next_clip_is_right_below_it() {
    let folder = tempdir().unwrap();
    let clip = swings::fall(folder.path(), "fall.mp4");
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open(&mut person, &clip);
        set_length(&mut person);
        follow(&mut person, swings::ball(0.0));
        cut_the_wait(&mut person);
        take_guide(&mut person, "g by free fall");
        press(&mut person, "Fit “Parabola”");
        let shows_result = |person: &Person<'_>| {
            let is_it = |text: String| text.starts_with("g = 9");
            let result = person
                .window
                .get_by(|node| node.role() == Role::Label && node.value().is_some_and(is_it))
                .rect();
            let play = person.window.get_by_label("Play").rect();
            let hint = person.window.get_by_label("Done").rect();
            assert!(result.top() > hint.bottom(), "{result:?} at {size}");
            assert!(result.bottom() < play.top(), "{result:?} at {size}");
        };
        shows_result(&person);
        let at = |name: &str| person.window.get_by_label(name).rect().top();
        assert!(at("Do it again") < at("How it was worked out"), "at {size}");

        // The same when the guide is opened again after its end was read.
        press(&mut person, "Leave the guide");
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("practical");
        person.press(Key::Enter);
        shows_result(&person);
    }
}
