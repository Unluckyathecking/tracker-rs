//! A computer that is slow to draw gets smaller pictures. Nothing measured may change.

use crate::clips::phone;
use crate::gap::Gap;
use crate::person::{LAPTOP, LAPTOP_AT_200, Person};
use eframe::egui::Key;
use std::path::Path;
use tracker_core::geom::Point;
use tracker_core::project::Project;

/// Everything that is done by pointing at the picture, and what came of it.
fn measure(clip: &Path, draw_less: bool) -> Project {
    let mut person = Person::at(LAPTOP);
    if draw_less {
        person.window.state_mut().draw_less();
    }
    person.drop_file(clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.wait("the picture", |p| p.window.state().is_up_to_date());
    let foot = Point::new(900.0, 1700.0);
    let top = Point::new(foot.x, foot.y - phone::PIXELS_PER_METRE);
    person.drag_on_video(foot, top);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_on_video(phone::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("Move point");
    person.click_on_video(Point::new(333.0, 777.0));
    person.session().project().clone()
}

#[test]
fn smaller_pictures_change_no_result() {
    let folder = std::env::temp_dir().join(format!("less-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let clip = phone::write(&folder);
    let full = measure(&clip, false);
    assert!(full.objects[0].marks.len() > phone::FRAMES / 2);
    assert_eq!(measure(&clip, true), full);
    // Windows lets go of the clip a moment after the window has closed.
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn it_is_said_once_that_the_computer_is_slow() {
    for size in [LAPTOP, LAPTOP_AT_200] {
        let mut person = Person::with(size, Box::new(Gap::new()));
        person.window.state_mut().draw_less();
        person.wait("the clip to open", |p| p.shows_video());
        assert!(person.sees("This computer draws slowly"));
        person.click("OK");
        assert!(!person.sees("This computer draws slowly"));
        assert!(person.shows_video());
    }
}
