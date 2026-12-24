//! A person whose camera was tilted, or whose lens bends the picture.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Session, Step};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

/// The metre rule in the sample clip, which is a tenth as wide. Not in order.
const RULE: [Point; 4] = [
    Point::new(44.0, 170.0),
    Point::new(18.0, 430.0),
    Point::new(18.0, 170.0),
    Point::new(44.0, 430.0),
];

fn take(person: &mut Person<'_>, search: &str, key: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(search);
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some(key));
}

/// How far to the right the ball went.
fn across(session: &Session) -> f64 {
    let rows = &session.analysis().rows;
    rows.last().unwrap().state.position.x.value
}

#[test]
fn four_clicks_and_two_numbers_set_the_scale() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "tilted", "tilt");
        for corner in RULE {
            person.click_on_video(corner);
        }
        // The first box has the keyboard already.
        person.type_text("10 cm");
        assert!(!person.sees("Judging by your clicks"));
        person.press(Key::Enter);
        person.type_text("1");
        assert!(person.sees("As it would be measured"));
        assert!(!person.session().has_rectangle());
        person.press(Key::Enter);
        assert!(person.session().has_rectangle());
        assert_eq!(person.session().aim(), Aim::Object(Default::default()));

        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        let real = 1.6 * (demo::time(demo::FRAMES - 1) - demo::time(0));
        // In the unit that was typed first.
        assert_eq!(person.session().project().calibration.unit, "cm");
        let found = across(person.session()) / 100.0;
        assert!((found / real - 1.0).abs() < 0.1, "{found} is not {real}");

        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(!person.session().has_rectangle());
        assert_eq!(person.session().step(), Step::Length);
    }
}

#[test]
fn a_rectangle_can_be_placed_and_moved_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person, "rectangle", "tilt");
    person.tab_to("Video. ");
    let mut at = Point::new(320.0, 240.0);
    for corner in RULE {
        go_to(&mut person, at, corner);
        person.press(Key::Enter);
        at = corner;
    }
    person.type_text("0.1");
    person.press(Key::Enter);
    person.type_text("1");
    person.tab_to("Corner 1 of the rectangle");
    person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    person.click("Use this rectangle");
    let scale = person.session().project().calibration.scale;
    let Some(Scale::Rectangle { corners, .. }) = scale else {
        panic!("{scale:?}")
    };
    assert!(
        corners[0].distance(Point::new(8.0, 430.0)) < 1.0,
        "{corners:?}"
    );
    assert!(corners[1].distance(RULE[3]) < 1.0, "{corners:?}");
    assert_eq!(person.session().aim(), Aim::Nothing);
    person.find("What to draw");

    // What is set can be seen again and changed.
    take(&mut person, "rectangle", "tilt");
    person.find("Corner 1 of the rectangle");
    person.press(Key::Escape);
    assert_eq!(person.session().project().calibration.scale, scale);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project(), &before);
}

#[test]
fn leaving_halfway_changes_nothing() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person, "tilted", "tilt");
    for corner in &RULE[..3] {
        person.click_on_video(*corner);
    }
    assert!(person.window.query_by_label("Use this rectangle").is_none());
    person.press(Key::Escape);
    assert_eq!(person.session().aim(), Aim::Length);
    take(&mut person, "tilted", "tilt");
    assert!(
        person
            .window
            .query_by_label("Corner 1 of the rectangle")
            .is_none()
    );
    assert_eq!(person.session().project(), &before);
}

/// An edge along the floor, as a wide lens would bend it.
fn bent(person: &Person<'_>) -> Vec<Point> {
    let mut project: Project = person.session().project().clone();
    project.calibration.lens.bulge = -0.12;
    project.calibration.scale = None;
    project.calibration.origin = Some(Point::new(320.0, 240.0));
    let mapping = project.mapping().unwrap();
    let across = [-250.0, -120.0, 0.0, 120.0, 250.0];
    across
        .map(|x| mapping.to_pixel(Point::new(x, -170.0)))
        .to_vec()
}

#[test]
fn a_bent_edge_is_clicked_and_undone() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let before = person.session().project().clone();
        take(&mut person, "fisheye", "lens");
        for point in bent(&person) {
            person.click_on_video(point);
        }
        assert!(person.sees("Judging by your clicks"));
        person.click("Use this edge");
        let bulge = person.session().project().calibration.lens.bulge;
        assert!((bulge + 0.12).abs() < 0.02, "{bulge}");
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn a_straight_edge_has_nothing_to_correct() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take(&mut person, "bent", "lens");
    for x in [60.0, 200.0, 330.0, 460.0, 600.0] {
        person.click_on_video(Point::new(x, 430.0));
    }
    assert!(person.sees("nothing to correct"));
    let button = person.window.get_by_label("Use this edge");
    assert!(button.accesskit_node().is_disabled());
}

#[test]
fn a_corrected_clip_is_saved_and_opened_again() {
    let folder = std::env::temp_dir().join(format!("tracker-camera-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "tilted", "tilt");
    for corner in RULE {
        person.click_on_video(corner);
    }
    person.type_text("0.1");
    person.press(Key::Enter);
    person.type_text("1");
    person.press(Key::Enter);
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    assert!(person.session().has_rectangle());
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
