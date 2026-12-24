//! Saving, and what would lose work.

use super::*;
use egui_kittest::kittest::{AccessKitNode, NodeT};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tracker_app::model::{Engine, Format, Job, News, Request};
use tracker_app::native::Native;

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

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert_eq!(person.session().step(), Step::Graph);
    assert!((gravity(&person) / demo::G - 1.0).abs() < 0.005);
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

fn choose(person: &mut Person<'_>, format: Format) {
    person.click("Export");
    person.click(&format!("{}…", format.name()));
}

/// Save the results and read the file.
fn export(person: &mut Person<'_>, format: Format, folder: &Path) -> Vec<u8> {
    let file = folder.join("throw").with_extension(format.ending());
    choose(person, format);
    let question = person.question();
    person.answer(question, &file);
    person.wait("the file", |p| {
        let desk = &p.window.state().desk;
        assert_eq!(desk.problem, None);
        desk.notice.is_some()
    });
    person.window.state_mut().desk.notice = None;
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    bytes
}

#[test]
fn results_leave_the_window_in_every_format() {
    let folder = new_folder("exports");
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let mut save = |format| export(&mut person, format, &folder);

        let table = String::from_utf8(save(Format::Csv)).unwrap();
        assert_eq!(table.lines().count(), demo::FRAMES + 1);
        assert!(table.starts_with("\u{feff}Frame,"), "{table}");
        assert!(table.contains(",\"y / m\","), "{table}");
        assert!(save(Format::Xlsx).starts_with(b"PK"));
        // A PNG file begins with its name and says how wide it is after 16 bytes.
        let png = save(Format::Png);
        assert!(png.starts_with(b"\x89PNG"));
        let width: [u8; 4] = png[16..20].try_into().unwrap();
        assert_eq!(u32::from_be_bytes(width), 2000);
        // The sample falls at 9.81 m/s².
        let svg = String::from_utf8(save(Format::Svg)).unwrap();
        assert!(svg.contains("a = (−9.8"), "{svg}");
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// Opens and tracks as usual, but does not touch the clipboard of whoever runs the test.
struct Copies {
    real: Native,
    copied: Rc<RefCell<Vec<String>>>,
    answer: Result<(), String>,
    news: Vec<News>,
}

impl Engine for Copies {
    fn start(&mut self, job: Job) {
        match job {
            Job::Copy(text) => {
                self.copied.borrow_mut().push(text);
                self.news.push(News::Copied(self.answer.clone()));
            }
            job => self.real.start(job),
        }
    }

    fn news(&mut self) -> Option<News> {
        self.news.pop().or_else(|| self.real.news())
    }
}

#[test]
fn the_table_can_be_copied_and_the_window_says_whether_it_was() {
    for answer in [Ok(()), Err("Nothing was copied.".to_owned())] {
        let copied = Rc::default();
        let engine = Copies {
            real: Native::new(Arc::new(|| {})),
            copied: Rc::clone(&copied),
            answer: answer.clone(),
            news: Vec::new(),
        };
        let mut person = Person::with(LAPTOP_AT_200, Box::new(engine));
        graph_the_sample(&mut person);
        person.click("Export");
        person.click("Copy for a spreadsheet");
        assert_eq!(person.sees("Copied."), answer.is_ok());
        assert_eq!(person.sees("Nothing was copied."), answer.is_err());

        let copied = copied.borrow();
        assert_eq!(*copied, [person.session().text_to_paste()]);
        let rows: Vec<Vec<&str>> = copied[0].lines().map(|l| l.split('\t').collect()).collect();
        assert_eq!(rows.len(), demo::FRAMES + 1);
        assert!(rows.iter().all(|row| row.len() == rows[0].len()));
    }
}

#[test]
fn the_smallest_window_has_its_exports_in_the_menu() {
    let mut person = Person::at(Vec2::new(480.0, 320.0));
    graph_the_sample(&mut person);
    person.click("Menu");
    let named = |node: &AccessKitNode<'_>| node.label().is_some_and(|l| l.starts_with("Export"));
    let at = person.window.get_by(named).rect().center();
    person.click_at(at);
    person.find("Copy for a spreadsheet");
    person.click(&format!("{}…", Format::Svg.name()));
    let asked = person.window.state_mut().desk.take_requests();
    assert_eq!(asked, [Request::AskWhereToExport(Format::Svg)]);
}

#[test]
fn there_is_no_export_before_there_are_results() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let export = person.window.get_by_label("Export");
    assert!(export.accesskit_node().is_disabled());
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
    let exports = Format::ALL.into_iter().map(Some);
    for format in exports.chain([None]) {
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        let ending = format.map_or("motion", Format::ending);
        let name = &format!("throw.{ending}");
        match format {
            Some(format) => choose(&mut person, format),
            None => person.press_with(Modifiers::COMMAND, Key::S),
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
