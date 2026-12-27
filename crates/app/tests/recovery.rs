//! Unsaved work after the program has really been killed, and after it closed as it
//! should. In a file of its own, because starting programs beside other tests can
//! hold on to their locks.

#[allow(dead_code, reason = "the other tests use the rest")]
mod old;
#[allow(dead_code, reason = "the other tests do more with the window")]
mod person;

use eframe::egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, vec2};
use egui_kittest::kittest::Queryable;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};
use tempfile::TempDir;
use tracker_app::model::{Engine, Job, LeftBehind, News, Tool, Unreadable};
use tracker_app::native::{Keeper, Native};
use tracker_core::demo;
use tracker_core::project::{Project, TrackedObject, WorkingCopy, recoverable};
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

/// Tells a test that it is the program to be killed, and where to work.
const PLACE: &str = "TRACKER_TEST_KILLED";
const FRAMES_IN_LONG_CLIP: usize = 3000;

/// One test at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A folder with a clip in it, and room for the copies.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(tempfile::tempdir().unwrap());
        demo::write(&place.video()).unwrap();
        place
    }

    fn video(&self) -> PathBuf {
        self.0.path().join("throw.mp4")
    }

    fn copies(&self) -> PathBuf {
        copies_in(self.0.path())
    }

    fn copy_files(&self) -> Vec<PathBuf> {
        let folders = std::fs::read_dir(self.copies()).into_iter().flatten();
        let files = folders.filter_map(|one| Some(one.ok()?.path().join("project.json")));
        files.filter(|file| file.is_file()).collect()
    }

    /// The only copy there is.
    fn copy_file(&self) -> Option<PathBuf> {
        let mut files = self.copy_files();
        assert!(files.len() < 2, "{files:?}");
        files.pop()
    }

    /// The frames marked in each copy, in order.
    fn frames_kept(&self) -> Vec<Vec<usize>> {
        let frames = |file: &PathBuf| {
            let project = Project::open(file).ok()?;
            Some(project.objects[0].marks.keys().copied().collect())
        };
        let mut kept: Vec<_> = self.copy_files().iter().filter_map(frames).collect();
        kept.sort();
        kept
    }

    /// The work in it.
    fn copy(&self) -> Option<Project> {
        Project::open(&self.copy_file()?).ok()
    }

    /// Whether the next program has nothing to offer.
    fn is_clear(&self) -> bool {
        let found = recoverable(&self.copies()).unwrap();
        assert!(found.out_of_reach.is_empty(), "{:?}", found.out_of_reach);
        found.copies.is_empty()
    }

    fn crash(&self, project: &Project) {
        let mut copy = WorkingCopy::new(&self.copies()).unwrap();
        copy.keep(project).unwrap();
    }
}

fn copies_in(place: &Path) -> PathBuf {
    place.join("data").join("unsaved")
}

fn points(project: &Project) -> usize {
    project.objects.iter().map(|o| o.marks.len()).sum()
}

/// A disk so slow that nothing is heard of a file until it is let through.
struct Slow {
    engine: Native,
    late: Vec<News>,
    is_through: Rc<Cell<bool>>,
}

impl Engine for Slow {
    fn start(&mut self, job: Job) {
        self.engine.start(job);
    }

    fn news(&mut self) -> Option<News> {
        if self.is_through.get()
            && let Some(news) = self.late.pop()
        {
            return Some(news);
        }
        while let Some(news) = self.engine.news() {
            let is_of_file = matches!(
                news,
                News::Saved { .. } | News::TableSaved(_) | News::Failed(_)
            );
            if self.is_through.get() || !is_of_file {
                return Some(news);
            }
            self.late.push(news);
        }
        None
    }

    fn finish(&mut self) {
        self.engine.finish();
    }
}

/// The window with all that keeps its work.
struct Program {
    person: Person<'static>,
    keeper: Keeper,
}

impl Program {
    fn start(copies: PathBuf) -> Self {
        Self::with(copies, Person::at(LAPTOP))
    }

    fn with(copies: PathBuf, person: Person<'static>) -> Self {
        Self {
            person,
            keeper: Keeper::new(Some(copies), Arc::new(|| {})),
        }
    }

    /// With two points. Nothing is heard of any file until the cell says so.
    fn start_slow(place: &Place) -> (Self, Rc<Cell<bool>>) {
        let is_through = Rc::new(Cell::new(false));
        let engine = Slow {
            engine: Native::new(Arc::new(|| {})),
            late: Vec::new(),
            is_through: is_through.clone(),
        };
        let person = Person::with(LAPTOP, Box::new(engine));
        let mut program = Self::with(place.copies(), person);
        program.open(&place.video());
        program.mark(0);
        program.mark(2);
        (program, is_through)
    }

    /// With those on their way to `file`.
    fn start_saving(place: &Place, file: PathBuf) -> (Self, Rc<Cell<bool>>) {
        let (mut program, is_through) = Self::start_slow(place);
        program.person.window.state_mut().desk.save_to(file);
        program.step();
        (program, is_through)
    }

    /// End as the real program does.
    fn close(mut self) {
        let window = self.person.window.state_mut();
        window.finish();
        self.keeper.follow(&mut window.desk);
    }

    fn step(&mut self) {
        self.person.window.step();
        let desk = &mut self.person.window.state_mut().desk;
        self.keeper.follow(desk);
    }

    fn wait(&mut self, what: &str, until: impl Fn(&Person<'_>) -> bool) {
        let start = Instant::now();
        while !until(&self.person) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "waited for {what}"
            );
            sleep(Duration::from_millis(5));
            self.step();
        }
        self.person.look();
        self.step();
    }

    /// The next thing that the user is told, except that the folder cannot be read.
    fn next_problem(&mut self) -> String {
        let start = Instant::now();
        loop {
            let problem = self.person.window.state_mut().desk.problem.take();
            if let Some(why) = problem.filter(|why| !why.contains("cannot be reached")) {
                return why;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "nothing is told");
            sleep(Duration::from_millis(5));
            self.step();
        }
    }

    fn open(&mut self, video: &Path) {
        self.person.drop_file(video);
        self.wait("the clip to open", |p| p.shows_video());
        // Where the folder cannot be read, that may be told by now, over everything else.
        // Nothing more is told before the next step.
        let problem = &mut self.person.window.state_mut().desk.problem;
        problem.take_if(|why| why.contains("cannot be reached"));
        self.person.look();
        self.person.click("Skip");
    }

    fn mark(&mut self, frame: usize) {
        let desk = &mut self.person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.use_tool(Some(Tool::Mark));
        session.click(frame, demo::pixel(demo::time(frame)));
        self.step();
    }

    /// Take up what is on offer, and find its video.
    fn recover(&mut self, video: &Path) {
        self.wait("the offer", |p| p.sees("This may not have been saved"));
        self.person.click("Recover");
        self.wait("the question", |p| p.sees("Find it to carry on"));
        self.person.drop_file(video);
        self.wait("the work to open", |p| p.shows_video());
    }

    fn save(&mut self, to: PathBuf) {
        self.person.window.state_mut().desk.save_to(to);
        self.wait("saving", |p| !p.session().is_unsaved());
    }
}

/// Start this very test again, as a program to be killed.
fn start_again(test: &str, place: &Place) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env(PLACE, place.0.path())
        .spawn()
        .unwrap()
}

/// Kill it as soon as its copy has this many points. Gives what the copy holds then.
fn kill_with(points_kept: usize, mut program: Child, place: &Place) -> Project {
    let start = Instant::now();
    while place.copy().is_none_or(|copy| points(&copy) < points_kept) {
        assert!(start.elapsed() < Duration::from_secs(120), "no copy");
        assert_eq!(program.try_wait().unwrap(), None, "it ended by itself");
        sleep(Duration::from_millis(20));
    }
    program.kill().unwrap();
    program.wait().unwrap();
    place.copy().unwrap()
}

/// Work until killed.
fn go_on(program: &mut Program) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        program.step();
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn points_put_by_hand_survive_a_killed_program() {
    if let Some(folder) = std::env::var_os(PLACE) {
        let folder = PathBuf::from(folder);
        let mut program = Program::start(copies_in(&folder));
        program.open(&folder.join("throw.mp4"));
        for frame in [0, 2, 4] {
            program.mark(frame);
        }
        return go_on(&mut program);
    }
    let _alone = alone();
    let place = Place::new();
    let killed = start_again("points_put_by_hand_survive_a_killed_program", &place);
    let kept = kill_with(3, killed, &place);
    let marks = &kept.objects[0].marks;
    assert!(marks.keys().eq(&[0, 2, 4]));

    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("“throw.mp4”, 3 points"));
    program.recover(&place.video());
    let session = program.person.session();
    assert_eq!(session.project(), &kept);
    assert!(session.is_unsaved() && session.file.is_none());
    // It goes on being kept, and a second crash loses nothing either.
    program.mark(6);
    drop(program);
    assert_eq!(points(&place.copy().unwrap()), 4);

    let mut program = Program::start(place.copies());
    program.recover(&place.video());
    assert_eq!(program.person.session().object().marks.len(), 4);
    let file = place.0.path().join("mine.motion");
    program.save(file.clone());
    drop(program);
    assert!(place.is_clear());
    assert_eq!(points(&Project::open(&file).unwrap()), 4);
}

/// The sample's throw, over and over.
fn long_clip(path: &Path) {
    let scene = Scene::default();
    let pictures = (0..FRAMES_IN_LONG_CLIP).map(|frame| {
        let there_and_back = frame % (2 * demo::FRAMES - 2);
        let near = there_and_back.min(2 * demo::FRAMES - 2 - there_and_back);
        let centre = demo::pixel(demo::time(near));
        scene.render(Pose { centre, angle: 0.0 }, 0)
    });
    encode(path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
}

#[test]
fn tracking_survives_a_program_killed_in_the_middle_of_it() {
    if let Some(folder) = std::env::var_os(PLACE) {
        let folder = PathBuf::from(folder);
        let mut program = Program::start(copies_in(&folder));
        program.open(&folder.join("throw.mp4"));
        program.person.click_the_circle_at(demo::pixel(0.0));
        return go_on(&mut program);
    }
    let _alone = alone();
    let place = Place::new();
    long_clip(&place.video());
    let killed = start_again(
        "tracking_survives_a_program_killed_in_the_middle_of_it",
        &place,
    );
    let kept = kill_with(2, killed, &place);
    let found = points(&kept);
    println!("killed with {found} points in the copy");
    assert!(found < FRAMES_IN_LONG_CLIP, "tracking had ended");

    let mut program = Program::start(place.copies());
    program.recover(&place.video());
    let session = program.person.session();
    assert_eq!(session.project(), &kept);
    assert!(session.is_unsaved() && session.is_settled());
}

#[test]
fn nothing_is_left_behind_without_unsaved_work() {
    let _alone = alone();
    let place = Place::new();
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    // Only looking at a clip makes no copy.
    program.step();
    assert!(!place.copies().exists());
    program.mark(0);
    let has_copy = |_: &Person<'_>| place.copy().is_some();
    program.wait("a copy", has_copy);
    // Undone, there is nothing to lose.
    while program.person.session().is_unsaved() {
        let desk = &mut program.person.window.state_mut().desk;
        desk.session_mut().unwrap().undo();
    }
    program.wait("the copy to go", |_| place.copy().is_none());

    program.mark(0);
    program.wait("a copy", has_copy);
    program.person.window.state_mut().desk.quit();
    program.person.look();
    program.person.click("Close without saving");
    program.step();
    assert!(program.person.window.state().desk.may_quit());
    drop(program);
    assert!(place.is_clear());
}

#[test]
fn undoing_during_a_save_leaves_a_copy_of_what_is_open() {
    let _alone = alone();
    let place = Place::new();
    let file = place.0.path().join("mine.motion");
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    program.save(file.clone());
    program.mark(2);
    // The next save holds two points, and one of them is gone before it ends.
    let desk = &mut program.person.window.state_mut().desk;
    desk.save_to(file.clone());
    desk.session_mut().unwrap().undo();
    program.wait("the save", |_| {
        Project::open(&file).is_ok_and(|saved| points(&saved) == 2)
    });
    program.wait("a copy", |_| place.copy().is_some_and(|c| points(&c) == 1));
    assert!(program.person.session().is_unsaved());
}

#[test]
fn work_done_during_a_save_is_still_kept_after_it() {
    let _alone = alone();
    let place = Place::new();
    let file = place.0.path().join("mine.motion");
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    let desk = &mut program.person.window.state_mut().desk;
    desk.save_to(file.clone());
    program.mark(2);
    program.wait("the save", |p| p.session().file.is_some());
    assert!(program.person.session().is_unsaved());
    assert_eq!(points(&Project::open(&file).unwrap()), 1);
    drop(program);
    assert_eq!(points(&place.copy().unwrap()), 2);
}

/// Where a save works, or else cannot, as there is no such folder.
fn file(place: &Place, works: bool) -> PathBuf {
    let folder = if works { "." } else { "missing" };
    place.0.path().join(folder).join("mine.motion")
}

#[test]
fn opening_without_waiting_keeps_the_work_until_it_is_saved() {
    let _alone = alone();
    for works in [true, false] {
        let place = Place::new();
        let file = file(&place, works);
        let (mut program, is_through) = Program::start_saving(&place, file.clone());
        program.person.drop_file(&place.video());
        program.person.click("Open without waiting");
        program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
        program.mark(4);
        let both = [vec![0, 2], vec![4]];
        program.wait("both copies", |_| place.frames_kept() == both);

        is_through.set(true);
        if works {
            program.wait("the copy to go", |_| place.frames_kept() == [[4]]);
            assert_eq!(points(&Project::open(&file).unwrap()), 2);
            continue;
        }
        program.wait("the failure", |p| {
            let told = p.window.state().desk.problem.as_ref();
            told.is_some_and(|why| why.contains("offered the next time"))
        });
        program.close();
        assert_eq!(place.frames_kept(), both);
        let mut program = Program::start(place.copies());
        program.wait("the offer", |p| p.sees("“throw.mp4”, 2 points"));
        assert_eq!(program.person.window.state().desk.offered().len(), 2);
    }
}

/// Only what the user asked to save is kept, and not what was changed since.
#[test]
fn opening_without_saving_keeps_what_an_earlier_save_may_have_lost() {
    let _alone = alone();
    let place = Place::new();
    let (mut program, is_through) = Program::start_saving(&place, file(&place, false));
    program.mark(4);
    program.wait("a copy of it all", |_| place.frames_kept() == [[0, 2, 4]]);
    program.person.drop_file(&place.video());
    program.person.click("Open without saving");
    program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
    program.wait("the older state", |_| place.frames_kept() == [[0, 2]]);
    is_through.set(true);
    let told = program.next_problem();
    assert!(told.contains("offered the next time"), "{told}");
    program.close();
    assert_eq!(place.frames_kept(), [[0, 2]]);
}

/// The last answer was to save, and the next clip was faster than the dialog.
#[test]
fn work_is_offered_if_the_next_clip_opens_before_it_has_a_name() {
    let _alone = alone();
    let place = Place::new();
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    program.mark(2);
    program.wait("a copy", |_| place.frames_kept() == [[0, 2]]);
    let desk = &mut program.person.window.state_mut().desk;
    desk.open_file(place.video());
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
    let told = program.next_problem();
    assert!(told.contains("offered the next time"), "{told}");
    program.close();
    assert_eq!(place.frames_kept(), [[0, 2]]);
}

/// Neither copy may take the place of the other.
#[test]
fn work_is_offered_if_its_name_was_refused_during_an_older_save() {
    let _alone = alone();
    let place = Place::new();
    let taken = place.0.path().join("taken.motion");
    std::fs::write(&taken, "").unwrap();
    let (mut program, is_through) = Program::start_saving(&place, file(&place, true));
    program.mark(4);
    program.wait("a copy of it all", |_| place.frames_kept() == [[0, 2, 4]]);
    let desk = &mut program.person.window.state_mut().desk;
    desk.open_file(place.video());
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    let question = program.person.question();
    let desk = &mut program.person.window.state_mut().desk;
    question.answer(desk, Some(taken.with_extension("")));
    let told = desk.problem.clone().expect("it is refused");
    assert!(
        told.contains("already a file called taken.motion"),
        "{told}"
    );
    program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
    let both = [vec![0, 2], vec![0, 2, 4]];
    program.wait("both copies", |_| place.frames_kept() == both);
    is_through.set(true);
    program.wait("the older copy to go", |_| {
        place.frames_kept() == [[0, 2, 4]]
    });
    program.close();
    assert_eq!(place.frames_kept(), [[0, 2, 4]]);
}

#[test]
fn nothing_is_promised_where_no_copy_can_be_written() {
    let _alone = alone();
    let place = Place::new();
    // Inside a file there can be no folder.
    std::fs::write(place.0.path().join("data"), "").unwrap();
    let (mut program, is_through) = Program::start_saving(&place, file(&place, false));
    let told = program.next_problem();
    assert!(told.contains("save often"), "{told}");
    program.person.drop_file(&place.video());
    assert!(program.person.sees("Work that was not saved is then lost."));
    program.person.click("Open without waiting");
    program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
    is_through.set(true);
    let told = program.next_problem();
    assert!(!told.contains("offered"), "{told}");
}

/// As when another program has made room on a full disk.
#[test]
fn a_copy_that_could_not_be_written_is_tried_again_without_another_change() {
    let _alone = alone();
    let place = Place::new();
    let in_the_way = place.0.path().join("data");
    std::fs::write(&in_the_way, "").unwrap();
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    assert!(program.next_problem().contains("save often"));
    std::fs::remove_file(&in_the_way).unwrap();
    program.wait("a copy", |_| place.frames_kept() == [[0]]);
    program.wait("word of it", |p| p.window.state().desk.keeps_copies);
}

/// The disk is full, for the file and for the copy.
#[test]
fn work_that_was_left_is_kept_as_soon_as_that_is_possible() {
    let _alone = alone();
    let place = Place::new();
    let in_the_way = place.0.path().join("data");
    std::fs::write(&in_the_way, "").unwrap();
    let (mut program, is_through) = Program::start_saving(&place, file(&place, false));
    let desk = &mut program.person.window.state_mut().desk;
    desk.open_file(place.video());
    assert!(desk.is_waiting_to_leave());
    desk.leave_without_saving();
    program.wait("the next clip", |p| p.window.state().desk.opened() == 2);
    is_through.set(true);
    while !program.next_problem().contains("could not be saved") {}
    assert!(place.frames_kept().is_empty());
    std::fs::remove_file(&in_the_way).unwrap();
    program.wait("a copy", |_| place.frames_kept() == [[0, 2]]);
    program.close();
    assert_eq!(place.frames_kept(), [[0, 2]]);
}

/// As when a program that tidies up takes away what it does not know.
#[test]
fn work_is_still_kept_after_the_folder_of_its_copy_has_gone() {
    let _alone = alone();
    let place = Place::new();
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    program.wait("a copy", |_| place.frames_kept() == [[0]]);
    let copy = place.copy_file().unwrap();
    std::fs::remove_dir_all(copy.parent().unwrap()).unwrap();
    program.mark(2);
    program.wait("another copy", |_| place.frames_kept() == [[0, 2]]);
    assert!(program.person.window.state().desk.keeps_copies);
    drop(program);
    let left = recoverable(&place.copies()).unwrap();
    assert_eq!(left.copies.len(), 1);
}

#[test]
fn closing_without_waiting_keeps_the_work_unless_it_is_known_to_be_saved() {
    let _alone = alone();
    // The last one is saved, but too late for the program to know.
    for (works, is_heard) in [(true, true), (false, true), (true, false)] {
        let place = Place::new();
        let (mut program, is_through) = Program::start_saving(&place, file(&place, works));
        program.person.window.state_mut().desk.quit();
        program.person.look();
        program.person.click("Close without waiting");
        program.step();
        assert!(program.person.window.state().desk.may_quit());
        is_through.set(is_heard);
        program.close();
        if works && is_heard {
            assert!(place.is_clear());
        } else {
            assert_eq!(place.frames_kept(), [[0, 2]]);
        }
    }
}

/// "Close without waiting" would lose work that is on its way to no file.
#[test]
fn a_table_still_being_written_does_not_hide_that_the_work_has_no_name() {
    let _alone = alone();
    let place = Place::new();
    let (mut program, _is_through) = Program::start_slow(&place);
    let desk = &mut program.person.window.state_mut().desk;
    desk.save_table_to(place.0.path().join("throw.csv"));
    desk.quit();
    program.person.look();
    program.person.click("Save");
    assert!(program.person.sees("Save your work first?"));
    let desk = &mut program.person.window.state_mut().desk;
    desk.save_to(file(&place, true));
    program.person.look();
    assert!(program.person.sees("Still saving"));
    program.person.click("Close without waiting");
    program.step();
    program.close();
    assert_eq!(place.frames_kept(), [[0, 2]]);
}

/// The next clip opens while the user is still to say which version to keep, or before.
#[test]
fn work_that_was_not_saved_before_the_next_clip_opened_is_offered() {
    let _alone = alone();
    let place = Place::new();
    let file = place.0.path().join("mine.motion");
    let mut program = Program::start(place.copies());
    program.open(&place.video());
    program.mark(0);
    program.save(file.clone());
    let mut other = program.person.session().project().clone();
    other.filmed_at = Some(240.0);
    other.save(&file).unwrap();
    program.mark(2);
    program.wait("a copy", |_| place.copy().is_some());

    let desk = &mut program.person.window.state_mut().desk;
    desk.save();
    desk.open_file(place.video());
    desk.leave_without_saving();
    program.wait("the next clip", |p| {
        let desk = &p.window.state().desk;
        desk.opened() == 2 && desk.may_quit()
    });
    let desk = &program.person.window.state().desk;
    assert!(desk.changed().is_none());
    let told = desk.problem.clone().expect("it is told");
    assert!(told.starts_with("mine.motion was not saved"), "{told}");
    assert!(told.contains("offered the next time"), "{told}");
    assert_eq!(Project::open(&file).unwrap(), other);
    // Beside it there is the copy of the clip that is open.
    program.mark(4);
    program.close();
    assert_eq!(place.frames_kept(), [vec![0, 2], vec![4]]);
}

fn whole() -> Project {
    Project::new(tracker_core::project::Clip {
        name: "throw.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 60.0,
    })
}

#[test]
fn a_second_click_in_the_same_place_discards_nothing() {
    let _alone = alone();
    let damaged = Unreadable {
        why: "It is damaged.".into(),
        for_good: true,
    };
    for work in [Ok(Box::new(whole())), Err(damaged)] {
        let mut person = Person::at(LAPTOP);
        let time = SystemTime::now();
        let one = LeftBehind { id: 7, time, work };
        person.window.state_mut().desk.offer(vec![one]);
        person.look();
        let at = person.find("Discard");
        person.click_at(at);
        person.find("Discard for good");
        person.click_at(at);
        assert_eq!(person.window.state().desk.offered().len(), 1);
        // That was a no.
        person.find("Discard");
    }
}

/// The keyboard stays at the same place in a row, whatever is there now.
#[test]
fn enter_pressed_twice_or_held_discards_nothing() {
    let _alone = alone();
    let press: fn(&mut Person<'_>) = |person| person.press(Key::Enter);
    let repeat: fn(&mut Person<'_>) = |person| {
        person.window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        });
        person.look();
    };
    for again in [press, repeat] {
        let mut person = Person::at(LAPTOP);
        let offers = [7, 8].map(|id| LeftBehind {
            id,
            time: SystemTime::now(),
            work: Ok(Box::new(whole())),
        });
        person.window.state_mut().desk.offer(offers.into());
        person.look();
        person.tab_to("Discard");
        person.window.key_down(Key::Enter);
        person.look();
        person.find("Discard for good");
        for _ in 0..3 {
            again(&mut person);
        }
        assert_eq!(person.window.state().desk.offered().len(), 2);
        // The keyboard can still do it, on purpose.
        person.tab_to("Discard for good");
        person.press(Key::Enter);
        again(&mut person);
        assert_eq!(person.window.state().desk.offered().len(), 1);
    }
}

#[test]
fn work_that_is_not_wanted_now_is_offered_again() {
    let _alone = alone();
    let place = Place::new();
    let mut work = Program::start(place.copies());
    work.open(&place.video());
    let mut project = work.person.session().project().clone();
    drop(work);
    project.objects = vec![TrackedObject::new("Ball")];
    place.crash(&project);
    project.filmed_at = Some(240.0);
    place.crash(&project);

    let mut program = Program::start(place.copies());
    let offers = |program: &Program| program.person.window.state().desk.offered().to_vec();
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    assert_eq!(offers(&program).len(), 2);
    // Not finding the video now does not use it up.
    let id = offers(&program)[0].id;
    program.person.window.state_mut().desk.recover(id);
    program.wait("the question", |p| p.sees("Find it to carry on"));
    program.person.click("Cancel");
    assert_eq!(offers(&program).len(), 2);
    program.person.click("Not now");
    assert!(!program.person.sees("This may not have been saved"));
    drop(program);
    assert_eq!(recoverable(&place.copies()).unwrap().copies.len(), 2);

    // Of two, one is opened and the other stays for the next time.
    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    let id = offers(&program)[0].id;
    program.person.window.state_mut().desk.recover(id);
    program.wait("the question", |p| p.sees("Find it to carry on"));
    program.person.drop_file(&place.video());
    program.wait("the work to open", |p| p.shows_video());
    program.save(place.0.path().join("one.motion"));
    drop(program);
    let mut left = recoverable(&place.copies()).unwrap().copies;
    assert_eq!(left.len(), 1);
    drop(left.pop());

    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    program.person.click("Discard");
    program.person.click("Discard for good");
    program.step();
    drop(program);
    assert!(place.is_clear());
}

/// Its disk may have failed, too.
#[test]
fn a_damaged_copy_is_shown_as_that_and_does_not_hide_the_other() {
    let _alone = alone();
    let place = Place::new();
    let mut work = Program::start(place.copies());
    work.open(&place.video());
    work.mark(0);
    let project = work.person.session().project().clone();
    drop(work);
    let copy = place.copy_file().unwrap();
    let whole = std::fs::read(&copy).unwrap();
    std::fs::write(&copy, &whole[..whole.len() / 2]).unwrap();
    place.crash(&project);

    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    let offered = program.person.window.state().desk.offered().to_vec();
    let whys = offered.iter().filter_map(|one| one.work.as_ref().err());
    let whys: Vec<_> = whys.collect();
    assert!(offered.len() == 2 && whys.len() == 1 && whys[0].for_good);
    assert!(program.person.sees(&whys[0].why));
    // There is one to recover, and it is the whole one.
    program.recover(&place.video());
    assert_eq!(program.person.session().project(), &project);
    program.save(place.0.path().join("mine.motion"));
    drop(program);

    // Nobody but the user removes the other.
    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    let recover = program.person.window.query_by_label("Recover");
    assert!(recover.is_none());
    program.person.click("Discard");
    program.person.click("Discard for good");
    program.step();
    drop(program);
    assert!(place.is_clear());
}

#[test]
fn work_on_the_sample_needs_no_video() {
    let _alone = alone();
    let place = Place::new();
    let mut program = Program::start(place.copies());
    program.person.click("Try the sample clip");
    program.wait("the clip to open", |p| p.shows_video());
    program.person.click("Skip");
    program.mark(0);
    let project = program.person.session().project().clone();
    drop(program);

    let mut program = Program::start(place.copies());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    program.person.click("Recover");
    program.wait("the work to open", |p| p.shows_video());
    assert_eq!(program.person.session().project(), &project);
}

#[test]
fn a_place_where_nothing_can_be_written_is_told() {
    let _alone = alone();
    let place = Place::new();
    // Inside a file there can be no folder.
    let mut program = Program::start(place.video().join("unsaved"));
    program.person.drop_file(&place.video());
    program.wait("the clip to open", |p| p.shows_video());
    program.mark(0);
    let told = program.next_problem();
    assert!(told.contains("save often"), "{told}");
    assert!(program.person.session().is_unsaved());
}

#[test]
fn every_answer_can_be_reached_in_the_smallest_window() {
    let _alone = alone();
    let mut person = Person::at(LAPTOP_AT_200);
    let why = "It was made by a newer version of this program. Update to open it.";
    let work = Err(Unreadable {
        why: why.into(),
        for_good: true,
    });
    let time = SystemTime::now();
    let offer = |id| LeftBehind {
        id,
        time,
        work: work.clone(),
    };
    let desk = &mut person.window.state_mut().desk;
    desk.offer((0..4).map(offer).collect());
    // The longest there is.
    let why = "No copy of unsaved work is being kept, so save often. ".repeat(3);
    desk.problem = Some(why);
    person.look();
    let not_now = person.find("Not now");
    let find = |person: &Person<'_>, name: &str, last: bool| {
        let mut all = person.window.query_all_by_label(name);
        let one = if last { all.last() } else { all.next() };
        one.unwrap().rect()
    };
    let left = |person: &Person<'_>| -> Vec<u64> {
        let offered = person.window.state().desk.offered();
        offered.iter().map(|one| one.id).collect()
    };
    let first = find(&person, "Discard", false);
    assert!(first.max.y < not_now.y, "{first:?} {not_now:?}");
    person.click_at(first.center());
    person.click("Discard for good");
    assert_eq!(left(&person), [1, 2, 3]);
    // The others are further down.
    person.window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    person.window.run_steps(60);
    let last = find(&person, "Discard", true);
    person.click_at(last.center());
    person.click("Discard for good");
    assert_eq!(left(&person), [1, 2]);
    person.click("Not now");
    assert!(left(&person).is_empty());
}

/// Its video was in a private folder, and may be gone with the program.
#[test]
fn work_on_a_project_of_another_program_is_recovered_with_that_file() {
    let _alone = alone();
    let folder = tempfile::tempdir().unwrap();
    let copies = copies_in(folder.path());
    let file = old::write_trz(folder.path());
    let empty = old::write_trk(folder.path());
    let mut program = Program::start(copies.clone());
    program.person.drop_file(&file);
    program.wait("the project", |p| p.sees("What came from old.trz"));
    program.person.click("Close");
    program.mark(20);
    drop(program);

    let mut program = Program::start(copies.clone());
    program.wait("the offer", |p| p.sees("This may not have been saved"));
    program.person.click("Recover");
    program.wait("the question", |p| p.sees("inside a project from Tracker"));
    // One without the video does not take the place of the work.
    program.person.drop_file(&empty);
    program.wait("the answer", |p| p.sees("does not have its video in it"));
    program.person.drop_file(&file);
    program.wait("the work to open", |p| p.shows_video());
    let session = program.person.session();
    assert!(
        session.object().marks.contains_key(&20),
        "the work after it"
    );
    assert!(session.is_unsaved() && session.file.is_none());
    // It has its video beside it from now on.
    let to = folder.path().join("mine.motion");
    program.save(to.clone());
    let project = Project::open(&to).unwrap();
    assert!(project.video_beside(&to).is_some());
}
