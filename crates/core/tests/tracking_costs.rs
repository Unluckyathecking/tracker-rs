//! Lab: balls of all kinds, to see what the check costs.
use std::f64::consts::TAU;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose};
use tracker_core::track::{Miss, Object, Tracker, lab};

const KINDS: [&str; 6] = [
    "sliding", "falling", "thrown", "swinging", "rolling", "released",
];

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

#[test]
fn lab() {
    let which = std::env::var("LAB").unwrap();
    let (large, coloured) = (which.contains("large"), which.contains("colour"));
    let from: u64 = std::env::var("FROM").unwrap().parse().unwrap();
    for shape in ["ball", "box"] {
        BOX.with(|b| b.set(shape == "box"));
        for (n, kind) in KINDS.iter().enumerate() {
            for marked in [false, true] {
                let look = if marked { "marked" } else { "plain" };
                let mut t = [0; 4];
                let (mut over1, mut over2, mut cut, mut worst) = (0, 0, 0, 0.0f64);
                for seed in from..from + 25 {
                    let run = std::panic::catch_unwind(|| {
                        one(
                            n,
                            marked,
                            large,
                            coloured,
                            seed * 100 + n as u64 * 10 + u64::from(marked),
                        )
                    });
                    let Ok((off, end, warned)) = run else {
                        t[3] += 1;
                        continue;
                    };
                    t[if off > 0.5 { 2 } else { usize::from(!end) }] += 1;
                    println!("RUN {shape} {kind} {look} {which} {seed} {off:.3} {end} {warned}");
                    over1 += usize::from(off > 0.1);
                    over2 += usize::from(off > 0.2);
                    cut += usize::from(warned);
                    worst = worst.max(off);
                }
                println!(
                    "LAB {shape} {kind} {look} {which}: {} followed, {} asked, {} wrong, {} crashed, over .1 {over1}, over .2 {over2}, worst {worst:.2}, warned {cut}",
                    t[0], t[1], t[2], t[3]
                );
            }
        }
    }
}

fn one(kind: usize, marked: bool, large: bool, coloured: bool, seed: u64) -> (f64, bool, bool) {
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
    let object = Object::sized(&first, pose(0.0).centre + miss, radius * within(0.85, 1.15));
    let warned = object.is_cut(&first);
    let Some(mut tracker) = Tracker::new(&first, object, 0.0) else {
        return (0.0, false, warned);
    };
    let mut kept = Vec::new();
    let inside = |p: Point| {
        let edge = 1.3 * radius;
        p.x > edge
            && p.y > edge
            && p.x < scene.width as f64 - edge
            && p.y < scene.height as f64 - edge
    };
    for k in (1..16).take_while(|k| inside(pose(f64::from(*k)).centre)) {
        let truth = pose(f64::from(k));
        let truth = truth.centre + miss.rotated(truth.angle - start);
        let found = tracker.step(picture(k as usize), f64::from(k) / 30.0);
        if let Err(Miss::Apart { back }) = found {
            kept.truncate(kept.len() - back);
        }
        if let Ok(fix) = &found {
            println!(
                "GOOD|{}|{kind}|{marked}|{large}|{coloured}|{seed}|{k}|{:.3}|{radius:.1}|{}",
                BOX.with(|b| b.get()),
                fix.centre.distance(truth) / radius,
                lab::told()
            );
        }
        kept.push(found.ok().map(|fix| fix.centre.distance(truth) / radius));
    }
    let end = kept.iter().all(Option::is_some) && tracker.misses() == 0;
    (kept.into_iter().flatten().fold(0.0, f64::max), end, warned)
}
