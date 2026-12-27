//! A teacher opens old projects of another program in the window.

mod old;
#[allow(dead_code, reason = "the other tests do more with the window")]
mod person;

use eframe::egui::{Shape, Vec2};
use egui_kittest::kittest::Queryable;
use old::{trk, trz, write_trk, write_trz};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;
use tracker_app::model::{Engine, Job, News, Request};
use tracker_app::native::Native;
use tracker_core::demo;
use tracker_core::project::Project;
use tracker_core::video::{Codec, encode};

const SAVED: &[u8] = include_bytes!("../../core/tests/trk/saved.trz");
const REPORT: &str = "What came from old.trz";
const WHERE: &str = "Where is the video?";

/// With `old.trz` open and its report on show.
fn with_trz(size: Vec2) -> (TempDir, Person<'static>) {
    let folder = tempfile::tempdir().unwrap();
    let file = write_trz(folder.path());
    let mut person = Person::at(size);
    person.drop_file(&file);
    person.wait("the project", |p| p.sees(REPORT));
    (folder, person)
}

fn points(person: &Person<'_>) -> usize {
    person.session().object().marks.len()
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).unwrap();
    let name =
        |file: std::io::Result<fs::DirEntry>| file.unwrap().file_name().into_string().unwrap();
    let mut names: Vec<_> = files.map(name).collect();
    names.sort();
    names
}

fn save(person: &mut Person<'_>, to: &Path) {
    person.window.state_mut().desk.save();
    let question = person.question();
    assert_eq!(question.request, Request::AskWhereToSave);
    person.answer(question, to);
    person.wait("saving", |p| !p.session().is_unsaved());
}

#[test]
fn a_dropped_project_opens_with_its_video_and_says_what_came() {
    for size in [LAPTOP, LAPTOP_AT_200, SMALLEST] {
        let (_folder, mut person) = with_trz(size);
        assert_eq!(points(&person), 2);
        assert_eq!(person.session().clip.name, "throw.mp4");
        assert!(person.sees("2 objects and 2 points"));
        assert!(person.sees("Before you trust the numbers"));
        assert!(!person.sees("What came across"), "short first");
        person.click("Show details");
        assert!(person.sees("What came across"));
        assert!(person.sees("\"Ball\": 2 points, mass 0.25 kg"));
        person.click("Show less");
        assert!(!person.sees("What came across"), "{size:?}");
        person.click("Close");
        assert!(!person.sees(REPORT));
        person.wait("the picture", |p| p.shows_video());

        // Again when it is wanted.
        person.click("Menu");
        person.click("What came from old.trz…");
        assert!(person.sees(REPORT));
        person.click("Close");
        assert!(!person.sees(REPORT));
    }
}

#[test]
fn a_file_that_tracker_saved_opens_through_the_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lesson.trz");
    fs::write(&file, SAVED).unwrap();
    let mut person = Person::at(LAPTOP);
    person.click("Choose a video");
    let question = person.question();
    person.answer(question, &file);
    person.wait("the project", |p| p.sees("What came from lesson.trz"));
    assert_eq!(points(&person), 19);
}

#[test]
fn saving_puts_the_video_beside_the_project_and_replaces_nothing() {
    let (folder, mut person) = with_trz(LAPTOP);
    let old = fs::read(folder.path().join("old.trz")).unwrap();
    person.click("Close");
    assert!(person.session().is_unsaved(), "it is in no file of ours");
    fs::write(folder.path().join("throw.mp4"), "mine").unwrap();
    let to = folder.path().join("new.motion");
    save(&mut person, &to);
    let all = ["new.motion", "old.trz", "throw 2.mp4", "throw.mp4"];
    assert_eq!(names(folder.path()), all);
    assert_eq!(fs::read(folder.path().join("throw.mp4")).unwrap(), b"mine");
    assert_eq!(fs::read(folder.path().join("old.trz")).unwrap(), old);

    // Saved again, it needs no other copy.
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().skip_length();
    desk.save_to(to.clone());
    person.look();
    person.wait("saving", |p| !p.window.state().desk.is_saving_work());
    assert_eq!(names(folder.path()), all);
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&to);
    person.wait("the saved project", |p| p.shows_video());
    assert_eq!(points(&person), 2);
    assert!(!person.sees("What came from"));
    assert_eq!(person.session().clip.name, "throw 2.mp4");
}

#[test]
fn closing_without_saving_asks_first_and_leaves_nothing() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    person.window.state_mut().desk.quit();
    person.look();
    assert!(person.sees("Save your work first?"));
    person.click("Close without saving");
    assert!(person.window.state().desk.may_quit());
    drop(person);
    assert_eq!(names(folder.path()), ["old.trz"]);
}

#[test]
fn a_project_without_its_video_asks_for_it_by_name() {
    for size in [LAPTOP, SMALLEST] {
        let folder = tempfile::tempdir().unwrap();
        let file = write_trk(folder.path());
        let secret = trk().replace("videos/throw.mp4", "/home/someone/private/throw.mp4");
        fs::write(&file, secret).unwrap();
        // Another clip, which is too short.
        let short = folder.path().join("short.mp4");
        let picture = tracker_core::image::Yuv::new(640, 480, vec![90; 460_800]).unwrap();
        let codec = Codec::Mpeg4 { quality: 3 };
        encode(&short, 60.0, codec, None, vec![picture; 5]).unwrap();
        let film = folder.path().join("found.mp4");
        demo::write(&film).unwrap();

        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("the question", |p| p.sees(WHERE));
        assert!(person.sees("It was called \"throw.mp4\""));
        assert!(!person.sees("someone"), "only its name");
        for wrong in [&short, &folder.path().join("gone.mp4")] {
            person.click("Find the video");
            let question = person.question();
            assert_eq!(question.request, Request::AskForVideo);
            person.answer(question, wrong);
            person.wait("an answer", |p| {
                let desk = &p.window.state().desk;
                desk.wanted().is_some_and(|w| w.why.is_some()) && desk.busy().is_none()
            });
            let why = person.window.state().desk.wanted().unwrap().why.clone();
            assert!(person.sees(&why.unwrap()));
        }
        person.drop_file(&film);
        person.wait("the project", |p| p.sees("What came from old.trk"));
        assert_eq!(points(&person), 2);
        person.click("Close");
        assert!(person.session().is_unsaved());
        save(&mut person, &folder.path().join("new.motion"));
        // The user has the video already, so no copy is made.
        let all = ["found.mp4", "new.motion", "old.trk", "short.mp4"];
        assert_eq!(names(folder.path()), all);
        let project = Project::open(&folder.path().join("new.motion")).unwrap();
        assert_eq!(project.clip.name, "found.mp4");
    }
}

#[test]
fn giving_up_on_the_video_leaves_the_open_project() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    save(&mut person, &folder.path().join("new.motion"));
    let file = write_trk(folder.path());
    person.drop_file(&file);
    person.wait("the question", |p| p.sees(WHERE));
    person.click("Cancel");
    assert!(!person.sees(WHERE));
    assert_eq!(points(&person), 2);
    assert!(!person.session().is_unsaved());
    // The report is still of the one that is open.
    person.click("Menu");
    assert!(
        person
            .window
            .query_by_label("What came from old.trz…")
            .is_some()
    );
}

#[test]
fn a_file_that_cannot_be_opened_leaves_the_open_project() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    save(&mut person, &folder.path().join("new.motion"));
    let before = person.session().project().clone();
    let whole = fs::read(folder.path().join("old.trz")).unwrap();
    let many = "<object>".repeat(100_000);
    for (name, bytes, said) in [
        ("cut.trz", &whole[..whole.len() / 2], "damaged"),
        ("letter.trk", b"Dear all".as_slice(), "damaged"),
        ("empty.trz", b"", "damaged"),
        ("deep.trk", many.as_bytes(), ""),
        (
            "film.trz",
            &trz(b"no film"),
            "The video in this file cannot be opened.",
        ),
    ] {
        let file = folder.path().join(name);
        fs::write(&file, bytes).unwrap();
        person.window.state_mut().desk.problem = None;
        person.drop_file(&file);
        person.wait(name, |p| p.window.state().desk.problem.is_some());
        let desk = &person.window.state().desk;
        let why = desk.problem.clone().unwrap();
        assert!(why.contains(said), "{name}: {why}");
        assert!(why.len() < 300 && desk.busy().is_none(), "{name}: {why}");
        assert_eq!(person.session().project(), &before);
        assert!(!person.session().is_unsaved());
    }
    person.window.state_mut().desk.problem = None;
    person.drop_file(&folder.path().join("gone.trz"));
    person.wait("the answer", |p| p.window.state().desk.problem.is_some());
}

/// Holds back all news until it is let through, as when a file takes long to open.
struct Held {
    engine: Native,
    is_through: Rc<Cell<bool>>,
}

impl Engine for Held {
    fn start(&mut self, job: Job) {
        self.engine.start(job);
    }

    fn news(&mut self) -> Option<News> {
        self.is_through.get().then(|| self.engine.news()).flatten()
    }

    fn finish(&mut self) {
        self.engine.finish();
    }
}

/// A window whose news can be held back, and how often there has been any.
fn held() -> (Person<'static>, Rc<Cell<bool>>, Arc<AtomicUsize>) {
    let told = Arc::new(AtomicUsize::new(0));
    let is_through = Rc::new(Cell::new(true));
    let tell = told.clone();
    let engine = Held {
        engine: Native::new(Arc::new(move || {
            tell.fetch_add(1, Ordering::SeqCst);
        })),
        is_through: is_through.clone(),
    };
    (Person::with(LAPTOP, Box::new(engine)), is_through, told)
}

/// Drop a file and click on Cancel once it has been opened, but before the window has
/// heard of that.
fn drop_and_cancel(
    person: &mut Person<'_>,
    file: &Path,
    is_through: &Cell<bool>,
    told: &AtomicUsize,
) {
    is_through.set(false);
    let before = told.load(Ordering::SeqCst);
    person.drop_file(file);
    person.wait("the file", |_| told.load(Ordering::SeqCst) > before);
    assert!(person.window.state().desk.busy().is_some());
    // The question covers the bar, which has one as well.
    let at = match person.sees(WHERE) {
        true => {
            let beside = person.find("Find the video").y;
            let all = person.window.get_all_by_label("Cancel");
            let at = all.map(|node| node.rect().center());
            at.min_by_key(|at| (at.y - beside).abs() as i32).unwrap()
        }
        false => person.find("Cancel"),
    };
    person.click_at(at);
    is_through.set(true);
    person.look();
}

/// The user would not find the way out of a wait that has none.
#[test]
fn opening_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let file = write_trz(folder.path());
    let (mut person, is_through, told) = held();
    drop_and_cancel(&mut person, &file, &is_through, &told);
    assert!(person.window.state().desk.session().is_none());
    assert!(person.window.state().desk.problem.is_none());
    // It can be opened after that.
    person.drop_file(&file);
    person.wait("the project", |p| p.sees(REPORT));
}

#[test]
fn cancel_in_the_question_for_the_video_also_stops_the_one_that_was_dropped() {
    let folder = tempfile::tempdir().unwrap();
    let file = write_trk(folder.path());
    let film = folder.path().join("found.mp4");
    demo::write(&film).unwrap();
    let (mut person, is_through, told) = held();
    person.drop_file(&file);
    person.wait("the question", |p| p.sees(WHERE));
    drop_and_cancel(&mut person, &film, &is_through, &told);
    assert!(!person.sees(WHERE));
    let desk = &person.window.state().desk;
    assert!(desk.session().is_none() && desk.busy().is_none());
}

/// Some systems clear away what lies in the folder for temporary files.
#[test]
fn a_project_never_gets_the_name_of_another_video() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    let mine = folder.path().join("throw.mp4");
    fs::write(&mine, "mine").unwrap();
    let to = folder.path().join("new.motion");
    save(&mut person, &to);
    assert_eq!(person.session().clip.name, "throw 2.mp4");
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().skip_length();
    desk.save_to(to.clone());
    person.look();
    person.wait("saving", |p| !p.window.state().desk.is_saving_work());
    let project = Project::open(&to).unwrap();
    assert_eq!(project.clip.name, "throw 2.mp4");
    assert_eq!(
        project.video_beside(&to),
        Some(folder.path().join("throw 2.mp4"))
    );
    assert_eq!(fs::read(mine).unwrap(), b"mine");
}

#[test]
fn a_clip_opened_over_the_report_has_none() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    save(&mut person, &folder.path().join("new.motion"));
    person.click("Menu");
    person.click("What came from old.trz…");
    person.drop_file(&folder.path().join("throw.mp4"));
    person.wait("the clip", |p| p.window.state().desk.report().is_none());
    assert!(!person.sees(REPORT));
}

/// The room where the project goes may have none for a video.
#[test]
fn work_whose_video_cannot_be_put_there_stays_unsaved() {
    let (folder, mut person) = with_trz(LAPTOP);
    person.click("Close");
    person.window.state_mut().desk.save();
    let question = person.question();
    person.answer(question, &folder.path().join("gone").join("new.motion"));
    person.wait("the answer", |p| p.window.state().desk.problem.is_some());
    let why = person.window.state().desk.problem.clone().unwrap();
    assert!(why.starts_with("The project was not saved"), "{why}");
    assert!(person.session().is_unsaved());
    save(&mut person, &folder.path().join("new.motion"));
    assert!(folder.path().join("throw.mp4").is_file());
}

#[test]
fn the_times_under_a_low_graph_do_not_run_together() {
    let (_folder, mut person) = with_trz(SMALLEST);
    person.click("Close");
    let mut times = Vec::new();
    for shape in &person.window.output().shapes {
        if let Shape::Text(text) = &shape.shape
            && text.galley.text().ends_with("\u{a0}s")
        {
            times.push(text.galley.rect.translate(text.pos.to_vec2()));
        }
    }
    times.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert!(times.len() > 1, "{times:?}");
    for pair in times.windows(2) {
        assert!(pair[1].left() - pair[0].right() > 5.0, "{times:?}");
    }
}
