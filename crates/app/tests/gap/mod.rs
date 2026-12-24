//! A clip with one frame that cannot be read, as a damaged file has.

use std::collections::VecDeque;
use tracker_app::model::{Clip, Engine, Job, News, Opened, Picture};
use tracker_core::image::Yuv;
use tracker_core::project::{self, ClipRange, Project};

pub const FRAMES: usize = 10;
pub const MISSING: usize = 2;
const SIZE: (usize, usize) = (64, 48);
const RATE: f64 = 25.0;

/// Hands out grey pictures, except for the missing one.
pub struct Gap(VecDeque<News>);

impl Gap {
    pub fn new() -> Self {
        Self::open(RATE, None)
    }

    /// A clip that says it plays this many frames a second.
    pub fn at_rate(rate: f64) -> Self {
        Self::open(rate, None)
    }

    /// With some frames left out of the project.
    pub fn using(range: ClipRange) -> Self {
        Self::open(RATE, Some(range))
    }

    fn open(rate: f64, range: Option<ClipRange>) -> Self {
        let (name, (width, height)) = (String::from("damaged.mp4"), SIZE);
        let clip = Clip {
            name: name.clone(),
            width,
            height,
            times: (0..FRAMES).map(|frame| frame as f64 / RATE).collect(),
            sample: false,
        };
        let mut project = Project::new(project::Clip {
            name,
            width,
            height,
            frames: FRAMES,
            rate,
        });
        project.range = range;
        let opened = Opened {
            clip,
            project,
            file: None,
        };
        Self(VecDeque::from([News::Opened(Box::new(opened))]))
    }
}

impl Engine for Gap {
    fn start(&mut self, job: Job) {
        if let Job::Show { request, from, to } = job {
            let (width, height) = SIZE;
            for frame in (from..=to).filter(|frame| *frame != MISSING) {
                let data = vec![128; Yuv::byte_len(width, height)];
                let image = Yuv::new(width, height, data).unwrap();
                self.0.push_back(News::Picture(Picture { frame, image }));
            }
            self.0.push_back(News::Shown { request });
        }
    }

    fn news(&mut self) -> Option<News> {
        self.0.pop_front()
    }
}
