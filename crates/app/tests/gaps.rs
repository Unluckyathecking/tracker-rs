//! A person looks for missing points, and fills a short gap with estimates.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::native::RULE;
use tracker_core::demo;

const LOST: [usize; 3] = [28, 29, 30];

const FILL: &str = "Estimate frames 28 to 30";
const EMPTY: &str = "Remove estimates for frames 28 to 30";

/// The sample with the points in these frames taken away, as if it was not found.
fn with_gap(person: &mut Person<'_>, frames: &[usize]) {
    graph_the_sample(person);
    for frame in frames {
        person.press(Key::Home);
        for _ in 0..*frame {
            person.press(Key::ArrowRight);
        }
        assert_eq!(person.session().frame(), *frame);
        person.press(Key::Delete);
    }
}

/// The sample's ball is fast, so every place has to be looked at. These are the ones that
/// the estimates need.
fn check_beside(person: &mut Person<'_>) {
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    for frame in (22..28).chain(31..37) {
        session.show(frame);
        session.confirm();
    }
    person.look();
}

/// Find the tool in the list by another name than its own.
fn take_tool(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("missing");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("gaps"));
}

/// The frame and the estimated place, as the saved table has them.
fn estimated(person: &Person<'_>) -> Vec<(usize, f64, f64)> {
    let table = person.session().table();
    let column = |name: &str| table.columns().iter().find(|c| c.name == name);
    let (Some(x), Some(y)) = (column("Estimated x"), column("Estimated y")) else {
        return Vec::new();
    };
    let frame = &table.columns()[0];
    let row = |row| {
        let of = |c: &tracker_core::table::Column| Some(c.value(row)?.value());
        Some((of(frame)? as usize, of(x)?, of(y)?))
    };
    (0..table.rows()).filter_map(row).collect()
}

fn frames(person: &Person<'_>) -> Vec<usize> {
    estimated(person).iter().map(|(frame, ..)| *frame).collect()
}

/// Whether all of it is in the window, and the panel has not run over the controls.
fn is_in_sight(person: &Person<'_>, label: &str) -> bool {
    let all = person.window.ctx.content_rect();
    let there = person.window.get_by_label(label).rect();
    let play = person.window.get_by_label("Play").rect();
    all.contains_rect(there) && !there.intersects(play)
}

fn a_gap_is_found_filled_undone_and_left_empty_again(size: Vec2) {
    let mut person = Person::at(size);
    with_gap(&mut person, &LOST);
    check_beside(&mut person);
    let session = person.session();
    let (project, analysis) = (session.project().clone(), session.analysis().clone());
    let (table, dots) = (session.table_text(), session.graph().dots.len());

    take_tool(&mut person);
    person.find("Frames 28 to 30");
    assert!(is_in_sight(&person, FILL), "at {size}");
    person.click("Go to frame 28");
    assert_eq!(person.session().frame(), 28);
    // Nothing is filled by itself.
    assert_eq!(person.session().table_text(), table);
    person.click(FILL);
    assert_eq!(frames(&person), LOST);
    assert!(is_in_sight(&person, EMPTY), "at {size}");
    assert!(person.sees("These are estimates, not measurements."));
    assert!(person.sees("Hollow points are estimates"));
    assert!(person.sees("Frame 28, estimated: x = "));

    let session = person.session();
    assert_eq!(session.analysis(), &analysis);
    assert_eq!(session.graph().dots.len(), dots);
    let scale = session.analysis();
    let near = |frame: usize| scale.rows.iter().find(|row| row.frame == frame).unwrap();
    let (before, after) = (near(27).state.position, near(31).state.position);
    for (frame, x, _) in estimated(&person) {
        assert!(before.x.value < x && x < after.x.value, "{frame}: {x}");
        let along = (demo::pixel(demo::time(frame)).x - demo::pixel(demo::time(27)).x)
            / (demo::pixel(demo::time(31)).x - demo::pixel(demo::time(27)).x);
        let truth = before.x.value + along * (after.x.value - before.x.value);
        assert!((x - truth).abs() < 0.01, "{frame}: {x} and {truth}");
    }

    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project(), &project);
    assert_eq!(person.session().table_text(), table);
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert_eq!(frames(&person), LOST);
    // They are kept when the tool is put away.
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    assert_eq!(frames(&person), LOST);
    take_tool(&mut person);
    person.click(EMPTY);
    assert_eq!(person.session().project(), &project);
}

#[test]
fn a_gap_is_filled_in_the_smallest_window() {
    a_gap_is_found_filled_undone_and_left_empty_again(SMALLEST);
}

#[test]
fn a_gap_is_filled_on_a_laptop_at_200_percent() {
    a_gap_is_found_filled_undone_and_left_empty_again(LAPTOP_AT_200);
}

#[test]
fn a_gap_is_filled_on_a_laptop() {
    a_gap_is_found_filled_undone_and_left_empty_again(LAPTOP);
}

/// No mouse at all.
#[test]
fn a_gap_can_be_filled_with_the_keyboard() {
    let mut person = Person::at(LAPTOP_AT_200);
    with_gap(&mut person, &LOST);
    check_beside(&mut person);
    take_tool(&mut person);
    person.tab_to("Go to frame 28");
    person.press(Key::Enter);
    assert_eq!(person.session().frame(), 28);
    person.tab_to(FILL);
    person.press(Key::Enter);
    assert_eq!(frames(&person), LOST);
}

#[test]
fn a_gap_that_is_not_safe_to_fill_says_why() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        with_gap(&mut person, &[2, 3]);
        let project = person.session().project().clone();
        take_tool(&mut person);
        person.click("Estimate frames 2 to 3");
        assert!(person.sees("needs at least 6 measured points"));
        assert_eq!(person.session().project(), &project);
        assert!(frames(&person).is_empty());
    }
}

/// Told which places to look at, a person looks at each and then fills the gap.
#[test]
fn places_that_nobody_has_checked_are_asked_for_first() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        with_gap(&mut person, &LOST);
        take_tool(&mut person);
        person.click(FILL);
        assert!(person.sees("Some places from frame 22 to 36 may be wrong"));
        assert!(frames(&person).is_empty());
        person.click("Done");
        assert_eq!(person.session().in_hand(), None);
        check_beside(&mut person);
        take_tool(&mut person);
        assert!(!person.sees("may be wrong, and nobody has checked"));
        person.click(FILL);
        assert_eq!(frames(&person), LOST);
    }
}

/// The graph shows the hole, so the tool may not say that nothing is missing.
#[test]
fn a_hole_left_by_hand_is_told_with_a_way_to_it() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        person.click("Mark by hand");
        for _ in 0..10 {
            let frame = person.session().frame();
            if (4..8).contains(&frame) {
                person.click("Skip this frame");
            } else {
                person.click_on_video(demo::pixel(person.session().clip.time(frame)));
            }
            person.wait("the next picture", |p| p.window.state().is_up_to_date());
        }
        person.click("Done");
        take_tool(&mut person);
        assert!(!person.sees("No points are missing"), "at {size}");
        assert!(
            person.sees("There are no points in these frames"),
            "at {size}"
        );
        assert!(person.sees("Frames 3 to 7"), "at {size}");
        person.click("Go to frame 3");
        assert_eq!(person.session().frame(), 3);
    }
}

#[test]
fn without_a_gap_the_tool_says_so() {
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    take_tool(&mut person);
    assert!(person.sees("No points are missing between the first one and the last."));
}

#[test]
fn estimates_are_there_when_the_project_is_opened_again() {
    let folder = std::env::temp_dir().join(format!("tracker-gaps-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    with_gap(&mut person, &LOST);
    check_beside(&mut person);
    take_tool(&mut person);
    person.click(FILL);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let project = person.session().project().clone();
    let table = person.session().table_text();
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(person.session().table_text(), table);
    assert_eq!(frames(&person), LOST);
    take_tool(&mut person);
    person.find(EMPTY);
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
