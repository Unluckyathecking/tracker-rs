//! Saving, and what would lose work.

use super::*;
use tracker_app::model::Request;
use tracker_core::export::FORMATS;

fn save(person: &mut Person<'_>, to: &Path) {
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, to);
}

fn is_saved(person: &Person<'_>) -> bool {
    !person.session().is_unsaved()
}

#[test]
fn a_saved_project_opens_as_it_was() {
    let folder = new_folder("saved");
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    save(&mut person, &file);
    person.wait("saving", is_saved);
    // It knows where from now on.
    person.click("Parabola");
    let project = person.session().project().clone();
    person.press_with(Modifiers::COMMAND, Key::S);
    person.wait("saving again", is_saved);

    let table = folder.join("throw.csv");
    person.click("Menu");
    person.click("Save table for a spreadsheet…");
    let question = person.question();
    person.answer(question, &table);
    person.wait("the table", |_| table.is_file());
    let lines = std::fs::read_to_string(&table).unwrap().lines().count();
    assert!(lines > demo::FRAMES, "{lines}");

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(person.session().step(), Step::Graph);
    assert!((gravity(&person) / demo::G - 1.0).abs() < 0.005);
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// Press the button that closes the window.
fn close(person: &mut Person<'_>) {
    person.window.state_mut().desk.quit();
    person.look();
}

fn asks_to_close(person: &mut Person<'_>) -> bool {
    person.window.state_mut().desk.take_requests() == [Request::Quit]
}

#[test]
fn closing_with_unsaved_work_asks_first() {
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    close(&mut person);
    person.find("Save your work first?");
    person.click("Cancel");
    assert!(!asks_to_close(&mut person) && !is_saved(&person));
    assert!(!person.sees("Save your work first?"));
    close(&mut person);
    person.click("Close without saving");
    assert!(asks_to_close(&mut person));
    assert!(person.window.state().desk.may_quit());
}

#[test]
fn a_save_that_is_refused_is_told_and_nothing_closes() {
    let folder = new_folder("refused");
    let taken = folder.join("throw.motion");
    std::fs::write(&taken, "mine").unwrap();
    let refused = "already a file called throw.motion";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        // Without its ending, as some dialogs hand it over.
        save(&mut person, &folder.join("throw"));
        assert!(person.sees(refused), "at {size}");
        person.click("OK");
        assert!(!person.sees(refused) && !is_saved(&person));

        close(&mut person);
        person.click("Save");
        let question = person.question();
        person.answer(question, &folder.join("throw"));
        assert!(person.sees(refused) && person.sees("Save your work first?"));
        assert!(!asks_to_close(&mut person) && !is_saved(&person));
        assert_eq!(std::fs::read_to_string(&taken).unwrap(), "mine");

        person.click("Save");
        let question = person.question();
        person.answer(question, &folder.join(format!("{}", size.x)));
        person.wait("saving", is_saved);
        assert!(asks_to_close(&mut person));
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}

#[test]
fn a_name_chosen_for_one_clip_does_not_save_the_next() {
    let folder = new_folder("next");
    let video = folder.join("other.mp4");
    demo::write(&video).unwrap();
    for name in ["throw.motion", "throw.csv"] {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        if name.ends_with("csv") {
            person.click("Menu");
            person.click("Save table for a spreadsheet…");
        } else {
            person.press_with(Modifiers::COMMAND, Key::S);
        }
        let question = person.question();
        person.drop_file(&video);
        person.click("Open without saving");
        person.wait("the other clip", |p| {
            p.shows_video() && p.session().clip.name == "other.mp4"
        });
        person.answer(question, &folder.join(name));
        assert!(person.sees("Not saved"), "{name}");
        assert_eq!(person.session().file, None);
        // Files are finished before the window is gone.
        drop(person);
        assert!(!folder.join(name).exists(), "{name}");
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// The usual one takes no more clicks than when it was the only one.
#[test]
fn the_menu_offers_every_format_in_the_list() {
    let folder = new_folder("formats");
    for size in [LAPTOP_AT_200, LAPTOP, Vec2::new(480.0, 320.0)] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for format in FORMATS {
            person.click("Menu");
            if *format == FORMATS[0] {
                person.click("Save table for a spreadsheet…");
            } else {
                person.click("Save table as");
                person.click(&format!("{}…", format.name));
            }
            let question = person.question();
            assert_eq!(question.request, Request::AskWhereToPutTable(format));
            let file = folder.join(format!("{}.{}", size.x, format.ending));
            person.answer(question, &file);
            person.wait("the table", |_| {
                file.metadata().is_ok_and(|file| file.len() > 0)
            });
            assert!(!person.sees("Not saved"));
        }
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}
