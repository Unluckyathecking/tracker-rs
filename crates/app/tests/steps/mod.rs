//! The known length, the axes and the filming speed.

use super::*;
use tracker_core::calibration::Scale;

/// Whether the line on show runs between these places, give or take a pixel.
fn has_line(person: &Person<'_>, from: Point, to: Point) -> bool {
    let line = person.session().line();
    line.is_some_and(|(a, b)| a.distance(from) < 1.0 && b.distance(to) < 1.0)
}

#[test]
fn two_clicks_draw_the_line_as_a_drag_does() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        let line_elsewhere = (Point::new(300.0, 60.0), Point::new(420.0, 60.0));
        for (from, to) in [RULE, line_elsewhere] {
            person.click_on_video(from);
            // A length typed now would be for a line that has only one end.
            assert!(person.window.query_by_label("Length").is_none());
            assert!(person.sees("Click the other end."), "at {size}");
            person.click_on_video(to);
            assert!(has_line(&person, from, to), "at {size}");
            person.type_text("1");
            person.press(Key::Enter);
            assert_eq!(person.session().step(), Step::Object);
            // The second time there is a line already.
            person.click("Step: Length, done");
        }
    }
}

#[test]
fn opening_the_menu_for_slow_motion_changes_nothing() {
    for rate in [0.5, 0.0] {
        let mut person = Person::with(LAPTOP, Box::new(gap::Gap::at_rate(rate)));
        person.wait("the clip to open", |p| p.shows_video());
        person.click("Slow motion?");
        person.find("Not slow motion");
        assert_eq!(person.session().project().filmed_at, None, "{rate}");
        assert!(!person.session().is_unsaved());
    }
}

/// Whether the unit comes before the number or after it.
#[test]
fn the_keyboard_goes_back_to_the_length_once_a_unit_is_chosen() {
    for is_first in [true, false] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        if !is_first {
            person.type_text("100");
        }
        person.click("Unit of length");
        person.click("cm");
        if is_first {
            person.type_text("100");
        }
        person.press(Key::Enter);
        assert_eq!(person.session().step(), Step::Object, "{is_first}");
        assert_eq!(length(&person), (100.0, "cm"), "{is_first}");
    }
}

/// The length of the line, and its unit.
fn length<'a>(person: &'a Person<'_>) -> (f64, &'a str) {
    let calibration = &person.session().project().calibration;
    match calibration.scale {
        Some(Scale::Line { length, .. }) => (length, calibration.unit.as_str()),
        _ => panic!("{calibration:?}"),
    }
}

/// Or 30 typed over 1 would be 130.
#[test]
fn a_number_typed_after_choosing_a_unit_takes_the_place_of_the_old_one() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    assert_eq!(length(&person), (1.0, "m"));
    person.click("Step: Length, done");
    person.click("Unit of length");
    person.click("cm");
    person.type_text("30");
    person.press(Key::Enter);
    assert_eq!(length(&person), (30.0, "cm"));
}

#[test]
fn the_axes_tilt_with_a_drag() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let level = person.session().graph();
    let (zero, arrow) = (
        person.find("Zero point"),
        person.find("Direction of the axes"),
    );
    let tilted = zero + Vec2::angled(-0.3) * zero.distance(arrow);
    person.drag(arrow, tilted);
    let angle = person.session().project().calibration.angle;
    assert!((angle - 0.3).abs() < 0.01, "{angle}");
    // The same places are now read along other directions.
    let last = |graph: &tracker_app::model::Graph| graph.dots.last().unwrap().value;
    let turned = person.session().graph();
    assert!((last(&turned) - last(&level)).abs() > 0.1);
    person.click("Undo");
    assert_eq!(person.session().graph(), level);
}

#[test]
fn the_line_ends_at_the_last_movement_of_a_drag() {
    for is_finger in [false, true] {
        let mut person = Person::at(LAPTOP);
        open_sample(&mut person);
        let (from, to) = (person.on_screen(RULE.0), person.on_screen(RULE.1));
        person.drag_heard_late(from, to, is_finger);
        let line = person.session().line();
        assert!(has_line(&person, RULE.0, RULE.1), "{line:?}, {is_finger}");
        person.type_text("1");
        person.press(Key::Enter);
        assert_eq!(length(&person), (1.0, "m"));

        person.click("Step: Length, done");
        let elsewhere = Point::new(300.0, 60.0);
        let (end, to) = (
            person.find("Second end of the line"),
            person.on_screen(elsewhere),
        );
        person.drag_heard_late(end, to, is_finger);
        let line = person.session().line();
        assert!(
            has_line(&person, RULE.0, elsewhere),
            "{line:?}, {is_finger}"
        );
    }
}

/// Of the axes and the fitted part.
#[test]
fn handles_go_along_with_the_last_movement_of_a_drag() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let (zero, arrow) = (
        person.find("Zero point"),
        person.find("Direction of the axes"),
    );
    let (start, end) = (
        person.find("Start of the fitted part"),
        person.find("End of the fitted part"),
    );
    let tilted = zero + Vec2::angled(-0.3) * zero.distance(arrow);
    let moves = [
        ("zero", zero, zero + Vec2::new(60.0, -40.0)),
        ("axes", arrow, tilted),
        ("fitted part", start, start.lerp(end, 0.4)),
    ];
    for (name, from, to) in moves {
        let before = person.session().project().clone();
        person.drag(from, to);
        let right = place_of_handles(&person);
        person.click("Undo");
        assert_ne!(place_of_handles(&person), right, "{name}");
        for is_finger in [false, true] {
            assert_eq!(person.session().project(), &before, "{name}");
            person.drag_heard_late(from, to, is_finger);
            let found = place_of_handles(&person);
            let is_right = found.iter().zip(right).all(|(a, b)| (a - b).abs() < 0.01);
            let name = format!("{name}, {is_finger}");
            assert!(is_right, "{name}: {found:?}, not {right:?}");
            person.click("Undo");
        }
    }
}

/// The zero point, the angle of the axes, and the start of the fitted part.
fn place_of_handles(person: &Person<'_>) -> [f64; 4] {
    let session = person.session();
    let calibration = &session.project().calibration;
    let start = session.fitted_stretch().expect("a curve is drawn").0;
    let origin = calibration.origin.unwrap_or_default();
    [origin.x, origin.y, calibration.angle, start]
}
