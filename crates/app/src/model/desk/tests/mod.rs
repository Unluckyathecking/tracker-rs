use super::*;
use crate::model::testing::{circle, opened, place, step, tracked};
use crate::model::{Aim, Opened, Picture, Placed, Tool};
use std::collections::VecDeque;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::import::Imported;

mod following;
mod leaving;
mod opening;
mod saving;
mod unsure;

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
    desk.exchange(&mut engine, &mut Pictures::default());
    (desk, engine)
}

fn change(desk: &mut Desk) {
    let session = desk.session_mut().unwrap();
    session.move_zero(Point::new(5.0, 5.0));
    session.settle();
}

/// Tell that the last save asked for has been done.
fn save_done(engine: &mut Fake) {
    let saves = engine.jobs.iter().rev().find_map(|job| match job {
        Job::Save { to, version, .. } => Some((to.clone(), *version)),
        _ => None,
    });
    let (to, version) = saves.unwrap();
    engine.news.push_back(News::Saved {
        to,
        version,
        video: None,
    });
}

/// Changed since.
fn desk_with_saved_file() -> (Desk, Fake) {
    let (mut desk, mut engine) = desk_with_clip();
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    change(&mut desk);
    (desk, engine)
}

/// The save asked for finds that something else has saved there.
fn find_changed(desk: &mut Desk, engine: &mut Fake) {
    desk.exchange(engine, &mut Pictures::default());
    let Some(Job::Save { to, version, .. }) = engine.jobs.last().cloned() else {
        panic!("{:?}", engine.jobs);
    };
    engine
        .news
        .push_back(News::ChangedElsewhere { to, version });
    desk.exchange(engine, &mut Pictures::default());
}

/// The next run of the experiment, chosen while this one is open.
fn choose_another(desk: &mut Desk, engine: &mut Fake) {
    let session = desk.session_mut().unwrap();
    session.ask_for_another("lamp", &vec![1, 2]).unwrap();
    desk.exchange(engine, &mut Pictures::default());
    assert_eq!(desk.take_requests(), [Request::AskForAnother]);
    desk.open_another("second.mp4".into());
}
