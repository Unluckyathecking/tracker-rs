//! Made-up clips of school practicals, as the points that tracking would give.

use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

pub const G: f64 = 9.81;
const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 720.0;

/// Places in metres, `STEP` seconds apart.
pub type Path = Vec<Point>;
const STEP: f64 = 1e-3;

/// How something was filmed, in truth and as the user told the program.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// Frames a second when filming, and in the file.
    pub filmed: f64,
    pub played: f64,
    pub declared: bool,
    /// Roll in radians.
    pub tilt: f64,
    /// Pixels it moves about by.
    pub shake: f64,
    /// As `Lens::bulge`, which the user does not know about.
    pub bulge: f64,
    /// Pixels between the click and the middle of the object, which turns.
    pub off_centre: f64,
    /// Every so many frames, the user puts a point by hand. 0 if tracking does it.
    pub by_hand: usize,
    /// The user clicks the object again half way.
    pub again: bool,
}

pub struct Practical {
    /// One path for each object.
    pub paths: Vec<Path>,
    /// Radius in metres.
    pub radius: f64,
    /// A sensible fit, if the user made one. Times are in seconds of real time.
    pub fit: Option<FitChoice>,
    /// Tilt of the axes that the user chose.
    pub axes: f64,
}

pub fn between(rng: &mut Noise, low: f64, high: f64) -> f64 {
    low + (high - low) * rng.uniform()
}

pub fn pick<T: Copy>(rng: &mut Noise, from: &[T]) -> T {
    from[(rng.uniform() * from.len() as f64) as usize]
}

pub fn chance(rng: &mut Noise, p: f64) -> bool {
    rng.uniform() < p
}

pub fn fitted(axis: Axis, model: Model) -> FitChoice {
    FitChoice {
        axis,
        model,
        between: None,
    }
}

/// An ordinary camera, held nearly level.
pub fn camera(rng: &mut Noise) -> Camera {
    let (filmed, played, declared) = pick(
        rng,
        &[
            (30.0, 30.0, false),
            (30.0, 30.0, false),
            (60.0, 60.0, false),
            (50.0, 50.0, false),
            (120.0, 120.0, false),
            (240.0, 240.0, false),
            (120.0, 30.0, true),
            (240.0, 30.0, true),
        ],
    );
    Camera {
        filmed,
        played,
        declared,
        tilt: 0.015 * rng.gaussian(),
        shake: 0.0,
        bulge: 0.0,
        off_centre: 0.0,
        by_hand: 0,
        again: false,
    }
}

/// With one more thing that is not quite right.
pub fn rough(rng: &mut Noise) -> Camera {
    let mut camera = camera(rng);
    match pick(rng, &[0, 1, 2, 3]) {
        0 => camera.bulge = between(rng, -0.04, 0.04),
        1 => camera.off_centre = between(rng, 0.5, 3.0),
        2 => camera.by_hand = if camera.filmed > 70.0 { 5 } else { 1 },
        _ => camera.again = true,
    }
    camera
}

/// Move from a place under an acceleration that may depend on place and speed.
pub fn moved(
    time: f64,
    mut place: Point,
    mut speed: Point,
    acceleration: impl Fn(Point, Point) -> Point,
) -> Path {
    let mut path = Path::new();
    for _ in 0..(time / STEP) as usize {
        path.push(place);
        // Middle of each step, which is exact for a constant acceleration.
        let half = speed + acceleration(place, speed) * (STEP / 2.0);
        place = place + half * STEP;
        speed = half + acceleration(place, half) * (STEP / 2.0);
    }
    path
}

/// Falling through air in which it could never fall faster than `limit`.
pub fn in_air(gravity: f64, limit: f64) -> impl Fn(Point, Point) -> Point {
    move |_, v| Point::new(0.0, -gravity) - v * (gravity * v.length() / (limit * limit))
}

/// Held for a while, let go, and perhaps bouncing.
pub fn drop(rng: &mut Noise, gravity: f64, limit: f64) -> Practical {
    let height = between(rng, 0.5, 2.5);
    let hold = if chance(rng, 0.5) {
        between(rng, 0.05, 0.5)
    } else {
        0.0
    };
    let mut path = moved(hold, Point::new(0.0, height), Point::default(), |_, _| {
        Point::default()
    });
    let fall = |from: Point, speed: f64| {
        let mut path = moved(9.0, from, Point::new(0.0, speed), in_air(gravity, limit));
        path.truncate(path.iter().position(|p| p.y < 0.0).unwrap_or(path.len()));
        path
    };
    path.extend(fall(Point::new(0.0, height), 0.0));
    let landed = path.len() as f64 * STEP;
    if chance(rng, 0.5) {
        let up = (2.0 * gravity * height).sqrt() * between(rng, 0.5, 0.8);
        path.extend(fall(Point::default(), up));
    }
    // Someone who fits a fall that has other motion around it picks the fall out.
    let fit = FitChoice {
        between: Some((hold + 0.02, landed - 0.02)),
        ..fitted(Axis::Y, Model::Parabola)
    };
    Practical {
        paths: vec![path],
        radius: between(rng, 0.01, 0.05),
        fit: chance(rng, 0.5).then_some(fit),
        axes: 0.0,
    }
}

pub fn throw(rng: &mut Noise, gravity: f64, limit: f64) -> Practical {
    let angle = between(rng, 0.6, 1.4);
    let speed = between(rng, 2.5, 6.0);
    let side = pick(rng, &[-1.0, 1.0]);
    let start = Point::new(side * speed * angle.cos(), speed * angle.sin());
    let time = between(rng, 1.6, 2.2) * start.y / gravity;
    let mut fit = fitted(Axis::Y, Model::Parabola);
    let mut path = Path::new();
    // The hand that throws it may be in view.
    if chance(rng, 0.4) {
        let arm = between(rng, 0.1, 0.25);
        let push = start * (1.0 / arm);
        path = moved(arm, start * (-arm / 2.0), Point::default(), |_, _| push);
        fit.between = Some((arm + 0.02, 9.0));
    }
    path.extend(moved(time, Point::default(), start, in_air(gravity, limit)));
    Practical {
        paths: vec![path],
        radius: between(rng, 0.015, 0.05),
        fit: chance(rng, 0.7).then_some(fit),
        axes: 0.0,
    }
}

/// A trolley let go on a ramp, with the axes along it or not.
pub fn ramp(rng: &mut Noise, degrees: (f64, f64)) -> Practical {
    let slope = between(rng, degrees.0, degrees.1).to_radians();
    let a = G * (slope.sin() - between(rng, 0.0, 0.3) * slope.sin());
    let down = Point::new(slope.cos(), -slope.sin());
    let time = (2.0 * between(rng, 0.8, 2.0) / a).sqrt();
    let along = chance(rng, 0.5);
    Practical {
        paths: vec![moved(
            time,
            Point::default(),
            Point::default(),
            move |_, _| down * a,
        )],
        radius: between(rng, 0.02, 0.1),
        fit: chance(rng, 0.7).then_some(fitted(Axis::X, Model::Parabola)),
        axes: if along { -slope } else { 0.0 },
    }
}

pub fn pendulum(rng: &mut Noise, gravity: f64) -> Practical {
    let length = between(rng, 0.2, 1.2);
    let start = between(rng, 4.0, 25.0).to_radians();
    let swings = between(rng, 1.5, 6.0);
    let fade = between(rng, 0.0, 0.03);
    let period = (length / gravity).sqrt() * std::f64::consts::TAU;
    let angles = moved(
        swings * period,
        Point::new(start, 0.0),
        Point::default(),
        |p, v| Point::new(-gravity / length * p.x.sin() - fade * v.x, 0.0),
    );
    let place = |p: &Point| Point::new(length * p.x.sin(), -length * p.x.cos());
    let model = pick(rng, &[Model::Sine, Model::DampedSine]);
    Practical {
        paths: vec![angles.iter().map(place).collect()],
        radius: between(rng, 0.01, 0.03),
        fit: chance(rng, 0.7).then_some(fitted(Axis::X, model)),
        axes: 0.0,
    }
}

pub fn spring(rng: &mut Noise, swings: (f64, f64)) -> Practical {
    let size = between(rng, 0.02, 0.12);
    let period = between(rng, 0.4, 1.3);
    let stiff = (std::f64::consts::TAU / period).powi(2);
    let fade = between(rng, 0.0, 0.05);
    let time = between(rng, swings.0, swings.1) * period;
    let up = pick(rng, &[-1.0, 1.0]);
    let path = moved(
        time,
        Point::new(0.0, up * size),
        Point::default(),
        |p, v| Point::new(0.0, -stiff * p.y - fade * v.y),
    );
    Practical {
        paths: vec![path],
        radius: between(rng, 0.01, 0.03),
        fit: (swings.0 >= 1.0 && chance(rng, 0.7)).then_some(fitted(Axis::Y, Model::Sine)),
        axes: 0.0,
    }
}

/// Two trolleys that meet half way through, and slow down a little by friction.
pub fn collision(rng: &mut Noise) -> Practical {
    let (u, meet) = (between(rng, 0.3, 1.2), between(rng, 0.6, 1.2));
    let (masses, bounce) = (between(rng, 0.4, 2.5), between(rng, 0.0, 1.0));
    let common = u / (1.0 + masses);
    let after = [
        common - bounce * u * masses / (1.0 + masses),
        common + bounce * u / (1.0 + masses),
    ];
    let friction = between(rng, 0.0, 0.05);
    let slow = move |_: Point, v: Point| {
        Point::new(
            if v.x.abs() < 0.01 {
                0.0
            } else {
                -friction * v.x.signum()
            },
            0.0,
        )
    };
    let path = |start: f64, before: f64, after: f64| {
        let still = Point::new(before, 0.0);
        let mut path = moved(meet, Point::new(start, 0.0), still, slow);
        let there = path[path.len() - 1];
        path.extend(moved(meet, there, Point::new(after, 0.0), slow));
        path
    };
    let fit = FitChoice {
        between: Some((0.0, meet - 0.03)),
        ..fitted(Axis::X, Model::Line)
    };
    Practical {
        paths: vec![path(0.0, u, after[0]), path(u * meet + 0.25, 0.0, after[1])],
        radius: between(rng, 0.02, 0.05),
        fit: chance(rng, 0.7).then_some(fit),
        axes: 0.0,
    }
}

/// A weight on a string over a pulley, going down at any fraction of `g`.
pub fn pulley(rng: &mut Noise) -> Practical {
    let a = G * between(rng, 0.03, 0.9);
    let time = (2.0 * between(rng, 0.5, 1.2) / a).sqrt();
    let path = moved(time, Point::default(), Point::default(), |_, _| {
        Point::new(0.0, -a)
    });
    Practical {
        paths: vec![path],
        radius: between(rng, 0.01, 0.04),
        fit: chance(rng, 0.7).then_some(fitted(Axis::Y, Model::Parabola)),
        axes: 0.0,
    }
}

/// The points that tracking would give, a metre rule as the scale, and what the
/// user chose. Frames in which the object is not in view are missed ones.
pub fn film(rng: &mut Noise, practical: &Practical, camera: Camera) -> Project {
    let all = practical.paths.iter().flatten();
    let (mut low, mut high) = (practical.paths[0][0], practical.paths[0][0]);
    for p in all {
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    let room = 2.0 * practical.radius;
    let fits = (WIDTH / (high.x - low.x + 2.0 * room)).min(HEIGHT / (high.y - low.y + 2.0 * room));
    let scale = (fits * between(rng, 0.6, 0.95)).min(1500.0);
    let middle = (low + high) * 0.5;
    let half_diagonal = WIDTH.hypot(HEIGHT) / 2.0;
    let seen = |p: Point| {
        let p = (p - middle).rotated(camera.tilt) * scale;
        let p = p * (1.0 + camera.bulge * (p.length() / half_diagonal).powi(2));
        Point::new(WIDTH / 2.0 + p.x, HEIGHT / 2.0 - p.y)
    };
    let turning = between(rng, 2.0, 15.0);
    let steps = practical.paths[0].len();
    let frames = ((steps as f64 * STEP * camera.filmed) as usize).max(1);
    let clip = Clip {
        name: "clip.mp4".into(),
        width: WIDTH as usize,
        height: HEIGHT as usize,
        frames: frames + 20,
        rate: camera.played,
    };
    let mut project = Project::new(clip);
    // The rule is not quite as far from the camera as the motion.
    let near = 1.0 + 0.015 * rng.gaussian().clamp(-2.0, 2.0);
    let end = |x: f64, rng: &mut Noise| {
        Point::new(x + 0.5 * rng.gaussian(), 700.0 + 0.5 * rng.gaussian())
    };
    project.calibration.scale = Some(Scale::Line {
        a: end(100.0, rng),
        b: end(100.0 + 0.5 * scale, rng),
        length: 0.5 * near,
    });
    project.calibration.angle = practical.axes;
    if camera.declared {
        project.filmed_at = Some(camera.filmed);
    }
    let shakes = wander(rng, frames, camera.shake);
    let stretch = camera.filmed / camera.played;
    // Everything in a picture was filmed at the same moment.
    let times: Vec<f64> = (0..frames)
        .map(|frame| (frame as f64 + 0.3 * rng.uniform()) / camera.filmed)
        .collect();
    for (k, path) in practical.paths.iter().enumerate() {
        project.objects.push(TrackedObject::new(format!("{k}")));
        let noise = between(rng, 0.03, 0.15);
        let stated = noise / between(rng, 1.0, 3.0);
        let slips = wander(rng, frames, 0.04);
        let clicks = [(); 2].map(|()| Point::new(rng.gaussian(), rng.gaussian()));
        let restart = if camera.again { frames / 2 } else { frames };
        for frame in 0..frames {
            let uneven = times[frame];
            let place = at(path, uneven).map(&seen);
            let inside = |p: &Point| (0.0..WIDTH).contains(&p.x) && (0.0..HEIGHT).contains(&p.y);
            let Some(place) = place.filter(inside) else {
                project.objects[k].missed.insert(frame);
                continue;
            };
            let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
            let place = place + shakes[frame];
            if camera.by_hand > 0 {
                if frame % camera.by_hand == 0 {
                    let place = place + error * (0.7 / noise);
                    let mark = Mark::by_hand(uneven * stretch, place, practical.radius * scale);
                    project.put(k, frame, mark);
                }
                continue;
            }
            let run = usize::from(frame >= restart);
            let first = project.objects[k].marks.is_empty() || frame == restart;
            let turn = Point::new(camera.off_centre, 0.0).rotated(turning * uneven);
            let mark = Mark {
                time: uneven * stretch,
                pixel: place + clicks[run] + turn + error + slips[frame],
                cov: if first {
                    Cov2::default()
                } else {
                    Cov2::round(stated)
                },
                radius: practical.radius * scale,
                run: Some(run as u32),
            };
            project.put(k, frame, mark);
        }
    }
    project.objects[0].fit = practical.fit.map(|fit| FitChoice {
        between: fit.between.map(|(a, b)| (a * stretch, b * stretch)),
        ..fit
    });
    project
}

/// Between the two nearest places.
fn at(path: &Path, time: f64) -> Option<Point> {
    let steps = time / STEP;
    let (k, part) = (steps as usize, steps.fract());
    let (a, b) = (*path.get(k)?, *path.get(k + 1)?);
    Some(a + (b - a) * part)
}

/// Errors that change little from one frame to the next.
fn wander(rng: &mut Noise, frames: usize, size: f64) -> Vec<Point> {
    const KEPT: f64 = 0.7;
    let fresh = size * (1.0_f64 - KEPT * KEPT).sqrt();
    let mut now = Point::default();
    let mut next = |_| {
        now = now * KEPT + Point::new(rng.gaussian(), rng.gaussian()) * fresh;
        now
    };
    (0..frames).map(&mut next).collect()
}
