//! Lab: balls let go in front of a wall, with everything that makes them hard, one at
//! a time and together.
use std::f64::consts::PI;
use std::num::NonZeroUsize;
use tracker_core::fit::Model;
use tracker_core::follow::{Follower, Step, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Axis, Clip, FitChoice, Project, TrackedObject};
use tracker_core::synth::Noise;

#[derive(Clone, Copy, Default)]
struct Causes {
    slow_rate: bool,
    blur: bool,
    glow: bool,
    stretch: bool,
    packed: bool,
    small: bool,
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
    Fall {
        width: 200,
        height,
        radius,
        start: Point::new(within(90.0, 110.0), 2.0 * radius + 10.0),
        gain: 9.81 * metre / (rate * rate),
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
    }
}

impl Fall {
    fn at(&self, k: f64) -> Point {
        let t = (k - self.held).max(0.0);
        self.start + Point::new(0.0, 0.5 * self.gain * t * t)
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
        let swept =
            self.at(k as f64 + 0.5 * self.shutter).y - self.at(k as f64 - 0.5 * self.shutter).y;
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
                    let first = poses[0].y - 1.5 * self.radius - 3.0;
                    let last = poses[count - 1].y + 1.5 * self.radius + 3.0;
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

/// One student with one clip, clicking the ball again wherever it is lost.
fn student(scene: &Fall, seed: u64, name: &str, rate: f64) {
    let _ = NonZeroUsize::MIN;
    let pictures: Vec<Yuv> = (0..40)
        .take_while(|k| scene.at(f64::from(*k) + 0.5).y + 1.4 * scene.radius < scene.height as f64)
        .map(|k| scene.picture(k as usize, seed))
        .collect();
    let mut random = Noise::new(seed + 7);
    let mut hand =
        || Point::new(random.uniform() - 0.5, random.uniform() - 0.5) * (0.1 * scene.radius);
    let time = |k: usize| k as f64 / rate;
    let truth = |k: usize| scene.at(k as f64);
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: scene.width,
        height: scene.height,
        frames: pictures.len(),
        rate,
    });
    project.objects = vec![TrackedObject::new("Ball")];
    let mut misses = vec![Point::default(); pictures.len()];
    let (mut clicks, mut stops, mut refused) = (0, 0, 0);
    let mut from = 0;
    while from < pictures.len() {
        clicks += 1;
        let miss = hand();
        let run = project.objects[0].next_run();
        let target = Target {
            at: truth(from) + miss,
            radius: Some(scene.radius),
        };
        let end = pictures.len() - 1;
        let speed = truth(from + 1).y - truth(from).y;
        let mut lost = None;
        match Follower::start(&pictures[from], time(from), target, run) {
            Ok((mut follower, mark)) => {
                misses[from] = miss;
                project.record(
                    0,
                    &Step {
                        frame: from,
                        found: Ok(mark),
                        end,
                        picture: pictures[from].clone(),
                    },
                );
                for k in from + 1..pictures.len() {
                    let found = follower.step(pictures[k].clone(), time(k));
                    match &found {
                        Ok(mark) => {
                            misses[k] = miss;
                            let off = mark.pixel.distance(truth(k) + miss);
                            println!(
                                "PLACE|{name}|{seed}|{from}|{k}|{:.3}|{off:.2}|{:.2}|{:.3}|{}|{:.2}|{:.2}|{:.2}",
                                off / scene.radius,
                                2.0 * mark.cov.sigma_max(),
                                mark.radius / scene.radius,
                                lost.is_some(),
                                speed * scene.shutter / scene.radius,
                                speed / scene.radius,
                                scene.radius,
                            );
                        }
                        Err(why) => {
                            println!("MISS|{name}|{seed}|{from}|{k}|{why:?}");
                            lost = lost.or(Some(k));
                        }
                    }
                    project.record(
                        0,
                        &Step {
                            frame: k,
                            found,
                            end,
                            picture: pictures[k].clone(),
                        },
                    );
                    if follower.gave_up() {
                        break;
                    }
                }
                if lost.is_some() {
                    stops += 1;
                }
            }
            Err(why) => {
                println!("REFUSED|{name}|{seed}|{from}|{why}");
                refused += 1;
                lost = Some(from + 1);
            }
        }
        match lost {
            Some(k) => from = k,
            None => break,
        }
    }
    let object = &project.objects[0];
    for (k, mark) in &object.marks {
        let off = mark.pixel.distance(truth(*k) + misses[*k]);
        println!(
            "KEPT|{name}|{seed}|{k}|{:.3}|{off:.2}|{:.2}|{}",
            off / scene.radius,
            2.0 * mark.cov.sigma_max(),
            mark.is_click()
        );
    }
    for (k, mark) in &object.marks {
        let (x, y) = (mark.cov.sigma_x(), mark.cov.sigma_y());
        let (t, m) = (truth(*k), misses[*k]);
        println!(
            "ROW|{name},{seed},{k},{:.6},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{x:.4},{y:.4},{},{},{:.4},{:.4}",
            mark.time,
            t.x,
            t.y,
            m.x,
            m.y,
            mark.pixel.x,
            mark.pixel.y,
            mark.run.unwrap(),
            mark.is_click(),
            scene.radius,
            scene.at(*k as f64 + 0.5 * scene.shutter).y
                - scene.at(*k as f64 - 0.5 * scene.shutter).y
        );
    }
    let go = time(scene.held.ceil() as usize) - 1e-6;
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: Some((go, 1e9)),
    };
    let real = 9.81 / (scene.gain * rate * rate);
    let analysis = project.analyse(object).unwrap();
    let notes = analysis.notes.len();
    let fit = match analysis.fit_with_notes(choice) {
        Ok((fit, told)) => format!(
            "{:.3}|{:.3}|{:.2}|{}|{}",
            fit.parameters[2].value.abs() * real,
            2.0 * fit.parameters[2].sigma * real,
            fit.rms,
            told.len(),
            told.join(" ")
        ),
        Err(why) => format!("nan|nan|nan|0|{why}"),
    };
    println!(
        "RELEASE|{name},{seed},{:.6},{:.4},{:.6}",
        scene.held / rate,
        scene.gain * rate * rate,
        go
    );
    println!(
        "SCENE|{name}|{seed}|{clicks}|{}|{stops}|{refused}|{}|{}|{notes}|{fit}|{}",
        pictures.len(),
        object.marks.len(),
        object.missed.len(),
        analysis.notes.join(" ")
    );
}

#[test]
fn lab() {
    let part: usize = std::env::var("PART").unwrap().parse().unwrap();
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
    ];
    for (n, (name, causes)) in kinds.iter().enumerate() {
        if n % 4 == part {
            for seed in 200..260 {
                let scene = fall(seed, *causes);
                let rate = if causes.slow_rate { 30.0 } else { 60.0 };
                if std::panic::catch_unwind(|| student(&scene, seed, name, rate)).is_err() {
                    println!("CRASHED|{name}|{seed}");
                }
            }
        }
    }
}
