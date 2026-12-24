//! A program that says what it found only when the test lets it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tracker_app::model::{Clip, Engine, Job, News, Opened, Picture};
use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{self, Project};
use tracker_core::track::{Guess, Object};

const FRAMES: usize = 10;
const SIZE: (usize, usize) = (320, 240);
const RATE: f64 = 25.0;

#[derive(Default)]
struct State {
    news: VecDeque<News>,
    looks: Vec<(u64, Point)>,
    followed: Vec<Circle>,
}

#[derive(Clone)]
pub struct Held(Rc<RefCell<State>>);

pub fn object(centre: Point, radius: f64) -> Object {
    Object {
        centre,
        radius,
        plane: 0,
    }
}

impl Held {
    /// A clip of grey pictures.
    pub fn new() -> Self {
        let (name, (width, height)) = (String::from("grey.mp4"), SIZE);
        let opened = Opened {
            clip: Clip {
                name: name.clone(),
                width,
                height,
                times: (0..FRAMES).map(|frame| frame as f64 / RATE).collect(),
                sample: false,
            },
            project: Project::new(project::Clip {
                name,
                width,
                height,
                frames: FRAMES,
                rate: RATE,
            }),
            file: None,
            recovered: None,
        };
        let state = State::default();
        let held = Self(Rc::new(RefCell::new(state)));
        held.tell(News::Opened(Box::new(opened)));
        held
    }

    fn tell(&self, news: News) {
        self.0.borrow_mut().news.push_back(news);
    }

    /// The places looked at so far.
    pub fn looks(&self) -> Vec<Point> {
        self.0.borrow().looks.iter().map(|(_, at)| *at).collect()
    }

    /// The circles followed so far.
    pub fn followed(&self) -> Vec<Circle> {
        self.0.borrow().followed.clone()
    }

    /// The end of the last look.
    pub fn answer(&self, guess: Guess) {
        let last = self.0.borrow().looks.last().copied();
        let (request, _) = last.expect("nothing was looked at");
        self.tell(News::Looked { request, guess });
    }
}

impl Engine for Held {
    fn start(&mut self, job: Job) {
        match job {
            Job::Show { request, from, to } => {
                let (width, height) = SIZE;
                for frame in from..=to {
                    let data = vec![128; Yuv::byte_len(width, height)];
                    let image = Yuv::new(width, height, data).unwrap();
                    self.tell(News::Picture(Picture { frame, image }));
                }
                self.tell(News::Shown { request });
            }
            Job::Look { request, at, .. } => self.0.borrow_mut().looks.push((request, at)),
            Job::Follow { circle, .. } => self.0.borrow_mut().followed.push(circle),
            _ => {}
        }
    }

    fn news(&mut self) -> Option<News> {
        self.0.borrow_mut().news.pop_front()
    }
}
