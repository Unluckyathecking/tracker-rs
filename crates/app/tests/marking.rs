//! A person marks an object by hand, one click after another in the same rhythm.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use person::sample::open_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

/// The graph used to open after the first click. The video then became smaller, and the next
/// click, already on its way, landed somewhere else.
#[test]
fn the_video_stays_where_it_is_from_the_first_click_on() {
    stays(|person| {
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
    });
}

/// The button that leads back to the guide is beside the others then.
#[test]
fn the_video_stays_where_it_is_while_a_guide_waits() {
    stays(|person| {
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("practical");
        person.press(Key::Enter);
        for name in ["g by free fall", "Go and click it"] {
            person.window.get_by_label(name).scroll_to_me();
            person.look();
            person.click(name);
        }
        person.find("Guide");
    });
}

/// Mark by hand after this, at many sizes.
fn stays(before_marking: impl Fn(&mut Person<'_>)) {
    let corners = [Point::new(0.0, 0.0), Point::new(640.0, 480.0)];
    let others = [vec2(480.0, 700.0), vec2(600.0, 400.0), vec2(800.0, 600.0)];
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP].into_iter().chain(others) {
        let mut person = Person::at(size);
        open_sample(&mut person);
        before_marking(&mut person);
        person.click("Mark by hand");
        let place = |person: &Person<'_>| corners.map(|corner| person.on_screen(corner));
        let before = place(&person);
        for n in 0..5 {
            let frame = person.session().frame();
            // The words keep the width that they need.
            let title = if n == 0 {
                "Click the middle of the object."
            } else {
                "Click where the object is now."
            };
            let title = person.window.get_by_label(title).rect();
            assert!(
                title.height() < 30.0,
                "{title:?} before click {n} at {size}"
            );
            person.click_on_video(demo::pixel(person.session().clip.time(frame)));
            assert_eq!(place(&person), before, "after click {n} at {size}");
            person.wait("the next picture", |p| p.window.state().is_up_to_date());
            assert_eq!(place(&person), before, "after picture {n} at {size}");
        }
        assert_eq!(person.session().object().marks.len(), 5);
        // Other words are there in a frame with its point.
        person.click("Back one frame");
        person.wait("the picture before", |p| p.window.state().is_up_to_date());
        assert!(person.sees("Arrow keys move") || person.sees("This frame has its point"));
        assert_eq!(place(&person), before, "in a frame before at {size}");
    }
}
