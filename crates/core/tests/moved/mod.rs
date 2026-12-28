//! A camera whose motion is known, and what a student would mark in its pictures.
#![allow(dead_code, reason = "each test uses its own part")]

use nalgebra::{Rotation3, Vector3};
use std::collections::BTreeMap;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::kinematics::FOLLOWED_LINK;
use tracker_core::project::{CameraMoves, Clip, FixedPoint, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

pub const WIDTH: f64 = 1920.0;
pub const HEIGHT: f64 = 1080.0;
/// As [`tracker_core::calibration::Calibration::click_error`] has it for this size.
pub const CLICK: f64 = 2.4;

/// Pixels to a metre in the chosen frame.
pub const METRE: f64 = 600.0;

/// How followed places scatter, and how much less than that they state.
const SCATTER: f64 = 0.08;
const UNDERSTATED: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    Still,
    Shake,
    Pan,
    Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Following,
    Hand,
}

/// Where the camera looks: across, down, roll, and how far it is zoomed in.
#[derive(Clone, Copy)]
pub struct Look {
    pub angles: [f64; 3],
    pub zoom: f64,
    /// How far it was carried, over the distance of the motion.
    pub carried: f64,
}

pub struct Film {
    pub rate: f64,
    pub looks: Vec<Look>,
    pub chosen: usize,
    /// Of the lens in the chosen frame, in pixels.
    pub focal: f64,
}

impl Film {
    pub fn new(noise: &mut Noise, moves: Moves, rate: f64, frames: usize) -> Self {
        // Phones film with 1.4 to 2 without zoom, as its square.
        let focal = WIDTH / (1.0 + 1.0 * noise.uniform()).sqrt();
        let shake = match moves {
            Moves::Still => 0.0,
            Moves::Shake => 12.0,
            Moves::Pan | Moves::Zoom => 4.0,
        };
        // Slow sway and quick tremble.
        let mut waves = |size: f64| -> Vec<[f64; 3]> {
            let sizes = [1.0, 0.5, 0.15];
            let rates = [(0.3, 1.0), (1.0, 3.0), (4.0, 9.0)];
            let waves = sizes.iter().zip(rates).map(|(part, (from, to))| {
                let hertz = from + (to - from) * noise.uniform();
                [size * part, hertz, 6.3 * noise.uniform()]
            });
            waves.collect()
        };
        let roll = if moves == Moves::Still { 0.0 } else { 0.004 };
        let sways = [shake / focal, shake / focal, roll].map(&mut waves);
        let seconds = frames as f64 / rate;
        let way = if noise.uniform() < 0.5 { -1.0 } else { 1.0 };
        let looks = (0..frames).map(|k| {
            let t = k as f64 / rate;
            let sway = |waves: &Vec<[f64; 3]>| -> f64 {
                let at = |[size, hertz, phase]: &[f64; 3]| {
                    size * (std::f64::consts::TAU * hertz * t + phase).sin()
                };
                waves.iter().map(at).sum()
            };
            let mut angles = [&sways[0], &sways[1], &sways[2]].map(sway);
            if moves == Moves::Pan {
                angles[0] += way * 0.5 * WIDTH / focal * t / seconds;
            }
            let zoom = match moves {
                Moves::Zoom => 1.0 + 0.6 * t / seconds,
                _ => 1.0,
            };
            Look {
                angles,
                zoom,
                carried: 0.0,
            }
        });
        let looks = looks.collect();
        let chosen = (noise.uniform() * frames as f64) as usize;
        Self {
            rate,
            looks,
            chosen,
            focal,
        }
    }

    fn turn(&self, frame: usize) -> Rotation3<f64> {
        let [across, down, roll] = self.looks[frame].angles;
        Rotation3::from_axis_angle(&Vector3::z_axis(), roll)
            * Rotation3::from_axis_angle(&Vector3::x_axis(), down)
            * Rotation3::from_axis_angle(&Vector3::y_axis(), across)
    }

    /// Where something is seen in a frame, from where it is seen in the chosen one. `far` is
    /// how far away it is, over the distance of the motion.
    pub fn seen(&self, frame: usize, at: Point, far: f64) -> Point {
        let (look, first) = (self.looks[frame], self.looks[self.chosen]);
        let ray = Vector3::new(
            (at.x - WIDTH / 2.0) / self.focal,
            (at.y - HEIGHT / 2.0) / self.focal,
            1.0,
        ) * far;
        let carried = Vector3::new(look.carried - first.carried, 0.0, 0.0);
        let ray = self.turn(frame) * (self.turn(self.chosen).inverse() * ray - carried);
        let focal = self.focal * look.zoom / first.zoom;
        Point::new(
            WIDTH / 2.0 + focal * ray.x / ray.z,
            HEIGHT / 2.0 + focal * ray.y / ray.z,
        )
    }

    /// The other way round, for a camera that is not carried along.
    pub fn back(&self, frame: usize) -> impl Fn(Point) -> Point {
        let (here, there) = (self.focal * self.size(frame), self.focal);
        let turn = self.turn(self.chosen) * self.turn(frame).inverse();
        let middle = Point::new(WIDTH / 2.0, HEIGHT / 2.0);
        move |pixel| {
            let off = pixel - middle;
            let ray = turn * Vector3::new(off.x / here, off.y / here, 1.0);
            middle + Point::new(ray.x, ray.y) * (there / ray.z)
        }
    }

    /// How large it looks, against the chosen frame.
    pub fn size(&self, frame: usize) -> f64 {
        self.looks[frame].zoom / self.looks[self.chosen].zoom
    }

    pub fn project(&self) -> Project {
        let clip = Clip {
            name: "moved.mp4".into(),
            width: WIDTH as usize,
            height: HEIGHT as usize,
            frames: self.looks.len(),
            rate: self.rate,
        };
        Project::new(clip)
    }

    /// Marks on something, given by its places in the chosen frame.
    pub fn marks(
        &self,
        noise: &mut Noise,
        by: By,
        run: u32,
        far: f64,
        is_object: bool,
        at: impl Fn(f64) -> Point,
    ) -> BTreeMap<usize, Mark> {
        // What is followed is what was clicked, so only the middle of an object is missed.
        let miss = match (by, is_object) {
            (By::Following, true) => two(noise, CLICK),
            _ => Point::default(),
        };
        let mut off = two(noise, SCATTER);
        let mut clicked = None;
        let mut marks = BTreeMap::new();
        for frame in 0..self.looks.len() {
            let next = two(noise, SCATTER * (1.0 - FOLLOWED_LINK.powi(2)).sqrt());
            off = off * FOLLOWED_LINK + next;
            let pixel = self.seen(frame, at(frame as f64 / self.rate), far);
            let is_seen = (0.0..WIDTH).contains(&pixel.x) && (0.0..HEIGHT).contains(&pixel.y);
            if !is_seen {
                continue;
            }
            let time = frame as f64 / self.rate;
            let mark = match by {
                By::Hand => Mark::by_hand(time, pixel + two(noise, CLICK), 20.0),
                By::Following => {
                    let (start, size) = *clicked.get_or_insert((off, self.size(frame)));
                    let is_first = marks.is_empty();
                    let error = SCATTER / UNDERSTATED;
                    Mark {
                        time,
                        pixel: pixel + off - start + miss * (self.size(frame) / size),
                        cov: Cov2::round(if is_first { 0.0 } else { error }),
                        radius: 20.0 * self.size(frame),
                        run: Some(run),
                    }
                }
            };
            marks.insert(frame, mark);
        }
        marks
    }

    pub fn length(&self, noise: &mut Noise) -> Scale {
        let at = Point::new(400.0, 900.0);
        Scale::Line {
            a: at + two(noise, CLICK),
            b: at + Point::new(1.5 * METRE, 0.0) + two(noise, CLICK),
            length: 1.5,
        }
    }
}

pub fn two(noise: &mut Noise, sigma: f64) -> Point {
    Point::new(noise.gaussian(), noise.gaussian()) * sigma
}

/// Places for fixed points in the chosen frame. For a pan they reach further than its picture.
pub fn spots(noise: &mut Noise, count: usize, moves: Moves) -> Vec<Point> {
    let (from, to) = match moves {
        Moves::Pan => (-0.5 * WIDTH, 1.5 * WIDTH),
        // What is near the edge is lost by the zoom.
        Moves::Zoom => (0.3 * WIDTH, 0.7 * WIDTH),
        _ => (0.1 * WIDTH, 0.9 * WIDTH),
    };
    let spot = |k: usize| {
        let part = (k as f64 + 0.2 + 0.6 * noise.uniform()) / count as f64;
        let high = 0.3 * noise.uniform() + if k.is_multiple_of(2) { 0.25 } else { 0.55 };
        Point::new(from + (to - from) * part, HEIGHT * high)
    };
    (0..count).map(spot).collect()
}

/// A throw, in metres: place, speed and acceleration, up and to the right.
#[derive(Clone, Copy)]
pub struct Throw {
    pub start: Point,
    pub speed: Point,
    pub pull: Point,
}

impl Throw {
    pub fn new(noise: &mut Noise, seconds: f64) -> Self {
        // It stays in the picture: down and up again within half a metre.
        let across = 1.2 / seconds * (0.6 + 0.4 * noise.uniform());
        Self {
            start: Point::new(-0.6, 0.0),
            speed: Point::new(across, 2.0 / seconds),
            pull: Point::new(0.0, -4.0 / seconds.powi(2)),
        }
    }

    pub fn at(&self, t: f64) -> [Point; 3] {
        [
            self.start + self.speed * t + self.pull * (t * t / 2.0),
            self.speed + self.pull * t,
            self.pull,
        ]
    }

    /// In the chosen frame.
    pub fn pixel(&self, t: f64) -> Point {
        let [place, ..] = self.at(t);
        Point::new(
            WIDTH / 2.0 + METRE * place.x,
            HEIGHT / 2.0 - METRE * place.y,
        )
    }
}

/// A whole clip of a throw, marked.
pub struct Marked {
    pub film: Film,
    pub throw: Throw,
    pub project: Project,
}

pub struct How {
    pub moves: Moves,
    pub rate: f64,
    pub seconds: f64,
    pub object: By,
    pub fixed: By,
    pub count: usize,
}

pub fn filmed(noise: &mut Noise, how: &How) -> Marked {
    let film = Film::new(
        noise,
        how.moves,
        how.rate,
        (how.seconds * how.rate) as usize,
    );
    let throw = Throw::new(noise, how.seconds);
    let mut project = film.project();
    project.calibration.scale = Some(film.length(noise));
    project.calibration.unit = "m".into();
    let mut object = TrackedObject::new("Ball");
    object.marks = film.marks(noise, how.object, 0, 1.0, true, |t| throw.pixel(t));
    project.objects.push(object);
    let points = spots(noise, how.count, how.moves);
    let points = points.into_iter().map(|at| FixedPoint {
        marks: film.marks(noise, how.fixed, 0, 1.0, false, |_| at),
    });
    project.camera = Some(CameraMoves {
        frame: film.chosen,
        axes_in: None,
        points: points.collect(),
    });
    Marked {
        film,
        throw,
        project,
    }
}
