//! A person who sets the scale with several marks along a ruler.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Step};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::Project;

/// Every 20 cm along the metre rule in the sample clip.
fn marks() -> [Point; 6] {
    [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|k| Point::new(31.0, 430.0 - 52.0 * k))
}

fn take(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("marks along");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("ruler"));
}

fn assert_set(project: &Project) {
    let calibration = &project.calibration;
    let Some(Scale::Line { length, .. }) = calibration.scale else {
        panic!("{calibration:?}")
    };
    assert_eq!((length, calibration.unit()), (100.0, "cm"));
    assert_eq!(calibration.marks_between.len(), 4);
}

#[test]
fn marks_are_clicked_and_set_the_scale() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take(&mut person);
        for mark in marks() {
            person.click_on_video(mark);
        }
        person.click("Distance between marks");
        person.type_text("20 cm");
        assert!(person.sees("Judging by your clicks"));
        assert!(person.sees("As it would be measured"));
        assert!(person.session().ruler_marks().is_none());
        person.press(Key::Enter);
        assert_set(person.session().project());
        assert_eq!(person.session().aim(), Aim::Object(Default::default()));

        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        let rows = &person.session().analysis().rows;
        let found = rows.last().unwrap().state.position.x.value;
        let real = 160.0 * (demo::time(demo::FRAMES - 1) - demo::time(0));
        assert!((found / real - 1.0).abs() < 0.1, "{found} is not {real}");

        for _ in 0..2 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(person.session().ruler_marks().is_none());
        assert_eq!(person.session().step(), Step::Length);
    }
}

#[test]
fn marks_can_be_placed_moved_and_saved_without_a_mouse() {
    let folder = std::env::temp_dir().join(format!("tracker-ruler-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    take(&mut person);
    person.tab_to("Video. ");
    let mut at = Point::new(320.0, 240.0);
    for mark in marks() {
        go_to(&mut person, at, mark);
        person.press(Key::Enter);
        at = mark;
    }
    person.tab_to("Mark 1 on the ruler");
    person.press(Key::ArrowLeft);
    person.tab_to("Distance between marks");
    person.type_text("20 cm");
    person.press(Key::Enter);
    let project = person.session().project().clone();
    assert_set(&project);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    std::fs::remove_dir_all(&folder).unwrap();

    // They can be seen again and changed.
    take(&mut person);
    person.find("Mark 6 on the ruler");
    person.click("Use only the two ends");
    assert!(person.session().ruler_marks().is_none() && person.session().line().is_some());
    for _ in 0..2 {
        person.press_with(Modifiers::COMMAND, Key::Z);
    }
    assert_eq!(person.session().project(), &before);
}
