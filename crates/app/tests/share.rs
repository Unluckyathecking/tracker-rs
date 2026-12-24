//! One file with the project and its video in it: saving it to hand in, and opening
//! one that somebody else made.

#[allow(dead_code, reason = "not every test needs all of the clip")]
mod gap;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use gap::Gap;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use tempfile::TempDir;
use tracker_app::model::{Engine, Job, News, Request, Version};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::project::{Bundle, Clip, Project, is_bundle, save_bundle};
use tracker_core::video::Video;

const TO_HAND_IN: &str = "Save one file to hand in…";

fn share(person: &mut Person<'_>, to: &Path) {
    person.click("Menu");
    person.click(TO_HAND_IN);
    assert!(person.sees("see and hear everyone in the video"));
    person.click("Choose where to save");
    let question = person.question();
    person.answer(question, to);
}

fn video_in(file: &Path) -> Vec<u8> {
    let mut video = Vec::new();
    let mut bundle = Bundle::open(file).unwrap();
    bundle.copy_video(&mut video, &|_| true).unwrap();
    video
}

/// By someone who has neither the video nor the project.
#[test]
fn a_file_to_hand_in_opens_elsewhere_with_everything_in_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("throw to hand in.motion");
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        share(&mut person, &file);
        person.wait("the file", |p| p.window.state().desk.can_share());
        assert!(person.sees("Saved throw to hand in.motion"), "at {size}");
        // The work itself is not saved by that.
        assert!(person.session().is_unsaved());
        let project = person.session().project().clone();
        drop(person);
        let film = video_in(&file);

        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("the project to open", |p| p.shows_video());
        assert_eq!(person.session().project(), &project);
        assert_eq!(person.session().clip.name, project.clip.name);
        assert!(!person.session().is_unsaved());

        // Saving again keeps the video, although it is nowhere else.
        person.click("Parabola");
        let project = person.session().project().clone();
        person.press_with(Modifiers::COMMAND, Key::S);
        person.wait("saving", |p| !p.session().is_unsaved());
        drop(person);
        assert!(is_bundle(&file).unwrap());
        assert!(video_in(&file) == film, "the video has changed");
        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("it to open again", |p| p.shows_video());
        assert_eq!(person.session().project(), &project);
        // Nothing is left beside it.
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}

#[test]
fn a_file_that_is_not_whole_or_not_right_is_refused_with_a_reason() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("a.mp4");
    demo::write(&video).unwrap();
    let clip = Clip::of(&Video::open(&video).unwrap());
    let other = Clip {
        frames: clip.frames + 1,
        ..clip.clone()
    };
    let file = folder.path().join("a.motion");
    let save = |clip| save_bundle(&Project::new(clip), &video, &file, &|_| true).unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    let mut refused = |why: &str| {
        person.drop_file(&file);
        person.wait("the reason", |p| p.sees(why));
        assert!(person.window.state().desk.session().is_none());
        assert!(person.window.state().desk.missing().is_none());
    };

    save(other);
    refused("not the video the project was made with");
    save(clip);
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    refused("This file is damaged");
    // One byte in the middle of the video.
    let mut changed = whole.clone();
    changed[whole.len() / 2] ^= 1;
    std::fs::write(&file, changed).unwrap();
    refused("cannot be unpacked");
}

/// What an engine was asked to do and what it will say, held from outside.
#[derive(Clone, Default)]
struct Script(Rc<RefCell<(Vec<Job>, VecDeque<News>)>>);

/// Hands out a clip, and otherwise only what is in the script.
struct Slow {
    clip: Gap,
    script: Script,
}

impl Engine for Slow {
    fn start(&mut self, job: Job) {
        self.script.0.borrow_mut().0.push(job.clone());
        self.clip.start(job);
    }

    fn news(&mut self) -> Option<News> {
        let next = self.clip.news();
        next.or_else(|| self.script.0.borrow_mut().1.pop_front())
    }
}

impl Script {
    fn tell(&self, person: &mut Person<'_>, news: News) {
        self.0.borrow_mut().1.push_back(news);
        person.look();
    }

    fn has(&self, job: &Job) -> bool {
        self.0.borrow().0.contains(job)
    }

    fn opened_something(&self) -> bool {
        let jobs = &self.0.borrow().0;
        jobs.iter().any(|job| matches!(job, Job::Open(_)))
    }

    fn last_save(&self) -> Version {
        let jobs = &self.0.borrow().0;
        let mut saves = jobs.iter().rev().filter_map(|job| match job {
            Job::Save { version, .. } => Some(*version),
            _ => None,
        });
        saves.next().unwrap()
    }
}

/// With the copying of a long video under way.
fn copying<'a>(size: Vec2) -> (Person<'a>, Script, TempDir) {
    let script = Script::default();
    let engine = Slow {
        clip: Gap::new(),
        script: script.clone(),
    };
    let folder = tempfile::tempdir().unwrap();
    let mut person = Person::with(size, Box::new(engine));
    person.wait("the clip to open", |p| p.shows_video());
    share(&mut person, &folder.path().join("a.motion"));
    script.tell(&mut person, News::Copying(40));
    assert!(person.sees("40 %"), "at {size}");
    (person, script, folder)
}

#[test]
fn a_long_copy_shows_how_far_it_is_and_stops_from_the_keyboard() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, script, folder) = copying(size);
        // One at a time, and everything else still works.
        assert!(!person.window.state().desk.can_share());
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 1);
        person.find("Stop saving");
        person.tab_to("Stop saving");
        person.press(Key::Enter);
        assert!(script.has(&Job::StopCopying));
        assert!(person.sees("Stopping"));
        let file = folder.path().join("a.motion");
        script.tell(&mut person, News::CopyStopped(file));
        assert!(!person.sees("Stopping"));
        assert!(person.window.state().desk.can_share());
    }
}

fn asks_to_close(person: &mut Person<'_>) -> bool {
    person.window.state_mut().desk.take_requests() == [Request::Quit]
}

#[test]
fn closing_waits_for_the_file_and_says_so() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, script, folder) = copying(size);
        let to = folder.path().join("a.motion");
        person.press_with(Modifiers::COMMAND, Key::Q);
        assert!(person.sees("40 % done"), "at {size}");
        assert!(!asks_to_close(&mut person));
        script.tell(&mut person, News::Copying(80));
        assert!(person.sees("80 % done"));
        script.tell(&mut person, News::Shared { to, size: 1 });
        assert!(asks_to_close(&mut person));

        let (mut person, _, _folder) = copying(size);
        person.press_with(Modifiers::COMMAND, Key::Q);
        person.find("Close without waiting");
        person.click("Close without waiting");
        assert!(asks_to_close(&mut person));
        assert!(person.window.state().desk.may_quit());
    }
}

fn change(person: &mut Person<'_>) {
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.move_zero(Point::new(5.0, 5.0));
    session.settle();
}

/// The user gives up unsaved work, and is then asked about the file.
fn giving_up_work<'a>(size: Vec2) -> (Person<'a>, Script, TempDir) {
    let (mut person, script, folder) = copying(size);
    change(&mut person);
    person.press_with(Modifiers::COMMAND, Key::Q);
    person.click("Close without saving");
    assert!(!asks_to_close(&mut person));
    assert!(person.sees("40 % done"), "at {size}");
    // That has been settled.
    assert!(!person.sees("latest changes"));
    (person, script, folder)
}

/// The work and the file are two things to lose, so there are two questions.
#[test]
fn giving_up_unsaved_work_does_not_give_up_the_file() {
    let (mut person, _, _folder) = giving_up_work(LAPTOP_AT_200);
    person.click("Close without waiting");
    assert!(asks_to_close(&mut person));
    assert!(person.window.state().desk.may_quit());

    let (mut person, script, folder) = giving_up_work(LAPTOP_AT_200);
    let to = folder.path().join("a.motion");
    script.tell(&mut person, News::Shared { to, size: 1 });
    assert!(asks_to_close(&mut person));
    assert!(person.window.state().desk.may_quit());
}

#[test]
fn work_that_was_given_up_is_still_there_if_the_window_stays_open() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for end in ["cancelled", "failed"] {
            let (mut person, script, _folder) = giving_up_work(size);
            let failed = News::Failed("The disk is full.".into());
            match end {
                "cancelled" => person.click("Cancel"),
                _ => script.tell(&mut person, failed),
            }
            assert!(!asks_to_close(&mut person), "{end} at {size}");
            assert!(person.session().is_unsaved(), "{end} at {size}");
            // It is asked about again.
            person.press_with(Modifiers::COMMAND, Key::Q);
            assert!(person.sees("Save your work first?"), "{end} at {size}");
        }
    }
}

/// A save of the work waits until the file before it has been written.
#[test]
fn changes_that_wait_behind_a_file_are_spoken_of() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for to in ["close", "open"] {
            let (mut person, script, folder) = copying(size);
            change(&mut person);
            let mine = folder.path().join("mine.motion");
            person.window.state_mut().desk.save_to(mine.clone());
            person.look();
            match to {
                "close" => person.press_with(Modifiers::COMMAND, Key::Q),
                _ => person.drop_file(Path::new("other.mp4")),
            }
            assert!(person.sees("40 % done"), "{to} at {size}");
            assert!(person.sees("changes are not saved yet"), "{to} at {size}");
            assert!(person.sees("they may be lost"), "{to} at {size}");
            person.find("Cancel");

            // The first file alone is not what it waits for.
            let first = folder.path().join("a.motion");
            script.tell(&mut person, News::Shared { to: first, size: 1 });
            assert!(!asks_to_close(&mut person) && !script.opened_something());
            assert!(person.sees("what is new in it may be lost"));
            let version = script.last_save();
            script.tell(&mut person, News::Saved { to: mine, version });
            match to {
                "close" => assert!(asks_to_close(&mut person), "at {size}"),
                _ => assert!(script.opened_something(), "at {size}"),
            }
        }
    }
}

#[test]
fn a_file_too_large_for_email_is_said_to_be() {
    let (mut person, script, folder) = copying(LAPTOP_AT_200);
    let to = folder.path().join("a.motion");
    let size = 240_000_000;
    script.tell(&mut person, News::Shared { to, size });
    assert!(person.sees("240 MB") && person.sees("too large for most emails"));
    person.click("OK");
    assert!(!person.sees("240 MB"));
}

#[test]
fn unpacking_shows_how_far_it_is_and_can_be_given_up() {
    let script = Script::default();
    let engine = Slow {
        clip: Gap::new(),
        script: script.clone(),
    };
    let mut person = Person::with(LAPTOP_AT_200, Box::new(engine));
    person.wait("the clip to open", |p| p.shows_video());
    person.drop_file(Path::new("large.motion"));
    script.tell(&mut person, News::Unpacking(30));
    assert!(person.sees("Unpacking the video: 30 %"));
    person.click("Cancel");
    assert!(script.has(&Job::StopOpening));
    // The clip before is still there.
    assert!(person.shows_video());
}

#[test]
fn a_file_to_hand_in_can_be_decided_against() {
    let mut person = Person::at(LAPTOP_AT_200);
    open_sample(&mut person);
    for leave in ["click", "key"] {
        person.click("Menu");
        person.click(TO_HAND_IN);
        if leave == "click" {
            person.click("Cancel");
        } else {
            person.press(Key::Escape);
        }
        assert!(!person.sees("see and hear everyone"));
        assert!(person.window.state_mut().desk.take_requests().is_empty());
    }
}
