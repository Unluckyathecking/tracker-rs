//! The whole window: an open clip or none, and the questions around it.

use super::{Engine, Job, News, Session, is_project};
use std::path::PathBuf;
use tracker_core::project::Project;

/// Something the user has to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Opening,
    MakingSample,
}

/// What was asked for that would lose unsaved work.
#[derive(Clone, Debug, PartialEq)]
pub enum Leaving {
    Open(PathBuf),
    Sample,
    Quit,
}

/// Something only the surrounding program can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Let the user choose a video or project.
    AskWhatToOpen,
    /// Let the user find the video of a project.
    AskForVideo,
    AskWhereToSave,
    AskWhereToPutTable,
    Quit,
}

#[derive(Debug, Default)]
pub struct Desk {
    pub open: Option<Session>,
    busy: Option<Busy>,
    /// What went wrong last, until it is waved away.
    pub problem: Option<String>,
    /// What went well last, until the next thing happens.
    pub notice: Option<String>,
    /// A project whose video is missing.
    missing: Option<Box<Project>>,
    leaving: Option<Leaving>,
    /// Do what was asked once the project has been saved.
    leave_after_saving: bool,
    requests: Vec<Request>,
    jobs: Vec<Job>,
    /// Counts clips opened, so that the view can drop what belongs to the last.
    opened: u64,
}

impl Desk {
    pub fn busy(&self) -> Option<Busy> {
        self.busy
    }

    pub fn opened(&self) -> u64 {
        self.opened
    }

    pub fn missing(&self) -> Option<&Project> {
        self.missing.as_deref()
    }

    /// Give up on a project whose video is missing.
    pub fn forget_missing(&mut self) {
        self.missing = None;
    }

    /// What is waiting for an answer about unsaved work.
    pub fn leaving(&self) -> Option<&Leaving> {
        self.leaving.as_ref()
    }

    pub fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Open a file that was chosen or dropped.
    pub fn open_file(&mut self, path: PathBuf) {
        match self.missing.take() {
            Some(project) if !is_project(&path) => {
                self.busy = Some(Busy::Opening);
                self.jobs.push(Job::Attach {
                    project,
                    video: path,
                });
            }
            _ => self.leave(Leaving::Open(path)),
        }
    }

    pub fn open_sample(&mut self) {
        self.leave(Leaving::Sample);
    }

    pub fn quit(&mut self) {
        self.leave(Leaving::Quit);
    }

    /// Whether the window may close now.
    pub fn may_quit(&self) -> bool {
        !self.has_unsaved_work()
    }

    fn has_unsaved_work(&self) -> bool {
        self.open.as_ref().is_some_and(Session::is_unsaved)
    }

    fn leave(&mut self, to: Leaving) {
        if self.has_unsaved_work() {
            self.leaving = Some(to);
        } else {
            self.go(to);
        }
    }

    fn go(&mut self, to: Leaving) {
        self.problem = None;
        self.notice = None;
        match to {
            Leaving::Open(path) => {
                self.busy = Some(Busy::Opening);
                self.jobs.push(Job::Open(path));
            }
            Leaving::Sample => {
                self.busy = Some(Busy::MakingSample);
                self.jobs.push(Job::Sample);
            }
            Leaving::Quit => self.requests.push(Request::Quit),
        }
    }

    pub fn save_and_leave(&mut self) {
        self.leave_after_saving = true;
        self.save();
    }

    pub fn leave_without_saving(&mut self) {
        if let Some(to) = self.leaving.take() {
            if to == Leaving::Quit {
                self.open = None;
            }
            self.go(to);
        }
    }

    pub fn stay(&mut self) {
        self.leaving = None;
        self.leave_after_saving = false;
    }

    /// Save where it was saved before, or ask where.
    pub fn save(&mut self) {
        match self.open.as_ref().map(|s| s.file.clone()) {
            Some(Some(file)) => self.save_to(file),
            Some(None) => self.request(Request::AskWhereToSave),
            None => {}
        }
    }

    pub fn save_to(&mut self, to: PathBuf) {
        if let Some(session) = &mut self.open {
            session.is_being_saved();
            let project = Box::new(session.project().clone());
            self.jobs.push(Job::Save { project, to });
        }
    }

    pub fn save_table_to(&mut self, to: PathBuf) {
        if let Some(session) = &self.open {
            let text = session.analysis().csv();
            self.jobs.push(Job::SaveTable { text, to });
        }
    }

    /// The user closed a file dialog without choosing.
    pub fn nothing_chosen(&mut self) {
        self.stay();
    }

    /// Hand new jobs to the engine and take in its news.
    pub fn exchange(
        &mut self,
        engine: &mut dyn Engine,
        mut on_picture: impl FnMut(super::Picture),
    ) {
        // Jobs first, so that no news of a run just stopped gets through.
        self.hand_over(engine);
        while let Some(news) = engine.news() {
            match news {
                News::Picture(picture) => on_picture(picture),
                news => self.hear(news),
            }
        }
        if let Some(session) = &mut self.open {
            session.caught_up();
        }
        self.hand_over(engine);
    }

    fn hand_over(&mut self, engine: &mut dyn Engine) {
        if let Some(session) = &mut self.open {
            self.jobs.extend(session.take_jobs());
        }
        for job in self.jobs.drain(..) {
            engine.start(job);
        }
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Opened(opened) => {
                self.busy = None;
                self.opened += 1;
                self.open = Some(Session::new(*opened));
            }
            News::VideoMissing(project) => {
                self.busy = None;
                self.missing = Some(project);
            }
            News::NotOpened(why) => {
                self.busy = None;
                self.problem = Some(why);
            }
            News::Failed(why) => {
                self.stay();
                self.problem = Some(why);
            }
            News::Saved(file) => self.saved(file),
            News::TableSaved(file) => self.notice = Some(format!("Saved {}", name(&file))),
            News::FollowingFailed(why) => {
                self.problem = Some(why);
                self.with_session(Session::follow_ended);
            }
            News::Following { frame, mark } => {
                self.problem = None;
                self.with_session(|s| s.follow_begun(frame, mark));
            }
            News::Step(step) => self.with_session(|s| s.follow_step(step)),
            News::FollowingEnded => self.with_session(Session::follow_ended),
            News::Picture(_) => {}
        }
    }

    fn with_session(&mut self, act: impl FnOnce(&mut Session)) {
        if let Some(session) = &mut self.open {
            act(session);
        }
    }

    fn saved(&mut self, file: PathBuf) {
        self.notice = Some(format!("Saved {}", name(&file)));
        self.with_session(|s| s.was_saved(file));
        if std::mem::take(&mut self.leave_after_saving)
            && let Some(to) = self.leaving.take()
        {
            self.go(to);
        }
    }
}

fn name(file: &std::path::Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{mark, opened};
    use std::collections::VecDeque;
    use tracker_core::geom::Point;

    /// Remembers its jobs and tells the news it is given.
    #[derive(Default)]
    struct Fake {
        jobs: Vec<Job>,
        news: VecDeque<News>,
    }

    impl Engine for Fake {
        fn start(&mut self, job: Job) {
            self.jobs.push(job);
        }

        fn news(&mut self) -> Option<News> {
            self.news.pop_front()
        }
    }

    fn desk_with_clip() -> (Desk, Fake) {
        let (mut desk, mut engine) = (Desk::default(), Fake::default());
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, |_| {});
        (desk, engine)
    }

    fn change(desk: &mut Desk) {
        let session = desk.open.as_mut().unwrap();
        session.move_zero(Point::new(5.0, 5.0));
        session.settle();
    }

    #[test]
    fn unsaved_work_is_asked_about_before_it_is_lost() {
        let (mut desk, mut engine) = desk_with_clip();
        assert!(desk.may_quit());
        change(&mut desk);
        assert!(!desk.may_quit());
        desk.open_file("other.mp4".into());
        assert_eq!(desk.leaving(), Some(&Leaving::Open("other.mp4".into())));
        desk.exchange(&mut engine, |_| {});
        assert!(engine.jobs.is_empty());
        desk.leave_without_saving();
        desk.exchange(&mut engine, |_| {});
        assert_eq!(engine.jobs, [Job::Open("other.mp4".into())]);
    }

    #[test]
    fn saving_first_then_leaves() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        desk.save_to("mine.motion".into());
        engine.news.push_back(News::Saved("mine.motion".into()));
        desk.exchange(&mut engine, |_| {});
        assert!(matches!(engine.jobs[..], [Job::Save { .. }]));
        assert!(desk.may_quit());
        assert_eq!(desk.take_requests(), [Request::Quit]);
    }

    #[test]
    fn a_change_made_while_saving_is_still_unsaved() {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        desk.open.as_mut().unwrap().set_window(15);
        engine.news.push_back(News::Saved("mine.motion".into()));
        desk.exchange(&mut engine, |_| {});
        assert!(!desk.may_quit());
    }

    #[test]
    fn a_missing_video_can_be_found_by_hand() {
        let (mut desk, mut engine) = (Desk::default(), Fake::default());
        let project = Box::new(opened().project);
        engine.news.push_back(News::VideoMissing(project.clone()));
        desk.exchange(&mut engine, |_| {});
        assert!(desk.missing().is_some());
        desk.open_file("moved.mp4".into());
        desk.exchange(&mut engine, |_| {});
        let video = "moved.mp4".into();
        assert_eq!(engine.jobs, [Job::Attach { project, video }]);
    }

    #[test]
    fn a_failed_start_leaves_the_project_as_it_was() {
        let (mut desk, mut engine) = desk_with_clip();
        let session = desk.open.as_mut().unwrap();
        session.skip_length();
        session.click(0, Point::new(9.0, 9.0));
        engine
            .news
            .push_back(News::FollowingFailed("Nothing there.".into()));
        desk.exchange(&mut engine, |_| {});
        assert_eq!(desk.problem.as_deref(), Some("Nothing there."));
        let session = desk.open.as_ref().unwrap();
        assert!(session.is_settled() && session.can_undo().is_none());
    }

    #[test]
    fn a_problem_goes_away_once_tracking_works() {
        let (mut desk, mut engine) = desk_with_clip();
        desk.problem = Some("Nothing there.".into());
        let session = desk.open.as_mut().unwrap();
        session.skip_length();
        session.click(0, Point::new(9.0, 9.0));
        let begun = News::Following {
            frame: 0,
            mark: mark(0),
        };
        engine.news.push_back(begun);
        desk.exchange(&mut engine, |_| {});
        assert_eq!(desk.problem, None);
    }
}
