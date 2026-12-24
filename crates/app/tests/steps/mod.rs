//! The known length, the axes and the filming speed.

use super::graph::shapes;
use super::*;
use eframe::egui::Shape;
use egui_kittest::kittest::NodeT;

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

fn tilt(person: &Person<'_>) -> f64 {
    let angle = person.session().project().calibration.angle;
    angle.to_degrees()
}

/// The angle drawn beside the axes.
fn angle_on_show(person: &Person<'_>) -> Option<String> {
    let text = |shape: Shape| match shape {
        Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    };
    let mut texts = shapes(person).into_iter().filter_map(text);
    texts.find(|text| text.ends_with('°'))
}

/// As for a camera that was held almost straight.
#[test]
fn the_axes_can_be_tilted_by_very_little() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let zero = person.find("Zero point");
        let to = |angle: f32, far: f32| zero + Vec2::angled(-angle.to_radians()) * far;
        for angle in [2.0, 1.0, -1.5, -9.0] {
            let arrow = person.find("Direction of the axes");
            person.drag_slowly(arrow, to(angle, 200.0));
            let told = tilt(&person);
            assert!((told - f64::from(angle)).abs() < 0.2, "{told}, not {angle}");
        }
        // Near the zero, no hand can tell a small angle from none.
        let arrow = person.find("Direction of the axes");
        person.drag_slowly(arrow, to(2.0, zero.distance(arrow)));
        assert_eq!(tilt(&person), 0.0, "at {size}");
    }
}

#[test]
fn keys_tilt_the_axes_by_a_tenth_of_a_degree() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert_eq!(angle_on_show(&person), None, "at {size}");
        person.tab_to("Direction of the axes");
        for (held, key, angle) in [
            (Modifiers::NONE, Key::ArrowUp, 0.1),
            (Modifiers::SHIFT, Key::ArrowUp, 1.1),
            (Modifiers::NONE, Key::ArrowRight, 1.2),
            (Modifiers::NONE, Key::ArrowLeft, 1.1),
            (Modifiers::SHIFT, Key::ArrowDown, 0.1),
            (Modifiers::NONE, Key::ArrowDown, 0.0),
            (Modifiers::NONE, Key::ArrowDown, -0.1),
        ] {
            person.press_with(held, key);
            let told = tilt(&person);
            assert!((told - angle).abs() < 1e-9, "{told}, not {angle}");
            let shown = format!("{angle:.1}°").replace('-', "−");
            assert_eq!(angle_on_show(&person), Some(shown), "at {size}");
        }
        let arrow = person.window.get_by_label("Direction of the axes");
        let read_out = arrow.accesskit_node().numeric_value();
        assert_eq!(read_out, Some(-0.1), "at {size}");
        person.click("Undo");
        assert_eq!(tilt(&person), 0.0, "all of it is one step");
    }
}
