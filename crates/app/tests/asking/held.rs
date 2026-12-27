//! A program that says what it found only when the test lets it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tracker_app::model::{Clip, Engine, Job, News, Opened, Picture};
use tracker_core::follow::{self, Circle};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{self, Mark, Project};
use tracker_core::track::{Guess, Miss, Object};

const FRAMES: usize = 10;
const SIZE: (usize, usize) = (320, 240);
const RATE: f64 = 25.0;

#[derive(Default)]
struct State {
    news: VecDeque<News>,
    looks: Vec<(u64, Point)>,
    followed: Vec<Circle>,
    /// The first frame and the number of the last run.
    run: Option<(usize, u32)>,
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

    /// The last run finds the object in the frame of the click and in no other.
    pub fn lose(&self) {
        self.find(1);
    }

    /// The last run finds the object in this many frames, a little further on in each, and
    /// in no other.
    pub fn find(&self, count: usize) {
        let (start, run) = self.0.borrow().run.expect("nothing was followed");
        let circle = self.followed().pop().unwrap();
        let (Circle::Found(Object { centre, radius, .. }) | Circle::Drawn { centre, radius }) =
            circle;
        for frame in start..FRAMES {
            let gone = 6.0 * (frame - start) as f64;
            let place = centre + Point::new(gone, 0.0);
            let mark = Mark {
                cov: Cov2::round(0.0),
                run: Some(run),
                ..Mark::by_hand(frame as f64 / RATE, place, radius)
            };
            self.tell(News::Step(Box::new(follow::Step {
                frame,
                found: (frame < start + count).then_some(mark).ok_or(Miss::Unlike),
                end: FRAMES - 1,
                picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
                slid: None,
                block: None,
            })));
        }
        self.tell(News::FollowingEnded);
    }
}

impl Engine for Held {
    fn start(&mut self, job: Job) {
        match job {
            Job::Show { request, from, to } => {
                let (width, height) = SIZE;
                for frame in from..=to {
                    let data = vec![128; Yuv::byte_len(width, height)];
                    let image = Yuv::new(width, height, data).unwrap().into();
                    self.tell(News::Picture(Picture { frame, image }));
                }
                self.tell(News::Shown { request });
            }
            Job::Look { request, at, .. } => self.0.borrow_mut().looks.push((request, at)),
            Job::Follow {
                start, circle, run, ..
            } => {
                let mut state = self.0.borrow_mut();
                state.followed.push(circle);
                state.run = Some((start, run));
            }
            _ => {}
        }
    }

    fn news(&mut self) -> Option<News> {
        self.0.borrow_mut().news.pop_front()
    }
}
