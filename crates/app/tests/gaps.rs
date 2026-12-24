//! A person looks for missing points, and fills a short gap with estimates.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_core::demo;

const LOST: [usize; 3] = [28, 29, 30];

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

fn estimated(person: &Person<'_>) -> Vec<usize> {
    person.session().estimates().map(|e| e.frame).collect()
}

/// What hollow points are is in sight.
fn assert_told(person: &Person<'_>) {
    let told = "Hollow points are estimates, not measurements.";
    let told = person.window.get_by_label(told).rect();
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(told), "{told:?}");
}

#[test]
fn a_gap_is_found_filled_undone_and_left_empty_again() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert!(person.window.query_by_label("See 1 gap").is_none());
        drop(person);

        let mut person = Person::at(size);
        with_gap(&mut person, &LOST);
        person.click("Parabola");
        let session = person.session();
        let (project, analysis) = (session.project().clone(), session.analysis().clone());
        let (table, fit) = (session.table_text(), format!("{:?}", session.fit()));

        person.click("See 1 gap");
        person.find("Frames 28 to 30");
        assert!(person.sees("no speed, curve or average uses them"));
        person.click("Go to frame 28");
        assert_eq!(person.session().frame(), 28);
        // Nothing is filled by itself.
        assert!(estimated(&person).is_empty());
        person.click("Estimate frames 28 to 30");
        assert_eq!(estimated(&person), LOST);
        assert!(person.sees("They take the motion to be smooth."));
        for estimate in person.session().estimates() {
            let off = estimate.pixel - demo::pixel(demo::time(estimate.frame));
            assert!(off.length() < 1.0, "{off:?}");
        }

        let session = person.session();
        assert_eq!(session.analysis(), &analysis);
        assert_eq!(session.table_text(), table);
        assert_eq!(format!("{:?}", session.fit()), fit);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &project);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(estimated(&person), LOST);
        // They are on the graph, which says so and draws them apart from the points.
        person.press(Key::Escape);
        let graph = person.session().graph();
        assert_eq!((graph.estimates.len(), graph.gaps.len()), (3, 1));
        assert_eq!(graph.dots.len(), analysis.rows.len());
        assert_told(&person);
        // As a pixel on the screen of the laptop.
        let height = LAPTOP.x / size.x * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");
        // With the explanations open and closed.
        person.click("More detail");
        assert_told(&person);
        person.click("See 1 gap");
        person.click("Remove estimates for frames 28 to 30");
        assert_eq!(person.session().project(), &project);
    }
}

/// No mouse at all.
#[test]
fn a_gap_can_be_filled_with_the_keyboard() {
    let mut person = Person::at(LAPTOP_AT_200);
    with_gap(&mut person, &LOST);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("missing");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("gaps"));
    person.tab_to("Go to frame 28");
    person.press(Key::Enter);
    assert_eq!(person.session().frame(), 28);
    person.tab_to("Estimate frames 28 to 30");
    person.press(Key::Enter);
    assert_eq!(estimated(&person), LOST);
}

#[test]
fn a_gap_that_is_not_safe_to_fill_says_why() {
    let mut person = Person::at(LAPTOP_AT_200);
    with_gap(&mut person, &[2, 3]);
    let project = person.session().project().clone();
    person.click("See 1 gap");
    person.click("Estimate frames 2 to 3");
    assert!(person.sees("needs at least 6 measured points"));
    assert_eq!(person.session().project(), &project);
}

#[test]
fn estimates_are_there_when_the_project_is_opened_again() {
    let folder = std::env::temp_dir().join(format!("tracker-gaps-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    with_gap(&mut person, &LOST);
    person.click("See 1 gap");
    person.click("Estimate frames 28 to 30");
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let project = person.session().project().clone();
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(estimated(&person), LOST);
    person.click("See 1 gap");
    person.find("Remove estimates for frames 28 to 30");
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
