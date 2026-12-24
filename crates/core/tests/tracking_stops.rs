//! Lab: what comes of carrying on after a miss, or stopping. Balls let go in front of a wall, with everything that makes them hard, one at
#![allow(dead_code)]
//! a time and together.
use std::f64::consts::PI;
use std::f64::consts::TAU;
use tracker_core::demo;
use tracker_core::follow::{FollowError, Follower, Step, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::{Noise, Pose};
use tracker_core::video::{Picture, Video};

#[derive(Clone, Copy, Default)]
struct Causes {
    slow_rate: bool,
    blur: bool,
    glow: bool,
    stretch: bool,
    packed: bool,
    small: bool,
    bounce: bool,
}

struct Fall {
    width: usize,
    height: usize,
    radius: f64,
    start: Point,
    /// Pixels per picture, per picture.
    gain: f64,
    /// Share of the time between pictures for which the shutter is open.
    shutter: f64,
    wall: f64,
    ball: f64,
    tint: f64,
    shine: f64,
    lines: f64,
    glow: f64,
    stretch: f64,
    coarse: f64,
    noise: f64,
    /// Pictures before it is let go.
    held: f64,
    /// How far it falls to a floor, and the share of its speed that it keeps there.
    floor: Option<(f64, f64)>,
}

fn fall(seed: u64, on: Causes) -> Fall {
    let mut random = Noise::new(seed);
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let radius = if on.small {
        within(4.5, 8.0)
    } else {
        within(14.0, 24.0)
    };
    let height = 1000;
    let rate = if on.slow_rate { 30.0 } else { 60.0 };
    let metre = within(650.0, 1000.0);
    let wall = within(110.0, 190.0);
    let dark = within(0.0, 1.0) < 0.6;
    let gain = 9.81 * metre / (rate * rate);
    Fall {
        width: 200,
        height,
        radius,
        start: Point::new(within(90.0, 110.0), 2.0 * radius + 10.0),
        gain,
        shutter: if on.blur {
            within(0.3, 0.6)
        } else {
            within(0.01, 0.05)
        },
        wall,
        ball: if dark {
            wall - within(50.0, 90.0)
        } else {
            (wall + within(45.0, 80.0)).min(245.0)
        },
        tint: within(-25.0, 25.0),
        shine: within(0.0, 40.0),
        lines: within(0.0, 15.0),
        glow: if on.glow { within(25.0, 60.0) } else { 0.0 },
        stretch: if on.stretch { within(0.15, 0.35) } else { 0.0 },
        coarse: if on.packed { within(14.0, 30.0) } else { 0.0 },
        noise: within(0.5, 2.5),
        held: within(1.0, 3.0),
        floor: on.bounce.then(|| {
            // It hits the floor at this many radii a picture.
            let speed = within(0.5, 3.2) * radius;
            (0.5 * speed * speed / gain, within(0.6, 0.9))
        }),
    }
}

impl Fall {
    fn at(&self, k: f64) -> Point {
        let mut t = (k - self.held).max(0.0);
        let Some((drop, keeps)) = self.floor else {
            return self.start + Point::new(0.0, 0.5 * self.gain * t * t);
        };
        let down = (2.0 * drop / self.gain).sqrt();
        if t < down {
            return self.start + Point::new(0.0, 0.5 * self.gain * t * t);
        }
        t -= down;
        let mut speed = keeps * self.gain * down;
        while t > 2.0 * speed / self.gain && speed > 0.05 {
            t -= 2.0 * speed / self.gain;
            speed *= keeps;
        }
        let up = if speed > 0.05 {
            speed * t - 0.5 * self.gain * t * t
        } else {
            0.0
        };
        self.start + Point::new(0.0, drop - up)
    }

    /// How far it goes, up and down, while the shutter is open.
    fn swept(&self, k: f64) -> f64 {
        let y = |n: i32| self.at(k + self.shutter * (0.05 * f64::from(n) - 0.5)).y;
        if self.floor.is_none() {
            return y(20) - y(0);
        }
        (0..20).map(|n| (y(n + 1) - y(n)).abs()).sum()
    }

    /// Longer along the fall towards both ends of the picture, as a wide lens draws it.
    fn long(&self, y: f64) -> f64 {
        let out = 2.0 * y / self.height as f64 - 1.0;
        1.0 + self.stretch * out * out
    }

    /// How much light of the lamp at the top reaches a place.
    fn lamp(&self, p: Point) -> f64 {
        let away = p.distance(self.start) / (5.0 * self.radius);
        self.glow * (-away * away).exp()
    }

    fn behind(&self, plane: usize, p: Point) -> f64 {
        let line = if (p.y / 47.0).fract() < 0.06 || (p.x / 61.0).fract() < 0.04 {
            self.lines
        } else {
            0.0
        };
        match plane {
            0 => {
                self.wall - line
                    + 6.0 * (p.x * 0.03).sin() * (p.y * 0.02).cos()
                    + 0.3 * self.lamp(p)
            }
            1 => 128.0 - 0.1 * self.lamp(p),
            _ => 128.0 + 0.3 * self.lamp(p),
        }
    }

    /// The ball's own colour at a place on it, in radii.
    fn on_ball(&self, plane: usize, own: Point, centre: Point) -> f64 {
        let lamp = self.lamp(centre) * (0.6 - 0.4 * own.y);
        match plane {
            0 => {
                let light =
                    self.shine * (-4.0 * own.distance(Point::new(-0.3, -0.35)).powi(2)).exp();
                self.ball + light - 18.0 * own.length().powi(2) + 0.6 * lamp
            }
            1 => 128.0 + self.tint - 0.2 * lamp,
            _ => 128.0 - 0.5 * self.tint + lamp,
        }
    }

    fn picture(&self, k: usize, seed: u64) -> Yuv {
        let mut random = Noise::new(seed * 1000 + k as u64);
        let when =
            |n: usize, of: usize| k as f64 + self.shutter * ((n as f64 + 0.5) / of as f64 - 0.5);
        let swept = self.swept(k as f64);
        let count = (swept / 0.7).ceil().max(1.0) as usize;
        let poses: Vec<Point> = (0..count).map(|n| self.at(when(n, count))).collect();
        let mut data = Vec::new();
        for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
            let (w, h) = (self.width / size, self.height / size);
            let mut values = Vec::with_capacity(w * h);
            for j in 0..h {
                for i in 0..w {
                    let p = Point::new(i as f64 + 0.5, j as f64 + 0.5) * size as f64;
                    let mut value = self.behind(plane, p);
                    let first = poses.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
                        - 1.5 * self.radius
                        - 3.0;
                    let last =
                        poses.iter().map(|p| p.y).fold(0.0, f64::max) + 1.5 * self.radius + 3.0;
                    if p.y > first && p.y < last {
                        let mut sum = 0.0;
                        for centre in &poses {
                            let long = self.long(centre.y);
                            let own = Point::new(
                                (p.x - centre.x) / self.radius,
                                (p.y - centre.y) / (self.radius * long),
                            );
                            let cover = ((1.0 - own.length()) * self.radius / size as f64 + 0.5)
                                .clamp(0.0, 1.0);
                            sum += value + cover * (self.on_ball(plane, own, *centre) - value);
                        }
                        value = sum / count as f64;
                    }
                    values.push(value + self.noise * random.gaussian());
                }
            }
            if self.coarse > 0.0 {
                pack(&mut values, w, h, self.coarse);
            }
            data.extend(values.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
        Yuv::new(self.width, self.height, data).unwrap()
    }
}

/// Round the waves in every block of 8 by 8, the finer ones more, as video files do.
fn pack(values: &mut [f64], w: usize, h: usize, step: f64) {
    let wave: Vec<[f64; 8]> = (0..8)
        .map(|u| {
            let scale = if u == 0 { (1.0f64 / 8.0).sqrt() } else { 0.5 };
            std::array::from_fn(|x| scale * ((2 * x + 1) as f64 * u as f64 * PI / 16.0).cos())
        })
        .collect();
    for top in (0..h / 8).map(|j| 8 * j) {
        for left in (0..w / 8).map(|i| 8 * i) {
            let mut block = [[0.0; 8]; 8];
            for (v, row) in block.iter_mut().enumerate() {
                for (u, cell) in row.iter_mut().enumerate() {
                    let mut sum = 0.0;
                    for y in 0..8 {
                        for x in 0..8 {
                            sum += values[(top + y) * w + left + x] * wave[u][x] * wave[v][y];
                        }
                    }
                    let q = step * (1.0 + 0.25 * (u + v) as f64);
                    *cell = (sum / q).round() * q;
                }
            }
            for y in 0..8 {
                for x in 0..8 {
                    let mut sum = 0.0;
                    for (v, row) in block.iter().enumerate() {
                        for (u, cell) in row.iter().enumerate() {
                            sum += cell * wave[u][x] * wave[v][y];
                        }
                    }
                    values[(top + y) * w + left + x] = sum;
                }
            }
        }
    }
}

thread_local!(static BOX: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

struct Paint {
    width: usize,
    height: usize,
    radius: f64,
    ball: f64,
    marking: f64,
    behind: f64,
    texture: f64,
    noise: f64,
    coloured: bool,
    /// Half its sides in radii if it is a box.
    half: Option<(f64, f64)>,
}

impl Paint {
    /// Cover and value at a place on the object, in pixels from its middle.
    fn object(&self, own: Point) -> (f64, f64) {
        let r = self.radius;
        let soft = |d: f64| (d + 0.5).clamp(0.0, 1.0);
        let cover = match self.half {
            Some((a, b)) => soft(a * r - own.x.abs()) * soft(b * r - own.y.abs()),
            None => soft(r - own.length()),
        };
        let spot = soft(0.25 * r - own.distance(Point::new(0.4 * r, 0.0)));
        let bar = soft(0.1 * r - own.y.abs()) * soft(-0.2 * r - own.x) * soft(0.65 * r + own.x);
        (
            cover,
            self.ball + (self.marking - self.ball) * spot.max(bar),
        )
    }

    fn picture(&self, poses: &[Pose], seed: u64) -> Yuv {
        let mut random = Noise::new(seed);
        let step = if self.coloured { 2 } else { 1 };
        let mut plane = Vec::with_capacity(self.width * self.height / step / step);
        for j in 0..self.height / step {
            for i in 0..self.width / step {
                let p = Point::new(i as f64 + 0.5, j as f64 + 0.5) * step as f64;
                let back = self.behind
                    + self.texture
                        * ((0.11 * p.x + 0.05 * p.y).sin() + (0.13 * p.y - 0.04 * p.x).sin())
                        / 1.5;
                let mut sum = 0.0;
                for pose in poses {
                    let own = p - pose.centre;
                    if own.length() < self.radius + 2.0 {
                        let (cover, value) = self.object(own.rotated(-pose.angle));
                        sum += back + cover * (value - back);
                    } else {
                        sum += back;
                    }
                }
                let v = sum / poses.len() as f64 + self.noise * random.gaussian();
                plane.push(v.round().clamp(0.0, 255.0) as u8);
            }
        }
        let mut data = if self.coloured {
            vec![128; self.width * self.height]
        } else {
            plane.clone()
        };
        if self.coloured {
            data.extend(plane);
        }
        data.resize(Yuv::byte_len(self.width, self.height), 128);
        Yuv::new(self.width, self.height, data).unwrap()
    }
}

fn one(
    kind: usize,
    marked: bool,
    large: bool,
    coloured: bool,
    seed: u64,
) -> Option<(Vec<Yuv>, Vec<Point>, f64)> {
    let mut random = Noise::new(seed);
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let radius = if large {
        within(30.0, 50.0)
    } else {
        within(6.0, 20.0)
    };
    let even = |v: f64| 2 * (0.5 * v * radius) as usize;
    let behind = within(70.0, 180.0);
    let step = within(35.0, 70.0) * if within(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
    let mark = within(25.0, 60.0) * if within(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
    let (ball, marking) = if coloured {
        (
            [behind, 128.0 + step, 128.0],
            [behind, 128.0 + step - step.signum() * mark.abs(), 128.0],
        )
    } else {
        (
            [behind + step, 128.0, 128.0],
            [behind + step + mark, 128.0, 128.0],
        )
    };
    let scene = Paint {
        width: even(12.0).max(160),
        height: even(9.0).max(120),
        radius,
        ball: if coloured { ball[1] } else { ball[0] },
        marking: match (marked, coloured) {
            (false, true) => ball[1],
            (false, false) => ball[0],
            (true, true) => marking[1],
            (true, false) => marking[0],
        },
        behind: if coloured { 128.0 } else { behind },
        texture: if coloured { 0.0 } else { within(0.0, 12.0) },
        noise: within(0.5, 3.0),
        coloured,
        half: if BOX.with(|b| b.get()) {
            Some((within(0.7, 0.85), within(0.35, 0.5)))
        } else {
            None
        },
    };
    let (speed, slope, spin, lean) = (
        within(0.1, 0.8),
        within(0.1, 0.6),
        within(-0.3, 0.3),
        within(0.3, 1.0),
    );
    let shutter = within(0.05, 0.5);
    let start = within(0.0, TAU);
    // In radii, and pictures.
    let place = |k: f64| -> (Point, f64) {
        match kind {
            0 => (
                Point::new(speed * k + 0.01 * k * k, 0.0).rotated(slope) + Point::new(2.0, 2.0),
                0.0,
            ),
            1 => (Point::new(6.0, 1.8 + 0.3 * speed * k + 0.03 * k * k), 0.0),
            2 => (
                Point::new(2.0 + 0.7 * speed * k, 6.0 - 0.7 * k + 0.04 * k * k),
                spin * k,
            ),
            3 => {
                let a = lean * (0.35 * k).cos();
                (Point::new(6.0 + 5.0 * a.sin(), 1.0 + 5.0 * a.cos()), -a)
            }
            4 => (Point::new(2.0 + speed * k, 6.0), speed * k),
            _ => {
                let t = (k - 4.0).max(0.0);
                (Point::new(6.0, 1.8 + 0.05 * t * t), 0.0)
            }
        }
    };
    let pose = |k: f64| {
        let (p, angle) = place(k);
        Pose {
            centre: p * radius,
            angle: start + angle,
        }
    };
    let picture = |k: usize| {
        let poses: Vec<Pose> = [-0.5, -0.17, 0.17, 0.5]
            .iter()
            .map(|l| pose(k as f64 + l * shutter))
            .collect();
        scene.picture(&poses, seed * 50 + k as u64)
    };
    let first = picture(0);
    let miss = Point::new(within(-0.06, 0.06), within(-0.06, 0.06)) * radius;
    let inside = |p: Point| {
        let edge = 1.3 * radius;
        p.x > edge
            && p.y > edge
            && p.x < scene.width as f64 - edge
            && p.y < scene.height as f64 - edge
    };
    let count = 1
        + (1..16)
            .take_while(|k| inside(pose(f64::from(*k)).centre))
            .count();
    let truths = (0..count)
        .map(|k| {
            let truth = pose(k as f64);
            truth.centre + miss.rotated(truth.angle - start)
        })
        .collect();
    let given = radius * within(0.85, 1.15);
    let pictures = std::iter::once(first)
        .chain((1..count).map(picture))
        .collect();
    Some((pictures, truths, given))
}

/// Everything that following from one picture gives, until it gives up. Prints it, and
/// gives the pictures in which a student might click next.
fn stretch(
    head: &str,
    from: usize,
    pictures: &[Yuv],
    truths: &[Point],
    radius: f64,
    (given, rate): (f64, f64),
    smear: &dyn Fn(usize) -> f64,
) -> Vec<usize> {
    let target = Target {
        at: truths[from],
        radius: Some(given),
    };
    let time = |k: usize| k as f64 / rate;
    let Ok((mut follower, _)) = Follower::start(&pictures[from], time(from), target, 0) else {
        println!("STRETCH|{head}|{from}|{radius:.2}|refused");
        return vec![from + 1];
    };
    let mut said = String::new();
    let (mut first, mut last) = (None, None);
    let mut lost = false;
    for k in from + 1..pictures.len() {
        match follower.step(pictures[k].clone(), time(k)) {
            Ok(mark) => {
                let off = mark.pixel.distance(truths[k]) / radius;
                said += &format!(
                    " {k}:{off:.3}:{:.3}:{:.2}:{:.1}:{:.1}",
                    2.0 * mark.cov.sigma_max() / radius,
                    smear(k) / radius,
                    mark.pixel.x,
                    mark.pixel.y
                );
                lost = false;
            }
            Err(why) => {
                said += &format!(" {k}:{}", format!("{why:?}").replace(' ', ""));
                first = first.or(Some(k));
                if !lost {
                    last = Some(k);
                }
                lost = true;
            }
        }
        if follower.gave_up() {
            break;
        }
    }
    println!(
        "STRETCH|{head}|{from}|{radius:.2}|{:.1},{:.1}|{}|{said}|{given:.2}",
        truths[from].x,
        truths[from].y,
        pictures.len()
    );
    first.into_iter().chain(last.filter(|_| lost)).collect()
}

fn all_stretches(
    head: &str,
    pictures: &[Yuv],
    truths: &[Point],
    radius: f64,
    how: (f64, f64),
    smear: &dyn Fn(usize) -> f64,
) {
    let mut todo = vec![0];
    let mut done = std::collections::BTreeSet::new();
    while let Some(from) = todo.pop() {
        if from < pictures.len() && done.insert(from) {
            todo.extend(stretch(head, from, pictures, truths, radius, how, smear));
        }
    }
}

fn is_new() -> bool {
    std::env::var("SEEDS").is_ok_and(|s| s != "old")
}

/// The ones looked at before, or new ones.
fn seeds() -> Vec<u64> {
    match std::env::var("SEEDS").as_deref() {
        Ok("new") => (900..1050).collect(),
        Ok("newer") => (1050..1200).collect(),
        _ => (500..580).chain(600..680).collect(),
    }
}

static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn falls(part: u64, big: bool, plain: bool) {
    let blur = Causes {
        blur: true,
        ..Causes::default()
    };
    let all = Causes {
        glow: true,
        stretch: true,
        packed: true,
        ..blur
    };
    let small = Causes { small: true, ..all };
    let slow = |c: Causes| Causes {
        slow_rate: true,
        ..c
    };
    let kinds = [
        ("all, small", small),
        ("all, small, 30", slow(small)),
        ("all, 30", slow(all)),
        ("blur, 30", slow(blur)),
        ("all", all),
        ("blur", blur),
        (
            "small and blur",
            Causes {
                small: true,
                ..blur
            },
        ),
        (
            "small and blur, 30",
            slow(Causes {
                small: true,
                ..blur
            }),
        ),
        (
            "bounce, small",
            Causes {
                bounce: true,
                ..small
            },
        ),
        (
            "bounce, small, 30",
            slow(Causes {
                bounce: true,
                ..small
            }),
        ),
        (
            "bounce",
            Causes {
                bounce: true,
                ..all
            },
        ),
        (
            "bounce, 30",
            slow(Causes {
                bounce: true,
                ..all
            }),
        ),
    ];

    for (name, causes) in &kinds {
        for seed in seeds()
            .into_iter()
            .filter(|n| n % 4 == part && (!TRACE.get().unwrap_or(&false) || [612, 619].contains(n)))
        {
            let scene = fall(seed, *causes);
            let rate = if causes.slow_rate { 30.0 } else { 60.0 };
            let pictures: Vec<Yuv> = (0..40)
                .take_while(|k| {
                    scene.at(f64::from(*k) + 0.5).y + 1.4 * scene.radius < scene.height as f64
                })
                .map(|k| scene.picture(k as usize, seed))
                .collect();
            // Every click by the same student, a little off in a new way each time.
            let truths: Vec<Point> = (0..pictures.len()).map(|k| scene.at(k as f64)).collect();
            let smear = |k: usize| scene.swept(k as f64);
            let head = format!("{name}|{seed}");
            let mut random = Noise::new(seed + 7);
            let misses: Vec<Point> = truths
                .iter()
                .map(|_| {
                    Point::new(random.uniform() - 0.5, random.uniform() - 0.5)
                        * (0.1 * scene.radius)
                })
                .collect();
            let given: Vec<f64> = (0..pictures.len())
                .map(|from| {
                    if plain {
                        f64::NAN
                    } else if big {
                        scene.radius + 0.5 * smear(from)
                    } else {
                        scene.radius * (0.85 + 0.3 * random.uniform())
                    }
                })
                .collect();
            for at_first in [true, false] {
                student(
                    &head,
                    &pictures,
                    &truths,
                    &misses,
                    &given,
                    (scene.radius, rate),
                    at_first,
                );
            }
        }
    }
}

/// Through the project, as the window does it: click, let it follow, click again where it
/// is missing (at the first miss, or after the last place found), mark by hand if refused.
fn student(
    head: &str,
    pictures: &[Yuv],
    truths: &[Point],
    misses: &[Point],
    given: &[f64],
    (radius, rate): (f64, f64),
    at_first: bool,
) {
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: 640,
        height: 480,
        frames: pictures.len(),
        rate,
    });
    project.objects.push(TrackedObject::new("Ball"));
    let end = pictures.len() - 1;
    let step = |frame, found| Step {
        frame,
        found,
        end,
        picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
    };
    let time = |k: usize| k as f64 / rate;
    let (mut from, mut clicks, mut refused, mut asks) = (0, 0, 0, 0);
    let mut clicked = std::collections::BTreeMap::new();
    while from < pictures.len() {
        clicks += 1;
        let at = truths[from] + misses[from];
        let plain = given[from].is_nan();
        let target = Target {
            at,
            radius: (!plain).then_some(given[from]),
        };
        let run = project.objects[0].next_run();
        let mut start = Follower::start(&pictures[from], time(from), target, run);
        // Asked, the student chooses the outline nearest to the ball, or draws one.
        if let Err(FollowError::Unclear(choices)) = &start {
            let unlike = |o: &tracker_core::track::Object| {
                o.centre.distance(truths[from]) + (o.radius - radius).abs()
            };
            let best = choices
                .iter()
                .min_by(|a, b| unlike(a).total_cmp(&unlike(b)))
                .filter(|o| unlike(o) < 0.5 * radius);
            asks += 1;
            if let Some(o) = best {
                let target = Target {
                    at: o.centre,
                    radius: Some(o.radius),
                };
                start = Follower::start(&pictures[from], time(from), target, run);
            }
        }
        let Ok((mut follower, mark)) = start else {
            refused += 1;
            project.put(0, from, Mark::by_hand(time(from), at, radius));
            from += 1;
            continue;
        };
        clicked.insert(run, from);
        project.record(0, &step(from, Ok(mark)));
        for k in from + 1..pictures.len() {
            let found = follower.step(pictures[k].clone(), time(k));
            if TRACE.get().is_some() {
                let off = found.as_ref().map(|m| {
                    (
                        m.pixel,
                        m.pixel.distance(truths[k] + misses[from]) / radius,
                        m.radius,
                        m.cov.sigma_max(),
                    )
                });
                println!(
                    "TRACE|{head}|{at_first}|from {from} r {radius:.2} given {:.2}|{k}|true {:.1} {:.1}|{off:?}",
                    given[from], truths[k].x, truths[k].y
                );
            }
            project.record(0, &step(k, found));
            if follower.gave_up() {
                break;
            }
        }
        let marks = &project.objects[0].marks;
        let last = *marks.keys().next_back().unwrap();
        from = if at_first {
            (from + 1..pictures.len()).find(|k| !marks.contains_key(k))
        } else {
            Some(last + 1)
        }
        .unwrap_or(pictures.len());
    }
    // Without a size it follows the ball's own middle.
    let reference = |from: usize| {
        if given[from].is_nan() {
            Point::default()
        } else {
            misses[from]
        }
    };
    let asked = project.to_check(0);
    let (mut found, mut wrong, mut unmarked, mut right_marked) = (0, 0, 0, 0);
    for (frame, mark) in &project.objects[0].marks {
        let Some(run) = mark.run.filter(|_| !mark.is_click()) else {
            continue;
        };
        found += 1;
        let off = mark
            .pixel
            .distance(truths[*frame] + reference(clicked[&run]))
            / radius;
        let is_asked = asked.contains(frame);
        if off > 0.5 {
            wrong += 1;
            unmarked += usize::from(!is_asked);
            println!(
                "WRONG|{head}|{at_first}|{frame}|{off:.2}|{:.1}|{:.1},{:.1}|asked {is_asked}",
                mark.radius, mark.pixel.x, mark.pixel.y
            );
        } else {
            right_marked += usize::from(is_asked);
        }
    }
    println!(
        "KEPT|{head}|{at_first}|{}|{clicks}|{refused}|{found}|{wrong}|{unmarked}|{right_marked}|{asks}",
        pictures.len()
    );
}

fn good(part: u64, box_shaped: bool, seeds: std::ops::Range<u64>) {
    BOX.with(|b| b.set(box_shaped));
    let kinds = [
        "sliding", "falling", "thrown", "swinging", "rolling", "released",
    ];
    for seed in seeds.filter(|n| n % 4 == part) {
        for (n, kind) in kinds.iter().enumerate() {
            for marked in [false, true] {
                for (large, coloured) in
                    [(false, false), (false, true), (true, false), (true, true)]
                {
                    let own = seed * 100 + n as u64 * 10 + u64::from(marked);
                    let Some((pictures, truths, given)) = one(n, marked, large, coloured, own)
                    else {
                        continue;
                    };
                    let look = if marked { "marked" } else { "plain" };
                    let size = if large { "large" } else { "small" };
                    let shape = if box_shaped { "box" } else { "ball" };
                    let head = format!("good {shape}-{kind} {look} {size} {coloured}|{seed}");
                    // The true size is not known here, but the one given is close.
                    let n = pictures.len();
                    let none = vec![Point::default(); n];
                    let sizes = vec![given; n];
                    student(
                        &head,
                        &pictures,
                        &truths,
                        &none,
                        &sizes,
                        (given, 30.0),
                        true,
                    );
                }
            }
        }
    }
}

#[allow(dead_code)]
fn sample() {
    let folder = std::env::temp_dir().join(format!("stops-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("demo.mp4");
    demo::write(&path).unwrap();
    let video = Video::open(&path).unwrap();
    let pictures: Vec<Yuv> = video
        .frames(0, Picture::Yuv)
        .unwrap()
        .map(|f| f.unwrap().into_yuv().unwrap())
        .collect();
    let mut random = Noise::new(if is_new() { 78 } else { 77 });
    for click in 0..40 {
        let away = Point::new(random.uniform() - 0.5, random.uniform() - 0.5) * 4.0;
        // The ball turns, so a click off its middle goes round with it.
        let truths: Vec<Point> = (0..pictures.len())
            .map(|k| {
                let t = demo::time(k);
                demo::pixel(t) + away.rotated(5.0 * t)
            })
            .collect();
        let given = 14.0 * (0.9 + 0.2 * random.uniform());
        let head = format!("good sample|{click}");
        let n = pictures.len();
        let none = vec![Point::default(); n];
        let sizes = vec![given; n];
        let how = (14.0, demo_rate());
        student(&head, &pictures, &truths, &none, &sizes, how, true);
    }
}

fn demo_rate() -> f64 {
    60.0
}

#[test]
fn lab() {
    std::thread::scope(|s| {
        for part in 0..4 {
            s.spawn(move || match std::env::var("WHICH").unwrap().as_str() {
                "falls" => falls(part, false, false),
                "big" => falls(part, true, false),
                "plain" => falls(part, false, true),
                "trace" => {
                    TRACE.get_or_init(|| true);
                    falls(part, true, false);
                }
                _ => {
                    let first = if is_new() { 12_000 } else { 11_000 };
                    good(part, true, first..first + 100);
                    good(part, false, first..first + 100);
                    if part == 0 {
                        sample();
                    }
                }
            });
        }
    });
}
