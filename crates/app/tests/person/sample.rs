//! What most people at the window begin with.

use super::Person;
use eframe::egui::{Key, Modifiers};
use tracker_app::model::Step;
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

pub fn open_sample(person: &mut Person<'_>) {
    person.click("Try the sample clip");
    person.wait("the clip to open", |p| p.shows_video());
}

/// Put the scale along the rule, and follow the ball to a graph. Returns whether the
/// program asked which object was meant.
pub fn graph_the_sample(person: &mut Person<'_>) -> bool {
    open_sample(person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
    let has_asked = person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    has_asked
}

/// Move the cross with the arrow keys, ten pixels at a time and then one.
pub fn go_to(person: &mut Person<'_>, from: Point, to: Point) {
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
