//! Saving a project that something else has changed, and closing while files are
//! still being written.

use super::*;
use tracker_app::model::Request;
use tracker_core::project::Project;

#[test]
fn a_project_changed_in_another_window_is_replaced_only_after_asking() {
    let folder = new_folder("two-windows");
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());

    let mut theirs = Project::open(&file).unwrap();
    theirs.filmed_at = Some(240.0);
    theirs.save(&file).unwrap();
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(person.session().is_unsaved());
    let is_asked = |p: &Person<'_>| p.window.state().desk.changed().is_some();
    person.press_with(Modifiers::COMMAND, Key::S);
    person.wait("the question", is_asked);
    person.find("Save a copy");
    person.click("Cancel");
    assert!(!is_asked(&person) && person.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), theirs);

    person.press_with(Modifiers::COMMAND, Key::S);
    person.wait("the question again", is_asked);
    person.click("Replace the other one");
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(&Project::open(&file).unwrap(), person.session().project());
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn closing_says_that_a_file_is_still_being_written() {
    // This one never says that anything was written.
    let mut person = Person::with(LAPTOP_AT_200, Box::new(gap::Gap::new()));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    person.click_on_video(Point::new(20.0, 20.0));
    let desk = &mut person.window.state_mut().desk;
    desk.save_to("on a dead drive.motion".into());
    person.press_with(Modifiers::COMMAND, Key::Q);
    person.window.get_by_label("Still saving");
    person.click("Cancel");
    let desk = &mut person.window.state_mut().desk;
    assert!(desk.leaving().is_none() && !desk.may_quit());

    person.press_with(Modifiers::COMMAND, Key::Q);
    person.click("Close without waiting");
    let desk = &mut person.window.state_mut().desk;
    assert!(desk.may_quit());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}
