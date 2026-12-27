//! The circle through the points of an object, against exact circles.

use tracker_core::calibration::{Calibration, Scale};
use tracker_core::geom::{Cov2, Point};
use tracker_core::measure::{Circle, MeasureError};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RUNS: u32 = 400;
const FRAME: f64 = 1.0 / 60.0;
/// In pixels, or on the plane of a tilted camera in centimetres.
const CENTRE: Point = Point::new(300.0, 220.0);

fn shake(rng: &mut Noise) -> Point {
    Point::new(rng.gaussian(), rng.gaussian())
}

/// How the circle was filmed and followed.
#[derive(Clone, Copy)]
struct Take {
    frames: usize,
    radius: f64,
    /// From where to where, in degrees.
    arc: [f64; 2],
    /// The error of a followed place in pixels, and how much of it the next one keeps.
    noise: f64,
    link: f64,
    /// Clicks that it was followed from. None if each place was put by hand.
    clicks: usize,
    /// Whether the spot that was clicked goes round with the object.
    turns: bool,
    /// Whether the zero of the axes was placed. Otherwise it is on the first mark.
    has_zero: bool,
    is_tilted: bool,
}

const TAKE: Take = Take {
    frames: 60,
    radius: 100.0,
    arc: [0.0, 330.0],
    noise: 0.05,
    link: 0.0,
    clicks: 1,
    turns: false,
    has_zero: false,
    is_tilted: false,
};

/// Where a camera that looks across a table sees a place on it, given in centimetres from the
/// left and from the top of what would be the picture from above.
fn tilted(p: Point) -> Point {
    let far = 1.0 + 0.0016 * (480.0 - p.y);
    Point::new(
        320.0 + (p.x - 320.0) / far,
        470.0 - (480.0 - p.y) * 0.8 / far,
    )
}

impl Take {
    fn see(&self, p: Point) -> Point {
        if self.is_tilted { tilted(p) } else { p }
    }

    fn at(&self, frame: usize) -> (Point, f64) {
        let [from, to] = self.arc;
        let part = frame as f64 / (self.frames - 1) as f64;
        let turn = (from + (to - from) * part).to_radians();
        let away = Point::new(turn.cos(), -turn.sin());
        (CENTRE + away * self.radius, turn)
    }

    fn scale(&self, rng: &mut Noise, error: f64) -> Scale {
        if self.is_tilted {
            let corners = [(150.0, 400.0), (480.0, 400.0), (480.0, 80.0), (150.0, 80.0)];
            let corners = corners.map(|(x, y)| tilted(Point::new(x, y)) + shake(rng) * error);
            Scale::Rectangle {
                corners,
                width: 330.0,
                height: 320.0,
            }
        } else {
            let [a, b] =
                [(50.0, 60.0), (50.0, 420.0)].map(|(x, y)| Point::new(x, y) + shake(rng) * error);
            let length = 360.0;
            Scale::Line { a, b, length }
        }
    }

    /// Its true path may be put somewhere else by `bent`.
    fn film(&self, rng: &mut Noise, bent: impl Fn(Point) -> Point) -> Project {
        let clip = Clip {
            name: "a.mp4".into(),
            width: 640,
            height: 480,
            frames: self.frames,
            rate: 1.0 / FRAME,
        };
        let mut project = Project::new(clip);
        let error = Calibration::pixels(640, 480).click_error();
        project.calibration.scale = Some(self.scale(rng, error));
        project.calibration.unit = "cm".into();
        if self.has_zero {
            project.calibration.origin = Some(self.see(Point::new(200.0, 300.0)));
        }
        let mut object = TrackedObject::new("A");
        let mut off = Point::default();
        let mut click = Point::default();
        let mut last = None;
        for frame in 0..self.frames {
            let run = (self.clicks > 0).then(|| frame * self.clicks / self.frames);
            let (at, turn) = self.at(frame);
            let at = bent(at);
            let begins = run != last;
            if begins {
                click = shake(rng) * error;
                off = shake(rng) * self.noise;
            }
            last = run;
            let new = (1.0 - self.link * self.link).sqrt();
            off = off * self.link + shake(rng) * (self.noise * new);
            // The picture's y goes down.
            let turned = if self.turns {
                click.rotated(-turn)
            } else {
                click
            };
            let (pixel, cov) = match run {
                Some(_) if begins => (self.see(at) + turned, 0.0),
                Some(_) => (self.see(at) + turned + off, 0.02),
                None => (self.see(at) + shake(rng) * error, error),
            };
            let mark = Mark {
                cov: Cov2::round(cov),
                run: run.map(|run| run as u32),
                ..Mark::by_hand(frame as f64 * FRAME, pixel, 8.0)
            };
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
        project
    }

    /// Share of circles whose intervals hold the true radius and centre, the share that
    /// were given at all, and how many times larger the usual ± is than it has to be. An
    /// error under that of a click is passed over, as nobody could know it to be so small.
    fn coverage(&self) -> ([f64; 3], f64, [f64; 3]) {
        let mut rng = Noise::new(5);
        let (mut inside, mut read) = ([0u32; 3], 0);
        let (mut told, mut real) = ([0.0; 3], [0.0; 3]);
        let zero = match self.has_zero {
            true => Point::new(200.0, 300.0),
            false => self.at(0).0,
        };
        for _ in 0..RUNS {
            let project = self.film(&mut rng, |at| at);
            let analysis = project.analyse(&project.objects[0]).unwrap();
            let Ok(found) = analysis.circle(0..analysis.rows.len()) else {
                continue;
            };
            read += 1;
            assert!(!found.is_off, "{found:?}");
            let r = found.radius.measured();
            let (c, cov) = (found.centre, found.centre_cov);
            for (k, (miss, sigma)) in [
                (r.value - self.radius, r.sigma),
                (c.x - (CENTRE.x - zero.x), cov.sigma_x()),
                (c.y - (zero.y - CENTRE.y), cov.sigma_y()),
            ]
            .into_iter()
            .enumerate()
            {
                inside[k] += u32::from(miss.abs() < 1.96 * sigma);
                told[k] += sigma * sigma;
                real[k] += miss * miss;
            }
        }
        (
            inside.map(|n| f64::from(n) / f64::from(read.max(1))),
            f64::from(read) / f64::from(RUNS),
            std::array::from_fn(|k| {
                let click = Calibration::pixels(640, 480).click_error();
                let mean = |sum: f64| (sum / f64::from(read.max(1))).sqrt();
                mean(told[k]) / mean(real[k]).max(click)
            }),
        )
    }
}

fn through(project: &Project) -> Result<Circle, MeasureError> {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    analysis.circle(0..analysis.rows.len())
}

/// What a camera does that is not square to a wheel, and other paths that are not circles.
#[test]
fn a_path_that_is_no_circle_is_told_apart() {
    let off = |take: Take, bent: &dyn Fn(Point) -> Point| {
        let found = |seed| through(&take.film(&mut Noise::new(seed), bent)).map(|c| c.is_off);
        (0..20).filter(|seed| found(*seed) == Ok(true)).count()
    };
    let squashed = |by: f64| move |p: Point| Point::new(p.x, CENTRE.y + (p.y - CENTRE.y) * by);
    assert_eq!(off(TAKE, &squashed(0.85)), 20);
    // Seen from 5 degrees to the side.
    assert_eq!(off(TAKE, &squashed(0.996)), 0);
    let by_hand = Take {
        clicks: 0,
        frames: 12,
        ..TAKE
    };
    assert_eq!(off(by_hand, &squashed(0.7)), 20);
    assert_eq!(off(by_hand, &squashed(0.996)), 0);
}

#[test]
fn rest_and_straight_lines_give_no_circle() {
    for seed in 0..50 {
        let film = |bent: &dyn Fn(Point) -> Point| TAKE.film(&mut Noise::new(seed), bent);
        let still = through(&film(&|_| CENTRE));
        assert_eq!(still, Err(MeasureError::TooCrowded));
        let line = through(&film(&|p| Point::new(p.x, 0.5 * p.x)));
        assert_eq!(line, Err(MeasureError::TooStraight));
    }
    let two = TAKE.film(&mut Noise::new(1), |p| p);
    let analysis = two.analyse(&two.objects[0]).unwrap();
    for rows in [0..2, 5..5, 50..70] {
        assert_eq!(analysis.circle(rows), Err(MeasureError::TooFewPoints));
    }
}

#[test]
fn the_reach_is_how_far_round_the_points_go() {
    for (arc, turns) in [([0.0, 90.0], 90.0), ([170.0, 410.0], 240.0)] {
        let take = Take { arc, ..TAKE };
        let found = through(&take.film(&mut Noise::new(3), |p| p)).unwrap();
        assert!((found.reach.to_degrees() - turns).abs() < 1.0, "{found:?}");
    }
}

/// It is worked out while somebody looks on.
#[test]
fn a_long_track_takes_no_time() {
    let long = Take {
        frames: 3000,
        arc: [0.0, 9000.0],
        ..TAKE
    };
    let project = long.film(&mut Noise::new(4), |p| p);
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let start = std::time::Instant::now();
    let found = analysis.circle(0..3000).unwrap();
    println!("PASSMARK circle through 3000 points: {:?}", start.elapsed());
    assert!((found.radius.value - 100.0).abs() < 3.0);
    assert!(start.elapsed().as_secs_f64() < 1.0);
}

#[test]
fn stated_intervals_hold_the_truth() {
    for (name, take) in [
        ("a whole turn", TAKE),
        (
            "a spot that goes round",
            Take {
                turns: true,
                ..TAKE
            },
        ),
        ("neighbours off together", Take { link: 0.85, ..TAKE }),
        (
            "neighbours off together a lot",
            Take {
                link: 0.85,
                noise: 0.3,
                frames: 150,
                ..TAKE
            },
        ),
        (
            "a pendulum",
            Take {
                arc: [240.0, 300.0],
                radius: 180.0,
                link: 0.85,
                ..TAKE
            },
        ),
        (
            "a pendulum, a spot that turns with it",
            Take {
                arc: [240.0, 300.0],
                radius: 180.0,
                turns: true,
                ..TAKE
            },
        ),
        ("three clicks", Take { clicks: 3, ..TAKE }),
        (
            "three clicks on a quarter",
            Take {
                clicks: 3,
                arc: [10.0, 100.0],
                link: 0.85,
                ..TAKE
            },
        ),
        (
            "three clicks that go round",
            Take {
                clicks: 3,
                turns: true,
                ..TAKE
            },
        ),
        (
            "axes that were placed",
            Take {
                has_zero: true,
                ..TAKE
            },
        ),
        (
            "axes that were placed, a spot that goes round",
            Take {
                has_zero: true,
                turns: true,
                ..TAKE
            },
        ),
        (
            "by hand",
            Take {
                clicks: 0,
                frames: 20,
                ..TAKE
            },
        ),
        (
            "by hand, few",
            Take {
                clicks: 0,
                frames: 6,
                has_zero: true,
                ..TAKE
            },
        ),
        (
            "few followed",
            Take {
                frames: 8,
                link: 0.85,
                ..TAKE
            },
        ),
        (
            "a quick turn, badly followed",
            Take {
                frames: 20,
                noise: 0.3,
                link: 0.85,
                ..TAKE
            },
        ),
        (
            "a quarter, badly followed",
            Take {
                arc: [0.0, 90.0],
                frames: 25,
                noise: 0.3,
                link: 0.85,
                ..TAKE
            },
        ),
        (
            "a tilted camera",
            Take {
                is_tilted: true,
                ..TAKE
            },
        ),
        (
            "a tilted camera, a quarter by hand",
            Take {
                is_tilted: true,
                arc: [20.0, 130.0],
                clicks: 0,
                frames: 15,
                has_zero: true,
                ..TAKE
            },
        ),
        (
            "a tilted camera, a spot that goes round",
            Take {
                is_tilted: true,
                turns: true,
                link: 0.85,
                ..TAKE
            },
        ),
    ] {
        let (found, read, wide) = take.coverage();
        println!("PASSMARK circle through a track, {name}: {found:.3?}, ± {wide:.1?} times");
        assert!(read > 0.99, "{name}: only {read} gave a circle");
        for share in found {
            assert!(share >= 0.92, "{name} {found:?}");
        }
        // One so wide that it is always right would say nothing.
        for wide in wide {
            assert!(wide < 4.0, "{name} {wide:?}");
        }
    }
}
