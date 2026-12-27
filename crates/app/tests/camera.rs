//! A person whose camera was tilted, or whose lens bends the picture.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Role};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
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

fn take(person: &mut Person<'_>, search: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(search);
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("camera"), "{search}");
}

/// How far to the right the ball went.
fn across(session: &Session) -> f64 {
    let rows = &session.analysis().rows;
    rows.last().unwrap().state.position.x.value
}

/// Four clicks and both sides, without using them yet.
fn place_rule(person: &mut Person<'_>, width: &str) {
    // A double click is a slip.
    person.click_on_video(RULE[0]);
    for corner in RULE {
        person.click_on_video(corner);
    }
    // The first box has the keyboard already.
    person.type_text(width);
    person.press(Key::Enter);
    person.type_text("1");
}

#[test]
fn nobody_meets_it_on_the_way_to_the_graph() {
    let mut person = Person::at(LAPTOP);
    let hidden = |person: &Person<'_>| {
        for word in [
            "Camera correction",
            "ectangle",
            "Tilted camera",
            "traight edge",
        ] {
            assert!(!person.sees(word), "{word}");
        }
    };
    graph_the_sample(&mut person);
    hidden(&person);
}

#[test]
fn four_clicks_and_two_numbers_set_the_scale() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "tilted");
        place_rule(&mut person, "10 cm");
        assert!(person.sees("Going by your clicks"), "at {size}");
        assert!(person.sees("Only motion flat against the rectangle comes out right."));
        assert!(!person.session().project().calibration.has_rectangle());
        person.press(Key::Enter);
        assert!(person.session().project().calibration.has_rectangle());
        assert_eq!(person.session().aim(), Aim::Object(Default::default()));

        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        let real = 1.6 * (demo::time(demo::FRAMES - 1) - demo::time(0));
        // In the unit that was typed first.
        assert_eq!(person.session().project().calibration.unit, "cm");
        let found = across(person.session()) / 100.0;
        assert!((found / real - 1.0).abs() < 0.1, "{found} is not {real}");

        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(!person.session().project().calibration.has_rectangle());
        assert_eq!(person.session().step(), Step::Length);
    }
}

#[test]
fn a_rectangle_can_be_placed_and_moved_with_the_keyboard() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person, "rectangle");
    assert!(person.sees("Lengths come from your line of 1 m."));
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
    // It says so before anything changes.
    assert!(person.sees("Nothing changes before you press"));
    assert!(person.sees("The rectangle takes the place of the length that was set."));
    assert_eq!(person.session().project(), &before);
    person.tab_to("Corner 1");
    person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    person.click("Use this rectangle");
    let scale = person.session().project().calibration.scale;
    let Some(Scale::Rectangle { corners, .. }) = scale else {
        panic!("{scale:?}")
    };
    let moved = Point::new(8.0, 430.0);
    assert!(corners[0].distance(moved) < 1.0, "{corners:?}");
    assert!(corners[1].distance(RULE[3]) < 1.0, "{corners:?}");
    assert_eq!(person.session().aim(), Aim::Nothing);
    person.find("What to draw");

    // What is set can be seen again and changed.
    take(&mut person, "rectangle");
    person.find("Corner 1");
    // It is in use, so there is nothing to press.
    assert!(!person.sees("Nothing changes before you press"));
    assert!(person.sees("Lengths come from your rectangle of 0.1 by 1 m."));
    person.press(Key::Escape);
    assert_eq!(person.session().project().calibration.scale, scale);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project(), &before);
}

/// A wide, low board as it is seen from aside and above. Its right side is the lowest.
const BOARD: [Point; 4] = [
    Point::new(100.0, 300.0),
    Point::new(400.0, 360.0),
    Point::new(400.0, 310.0),
    Point::new(100.0, 260.0),
];

fn set_corners(person: &Person<'_>) -> [Point; 4] {
    let scale = person.session().project().calibration.scale;
    let Some(Scale::Rectangle { corners, .. }) = scale else {
        panic!("{scale:?}")
    };
    corners
}

#[test]
fn the_width_is_shown_and_can_be_changed() {
    for size in [SMALLEST, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "tilted");
        for k in [2, 0, 3, 1] {
            person.click_on_video(BOARD[k]);
        }
        person.type_text("2");
        person.press(Key::Enter);
        person.type_text("0.2");
        person.press(Key::Enter);
        let near = |found: [Point; 4], real: [usize; 4]| {
            let real = real.map(|k| BOARD[k]);
            let is_near = found.iter().zip(real).all(|(a, b)| a.distance(b) < 2.0);
            assert!(is_near, "{found:?} at {size}");
        };
        near(set_corners(&person), [0, 1, 2, 3]);

        take(&mut person, "tilted");
        person
            .window
            .get_by_label("Turn width and height")
            .scroll_to_me();
        person.look();
        person.look();
        person.click("Turn width and height");
        assert!(person.sees("Nothing changes before you press"));
        near(set_corners(&person), [0, 1, 2, 3]);
        person
            .window
            .get_by_label("Use this rectangle")
            .scroll_to_me();
        person.look();
        person.look();
        person.click("Use this rectangle");
        near(set_corners(&person), [1, 2, 3, 0]);
        // It opens as it was left.
        take(&mut person, "tilted");
        assert!(!person.sees("Nothing changes before you press"));
    }
}

#[test]
fn three_points_are_too_few_for_an_edge() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take(&mut person, "bent");
    person.click("Bent edges");
    // The same number as the strip and the button go by.
    assert!(person.sees("Use at least 4 points, better more"));
    for (x, y) in [(60.0, 430.0), (330.0, 420.0), (600.0, 430.0)] {
        person.click_on_video(Point::new(x, y));
    }
    assert!(person.sees("at least 4 points"));
    assert!(person.window.query_by_label("Use this edge").is_none());
}

#[test]
fn a_line_replaces_the_rectangle_and_the_strip_says_so() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person, "tilted");
    place_rule(&mut person, "0.1");
    person.press(Key::Enter);
    person.click("Your rectangle is 0.1 by 1 m");
    assert!(person.sees("Lengths come from your rectangle."));
    person.drag_on_video(Point::new(31.0, 170.0), Point::new(31.0, 430.0));
    assert!(person.sees("This line replaces your rectangle."));
    assert!(person.session().project().calibration.has_rectangle());
    person.type_text("1");
    person.press(Key::Enter);
    assert!(!person.session().project().calibration.has_rectangle());
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(person.session().project().calibration.has_rectangle());
}

#[test]
fn leaving_halfway_changes_nothing() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person, "tilted");
    for corner in &RULE[..3] {
        person.click_on_video(*corner);
    }
    assert!(person.window.query_by_label("Use this rectangle").is_none());
    person.press(Key::Escape);
    assert_eq!(person.session().aim(), Aim::Length);
    take(&mut person, "tilted");
    assert!(person.window.query_by_label("Corner 1").is_none());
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
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let before = person.session().project().clone();
        take(&mut person, "fisheye");
        person.click("Bent edges");
        for point in bent(&person) {
            person.click_on_video(point);
        }
        assert!(person.sees("Going by your clicks"), "at {size}");
        assert!(person.sees("The length that you set still counts."));
        assert_eq!(person.session().project(), &before);
        person.click("Use this edge");
        let calibration = &person.session().project().calibration;
        let bulge = calibration.lens.bulge;
        assert!((bulge + 0.12).abs() < 0.02, "{bulge}");
        assert_eq!(calibration.edge.len(), 5);
        // The length still counts.
        assert_eq!(calibration.scale, before.calibration.scale);
        assert_eq!(person.session().aim(), Aim::Nothing);

        // It opens on what is set.
        take(&mut person, "fisheye");
        person.find("Point on the edge 5");
        assert!(person.sees("The lens is corrected."));
        person.press(Key::Escape);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn a_straight_edge_has_nothing_to_correct() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take(&mut person, "bent");
    person.click("Bent edges");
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
    take(&mut person, "tilted");
    place_rule(&mut person, "0.1");
    person.press(Key::Enter);
    take(&mut person, "tilted");
    person.click("Bent edges");
    for point in bent(&person) {
        person.click_on_video(point);
    }
    person.click("Use this edge");
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    assert!(project.calibration.has_rectangle() && !project.calibration.edge.is_empty());
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Or the next click would miss its corner by as much.
#[test]
fn the_picture_stays_where_it_is_between_clicks() {
    let mut person = Person::at(SMALLEST);
    open_sample(&mut person);
    take(&mut person, "tilted");
    let place = |person: &Person<'_>| person.on_screen(RULE[0]);
    let before = place(&person);
    for corner in RULE {
        person.click_on_video(corner);
        assert_eq!(place(&person), before);
    }
    person.type_text("0.1");
    person.press(Key::Enter);
    person.type_text("1");
    assert!(person.sees("Nothing changes before you press"));
    assert_eq!(place(&person), before);
    person.click("Bent edges");
    for point in bent(&person) {
        assert_eq!(place(&person), before);
        person.click_on_video(point);
    }
    assert!(person.sees("Nothing changes before you press"));
    assert_eq!(place(&person), before);
}

/// "Done" is the larger button, and four clicks and two numbers were gone with it.
#[test]
fn done_keeps_a_rectangle_that_was_not_used_yet() {
    for size in [SMALLEST, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "tilted");
        place_rule(&mut person, "10 cm");
        person.click("Done");
        assert!(!person.session().project().calibration.has_rectangle());
        take(&mut person, "tilted");
        assert!(person.sees("Going by your clicks"), "at {size}");
        person.click("Use this rectangle");
        assert!(person.session().project().calibration.has_rectangle());
    }
}

#[test]
fn done_keeps_an_edge_that_was_not_used_yet() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    take(&mut person, "fisheye");
    person.click("Bent edges");
    for point in bent(&person) {
        person.click_on_video(point);
    }
    person.click("Done");
    take(&mut person, "fisheye");
    person.click("Use this edge");
    assert_eq!(person.session().project().calibration.edge.len(), 5);
}

#[test]
fn the_name_of_a_side_stays_beside_its_box() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person, "tilted");
        place_rule(&mut person, "10 cm");
        for side in ["Width", "Height"] {
            let name = person
                .window
                .get_by(|node| {
                    node.role() == Role::Label && node.value().is_some_and(|text| text == side)
                })
                .rect();
            let named = format!("{side} of the rectangle");
            let field = person.window.get_by_label(&named).rect();
            let is_beside = name.y_range().contains(field.center().y);
            assert!(is_beside && name.right() < field.left(), "{side} at {size}");
        }
    }
}
