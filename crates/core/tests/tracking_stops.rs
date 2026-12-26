//! Lab: what comes of carrying on after a miss, or stopping. Balls let go in front of a wall, with everything that makes them hard, one at
#![allow(dead_code, unused_imports, unused_mut)]
//! a time and together.
thread_local!(static ARM: std::cell::Cell<&'static str> = const { std::cell::Cell::new("today") });
pub fn arm() -> &'static str {
    ARM.with(|a| a.get())
}
#[macro_export]
macro_rules! say { ($($a:tt)*) => { println!("{}@{}", $crate::arm(), format!($($a)*)) } }
mod answer;
mod settle;
use answer::{Ball, answer};
use std::f64::consts::PI;
use std::f64::consts::TAU;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::follow::{Circle, Follower, Step, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::{Noise, Pose};
use tracker_core::track::Object;
use tracker_core::video::{Picture, Video};

#[derive(Clone, Copy, Default)]
struct Causes {
    slow_rate: bool,
    blur: bool,
    glow: bool,
    stretch: bool,
    packed: bool,
    small: bool,
    /// Between these sizes, whatever `small` says.
    between: Option<(f64, f64)>,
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
    let (least, most) = match on.between {
        Some(sizes) => sizes,
        None if on.small => (4.5, 8.0),
        None => (14.0, 24.0),
    };
    let radius = within(least, most);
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
        let first =
            poses.iter().map(|p| p.y).fold(f64::INFINITY, f64::min) - 1.5 * self.radius - 3.0;
        let last = poses.iter().map(|p| p.y).fold(0.0, f64::max) + 1.5 * self.radius + 3.0;
        let mut data = Vec::new();
        for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
            let (w, h) = (self.width / size, self.height / size);
            let mut values = Vec::with_capacity(w * h);
            for j in 0..h {
                for i in 0..w {
                    let p = Point::new(i as f64 + 0.5, j as f64 + 0.5) * size as f64;
                    let mut value = self.behind(plane, p);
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
            let mut half = [[0.0; 8]; 8];
            for (y, row) in half.iter_mut().enumerate() {
                for (u, cell) in row.iter_mut().enumerate() {
                    *cell = (0..8)
                        .map(|x| values[(top + y) * w + left + x] * wave[u][x])
                        .sum();
                }
            }
            for (v, row) in block.iter_mut().enumerate() {
                for (u, cell) in row.iter_mut().enumerate() {
                    let sum: f64 = (0..8).map(|y| half[y][u] * wave[v][y]).sum();
                    let q = step * (1.0 + 0.25 * (u + v) as f64);
                    *cell = (sum / q).round() * q;
                }
            }
            let mut half = [[0.0; 8]; 8];
            for (v, row) in half.iter_mut().enumerate() {
                for (x, cell) in row.iter_mut().enumerate() {
                    *cell = (0..8).map(|u| block[v][u] * wave[u][x]).sum();
                }
            }
            for y in 0..8 {
                for x in 0..8 {
                    values[(top + y) * w + left + x] =
                        (0..8).map(|v| half[v][x] * wave[v][y]).sum();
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

/// The ones looked at before, or new ones.
fn seeds() -> Vec<u64> {
    match std::env::var("SEEDS").as_deref() {
        Ok("all") => (500..580).chain(600..700).chain(1200..1350).collect(),
        Ok("new") => (680..700).chain(1200..1350).collect(),
        // For the one last count only. Nobody has looked at these.
        Ok("final") => panic!("closed"),
        _ => (500..580).chain(600..680).collect(),
    }
}

static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn falls(part: u64, big: bool) {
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
    let kinds = vec![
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
    ];
    let sized = |name: &str, between| {
        let sized = |c: Causes| Causes {
            between: Some(between),
            ..c
        };
        [
            (format!("{name}, all, 30"), slow(sized(all))),
            (format!("{name}, blur, 30"), slow(sized(blur))),
            (format!("{name}, all"), sized(all)),
            (format!("{name}, blur"), sized(blur)),
        ]
    };
    let kinds: Vec<(String, Causes)> = if std::env::var("SIZES").is_ok() {
        [
            (8.0, 9.5),
            (9.5, 11.0),
            (11.0, 12.5),
            (12.5, 14.0),
            (14.0, 16.0),
            (16.0, 20.0),
        ]
        .into_iter()
        .flat_map(|(from, to)| sized(&format!("step {from}"), (from, to)))
        .collect()
    } else {
        // And some around the smallest size that is settled.
        let kinds = kinds.into_iter().map(|(name, on)| (name.to_owned(), on));
        kinds.chain(sized("near", (12.6, 15.4))).collect()
    };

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
                    if big {
                        scene.radius + 0.5 * smear(from)
                    } else {
                        scene.radius * (0.85 + 0.3 * random.uniform())
                    }
                })
                .collect();
            let _ = (big, &given);
            let truth = (scene.gain * rate * rate, scene.held.ceil() / rate);
            student(
                &head,
                &pictures,
                &truths,
                &misses,
                &(0..pictures.len()).map(smear).collect::<Vec<_>>(),
                scene.radius,
                rate,
                Some(truth),
            );
        }
    }
}

fn is_new() -> bool {
    std::env::var("SEEDS").is_ok_and(|s| s != "old")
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
                    student(
                        &head,
                        &pictures,
                        &truths,
                        &none,
                        &vec![0.0; n],
                        given,
                        30.0,
                        None,
                    );
                }
            }
        }
    }
}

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
        let _ = random.uniform();
        let head = format!("good sample|{click}");
        let n = pictures.len();
        let none = vec![Point::default(); n];
        student(
            &head,
            &pictures,
            &truths,
            &none,
            &vec![0.0; n],
            14.0,
            demo_rate(),
            None,
        );
    }
}

fn demo_rate() -> f64 {
    60.0
}

/// Still pictures with something behind the ball that can pull a circle over.
#[test]
fn still_pictures() {
    // In one job only, or they would be counted twice.
    if std::env::var("SEEDS").is_ok() {
        settle::stills();
    }
}

/// The same clips with and without settling, in a job each.
#[test]
fn passing_clips() {
    {
        std::thread::scope(|s| {
            for part in 0..4 {
                s.spawn(move || settle::passing::clips(part));
            }
        });
    }
}

/// Click, and answer what the program shows or asks. Click again after the last place found if
/// it gives up. As in the window, a click that led nowhere is taken back.
#[allow(clippy::too_many_arguments)]
fn student(
    head: &str,
    pictures: &[Yuv],
    truths: &[Point],
    misses: &[Point],
    smears: &[f64],
    radius: f64,
    rate: f64,
    fall: Option<(f64, f64)>,
) {
    let arms = std::env::var("ARMS").unwrap();
    for arm in arms.split(',') {
        if arm == "step"
            && (head.contains("small") || head.starts_with("near") || head.starts_with("pass"))
        {
            continue;
        }
        ARM.with(|a| {
            a.set(match arm {
                "today" => "today",
                "rim" => "rim",
                "step" => "step",
                _ => panic!(),
            })
        });
        one_student(head, pictures, truths, misses, smears, radius, rate, fall);
    }
}
#[allow(clippy::too_many_arguments)]
fn one_student(
    head: &str,
    pictures: &[Yuv],
    truths: &[Point],
    misses: &[Point],
    smears: &[f64],
    radius: f64,
    rate: f64,
    fall: Option<(f64, f64)>,
) {
    let time = |k: usize| k as f64 / rate;
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: pictures[0].width,
        height: pictures[0].height,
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
    let (mut from, mut clicks, mut refused) = (0, 0, 0);
    let mut eye = Noise::new(head.len() as u64 * 6101 + (truths[0].x * 1e6) as u64 + 1);
    while from < pictures.len() {
        clicks += 1;
        let ball = Ball {
            middle: truths[from],
            radius,
            smear: smears[from],
        };
        let said = answer(&pictures[from], truths[from] + misses[from], ball, &mut eye);
        let (centre, size) = settle::shape(said.circle);
        say!(
            "ASK|{head}|{from}|{}|{}|{:.3}|{:.3}|{:.3}",
            said.found,
            said.said,
            centre.distance(truths[from]) / radius,
            size / radius,
            smears[from] / radius
        );
        let yes = std::time::Instant::now();
        let circle = settle::after_the_yes(&pictures[from], said.circle, ball, &|told| {
            say!("SETTLE|{head}|{from}|{}|{told}", said.said);
        });
        let settling = yes.elapsed().as_micros();
        let centre = settle::shape(circle).0;
        let run = project.objects[0].next_run();
        let before = project.objects[0].clone();
        let started = Follower::start_on(&pictures[from], time(from), circle, run);
        let Ok((mut follower, mark)) = started else {
            // Not even a circle drawn there can be followed, so it is marked by hand.
            refused += 1;
            project.put(0, from, Mark::by_hand(time(from), centre, radius));
            from += 1;
            continue;
        };
        project.record(0, &step(from, Ok(mark)));
        let off = |p: Point, k: usize| p.distance(truths[k]) / radius;
        let mut line = format!(
            "RUN|{head}|{from}|{radius:.2}|{:.2}|{:.2},{:.2}|{:.2}|",
            mark.radius,
            mark.pixel.x,
            mark.pixel.y,
            off(mark.pixel, from)
        );
        let mut last = from;
        for (k, picture) in pictures.iter().enumerate().skip(from + 1) {
            let found = follower.step(picture.clone(), time(k));
            if k == from + 1 {
                let spent = yes.elapsed().as_micros();
                say!("SPENT|{head}|{from}|{settling}|{spent}");
            }
            match &found {
                Ok(m) => {
                    last = k;
                    line += &format!(
                        "{k}:{:.2}:{:.2}:{:.2}:{:.2}:{:.3} ",
                        off(m.pixel, k),
                        m.pixel.x,
                        m.pixel.y,
                        m.radius,
                        m.cov.sigma_max()
                    );
                }
                Err(why) => line += &format!("{k}:{why:?} "),
            }
            project.record(0, &step(k, found));
            if follower.gave_up() {
                break;
            }
        }
        say!("{line}");
        if follower.led_nowhere() {
            project.objects[0] = before;
            say!("BACK|{head}|{from}");
        }
        // From the picture after the last place found, the student carries on by hand. A click
        // that led nowhere is taken back, so then that is the clicked picture itself.
        let by_hand: Option<f64> = std::env::var("HAND").ok().and_then(|h| h.parse().ok());
        if let (true, Some(scatter)) = (last + 1 < pictures.len(), by_hand) {
            let next = if last == from { from } else { last + 1 };
            let mut hand = Noise::new(head.len() as u64 * 7919 + (truths[0].x * 1e6) as u64);
            for (k, truth) in truths.iter().enumerate().take(pictures.len()).skip(next) {
                let off = Point::new(hand.gaussian(), hand.gaussian()) * scatter;
                project.put(0, k, Mark::by_hand(time(k), *truth + off, radius));
            }
            say!("HAND|{head}|{next}|{}", pictures.len());
            break;
        }
        from = if follower.gave_up() {
            last + 1
        } else {
            pictures.len()
        };
    }
    say!("CLICKS|{head}|{}|{clicks}|{refused}", pictures.len());
    if let (Some((gain, released)), Ok(folder)) = (fall, std::env::var("LAB_OUT")) {
        let truths: Vec<[f64; 2]> = truths.iter().map(|p| [p.x, p.y]).collect();
        let all = serde_json::json!({"head": head, "gain": gain, "released": released, "radius": radius,
            "rate": rate, "truths": truths, "smears": smears, "clicks": clicks,
            "project": serde_json::to_value(&project).unwrap()});
        let name = head.replace([' ', ',', '|'], "_");
        std::fs::write(format!("{folder}/{}_{name}.json", arm()), all.to_string()).unwrap();
    }
    if let Some((gain, released)) = fall {
        // As the button does it, and then with only the fall itself in use.
        curve(head, "all", &project, None, gain);
        curve(head, "fall", &project, Some((released, 1e9)), gain);
    } else {
        say!("CHECK|{head}|all|{:?}", project.to_check(0));
    }
}

/// The acceleration that a parabola gives, in pixels, and the true one. Up is positive.
fn curve(head: &str, which: &str, project: &Project, between: Option<(f64, f64)>, gain: f64) {
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between,
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    say!("CHECK|{head}|{which}|{:?}", project.to_check(0));
    say!("WITHOUT|{head}|{which}|{}", without_lone(project, choice));
    match analysis.fit_with_notes(choice) {
        Ok((fit, notes)) => say!(
            "CURVE|{head}|{which}|{:.4}|{:?}|{:?}|{notes:?}",
            -gain,
            fit.parameters
                .iter()
                .map(|p| (p.value, 1.96 * p.sigma))
                .collect::<Vec<_>>(),
            fit.doubts
        ),
        Err(why) => say!("CURVE|{head}|{which}|{:.4}|{why:?}", -gain),
    }
}

/// If there is a curve without the places that stand alone between those times but not in the
/// clip. Before lone places counted, those said nothing.
fn without_lone(project: &Project, choice: FitChoice) -> bool {
    let mut left = project.clone();
    // Taking the first place away must not move the times.
    left.time_origin = Some(0.0);
    let object = &mut left.objects[0];
    let inside = |m: &Mark| {
        choice
            .between
            .is_none_or(|(a, b)| (a..=b).contains(&m.time))
    };
    let all: Vec<Mark> = object.marks.values().copied().collect();
    object.marks.retain(|_, m| {
        let same = |other: &&Mark| m.run.is_some() && other.run == m.run;
        let here = all.iter().filter(same).filter(|m| inside(m)).count();
        !(inside(m) && here == 1 && all.iter().filter(same).count() > 1)
    });
    let analysis = left.analyse(&left.objects[0]);
    analysis.is_ok_and(|a| a.fit(choice).is_ok())
}

#[test]
fn lab() {
    std::thread::scope(|s| {
        for part in 0..4 {
            s.spawn(move || {
                if std::env::var("WHICH").unwrap() == "plain" {
                    return falls(part, false);
                }
                let first = if is_new() { 12_000 } else { 11_000 };
                good(part, true, first..first + 100);
                good(part, false, first..first + 100);
                if part == 0 {
                    sample();
                }
            });
        }
    });
}
