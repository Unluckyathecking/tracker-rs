//! A circle that holds more than the object: a block let go on a ramp, with the hand and
//! the ramp inside the circle too.

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{self, Noise, Pose};
use tracker_core::track::{Fix, Miss, Object, Tracker, lab};

/// A dark block on a ramp, held by a hand from above. Lengths are along the ramp from
/// the point followed, or down from it.
struct Scene {
    /// Everything shows only in colour.
    coloured: bool,
    radius: f64,
    slope: f64,
    /// Half the height of the block, and where its back, corner and front are. The
    /// front face is paler.
    half: f64,
    back: f64,
    corner: f64,
    front: f64,
    /// Grey of the wall, ramp, ramp edge, side, front face and hand.
    greys: [f64; 6],
    /// Fingers: place along the ramp and across it, and size.
    fingers: Vec<(f64, f64, f64)>,
    /// Pixels per picture, per picture.
    gain: f64,
    /// How fast the hand goes up, in pixels per picture.
    lift: f64,
    noise: f64,
}

fn scene(seed: u64, sizes: (f64, f64), whole: bool, coloured: bool) -> Scene {
    let mut random = Noise::new(seed);
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let radius = within(sizes.0, sizes.1);
    let half = radius * within(0.35, 0.6);
    let fingers = (0..4)
        .map(|k| {
            let along = -1.0 + 0.45 * f64::from(k) + within(-0.15, 0.15);
            (
                along * radius,
                -half - within(-0.05, 0.25) * radius,
                within(0.12, 0.28) * radius,
            )
        })
        .collect();
    let long = if whole { 0.5 } else { 1.0 };
    Scene {
        coloured,
        radius,
        slope: within(0.15, 0.6),
        half,
        back: -radius * long * within(1.1, 1.7),
        corner: radius * long * within(0.4, 0.9),
        front: radius * long * within(1.3, 1.9),
        greys: [
            within(150.0, 220.0),
            within(80.0, 130.0),
            within(140.0, 200.0),
            within(10.0, 40.0),
            within(45.0, 100.0),
            within(110.0, 170.0),
        ],
        fingers,
        gain: radius / 45.0 * within(0.5, 3.0),
        lift: radius / 45.0 * within(0.0, 1.0),
        noise: within(0.5, 3.0),
    }
}

impl Scene {
    fn size(&self) -> (usize, usize) {
        let even = |v: f64| 2 * (0.5 * v * self.radius) as usize;
        (even(7.0), even(5.0))
    }

    fn start(&self) -> Point {
        Point::new(2.2, 2.1) * self.radius
    }

    /// Whether the circle is still well inside the picture.
    fn in_view(&self, at: Point) -> bool {
        let (width, height) = self.size();
        at.x < width as f64 - 1.3 * self.radius && at.y < height as f64 - 1.3 * self.radius
    }

    fn moved(&self, k: f64) -> f64 {
        0.5 * self.gain * k * k
    }

    fn at(&self, k: f64) -> Point {
        self.start() + Point::new(self.moved(k), 0.0).rotated(self.slope)
    }

    fn grey(&self, p: Point, k: f64) -> f64 {
        let own = (p - self.start()).rotated(-self.slope);
        let [wall, ramp, edge, side, face, hand] = self.greys;
        let lift = self.lift * k;
        let touched = self.fingers.iter().any(|(x, y, r)| {
            let (dx, dy) = (own.x - x, own.y - (y - lift));
            // Long and thin, across the ramp.
            dx.abs() < *r && dy < r - dx * dx / r && dy > -4.0 * r
        });
        if touched {
            return hand;
        }
        let along = own.x - self.moved(k);
        if own.y.abs() < self.half && along > self.back && along < self.front {
            // The corner between the two faces is a little round.
            let t = ((along - self.corner) / (0.13 * self.radius) + 0.5).clamp(0.0, 1.0);
            return side + (face - side) * t;
        }
        if own.y < self.half {
            wall
        } else if own.y < self.half + 0.1 * self.radius {
            edge
        } else {
            let dots = own * (40.0 / self.radius);
            ramp + 8.0 * dots.x.sin() * dots.y.sin()
        }
    }

    fn picture(&self, k: usize, seed: u64) -> Yuv {
        let mut random = Noise::new(seed * 100 + k as u64);
        let (width, height) = self.size();
        // Colour has half the detail.
        let step = if self.coloured { 2 } else { 1 };
        let mut plane = Vec::with_capacity(width * height / (step * step));
        for j in 0..height / step {
            for i in 0..width / step {
                // Each part of the pixel at its own moment, as the shutter stays open.
                let parts = [
                    (0.25, 0.25, -0.15),
                    (0.75, 0.25, 0.05),
                    (0.25, 0.75, -0.05),
                    (0.75, 0.75, 0.15),
                ];
                let sum: f64 = parts
                    .iter()
                    .map(|(x, y, late)| {
                        let p = Point::new(i as f64 + x, j as f64 + y) * step as f64;
                        self.grey(p, if k == 0 { 0.0 } else { k as f64 + late })
                    })
                    .sum();
                let grey = sum / 4.0 + self.noise * random.gaussian();
                plane.push(grey.round().clamp(0.0, 255.0) as u8);
            }
        }
        let mut data = if self.coloured {
            vec![128; width * height]
        } else {
            plane.clone()
        };
        if self.coloured {
            data.extend(plane);
        }
        data.resize(Yuv::byte_len(width, height), 128);
        Yuv::new(width, height, data).unwrap()
    }
}

/// Follow the block until it nears the edge of the picture. Gives how far off the worst
/// place kept is, in radii, and whether it was followed to the end.
fn slide(scene: &Scene, seed: u64) -> (f64, bool) {
    let first = scene.picture(0, seed);
    let object = Object::sized(&first, scene.at(0.0), scene.radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    let mut kept = Vec::new();
    for k in (1..16).take_while(|k| scene.in_view(scene.at(f64::from(*k)))) {
        let time = f64::from(k) / 30.0;
        let found = tracker.step(scene.picture(k as usize, seed), time);
        if let Err(Miss::Apart { back }) = found {
            kept.truncate(kept.len() - back);
        }
        if let Ok(fix) = &found {
            println!(
                "BLOCK|{seed}|{k}|{:.3}|{:.1}|{}",
                fix.centre.distance(scene.at(f64::from(k))) / scene.radius,
                scene.radius,
                lab::told()
            );
        }
        let off = |fix: Fix| fix.centre.distance(scene.at(f64::from(k))) / scene.radius;
        kept.push(found.ok().map(off));
    }
    let to_the_end = kept.iter().all(Option::is_some) && tracker.misses() == 0;
    (kept.into_iter().flatten().fold(0.0, f64::max), to_the_end)
}

const SMALL: (f64, f64) = (8.0, 20.0);
const LARGE: (f64, f64) = (30.0, 45.0);

/// The hand and the ramp match so well that the circle would stay with them, and slide
/// off the block little by little.
#[test]
fn a_block_that_leaves_the_circle_is_never_followed_wrongly() {
    for (sizes, coloured) in [(SMALL, false), (SMALL, true), (LARGE, false)] {
        for seed in 0..12 {
            let (worst, _) = slide(&scene(seed, sizes, false, coloured), seed);
            let name = format!("sizes {sizes:?}, coloured {coloured}, seed {seed}");
            assert!(worst < 0.25, "{name}: {worst:.2} radii off");
        }
    }
}

/// With the whole block inside, it says more than what is around it.
#[test]
fn a_block_that_fits_in_the_circle_is_followed_out_of_the_hand() {
    for coloured in [false, true] {
        let followed = (0..12)
            .map(|seed| slide(&scene(seed, (20.0, 30.0), true, coloured), seed))
            .inspect(|(worst, _)| assert!(*worst < 0.25, "{worst:.2} radii off"))
            .filter(|(_, to_the_end)| *to_the_end)
            .count();
        assert!(followed >= 10, "coloured {coloured}: {followed} of 12");
    }
}

/// Said as soon as the size is chosen, which saves the student a run that stops.
#[test]
fn a_circle_round_part_of_a_block_is_known_before_following() {
    let cut = |seed: u64, whole: bool| {
        let scene = scene(seed, LARGE, whole, false);
        let first = scene.picture(0, seed);
        Object::sized(&first, scene.at(0.0), scene.radius).is_cut(&first)
    };
    assert!((0..40).all(|seed| !cut(seed, true)));
    let known = (0..40).filter(|seed| cut(*seed, false)).count();
    assert!(known >= 30, "{known} of 40");
}

#[test]
fn a_ball_that_fills_its_circle_is_not_cut() {
    for (radius, marking) in [(8.0, 200.0), (14.0, 60.0), (40.0, 200.0), (40.0, 60.0)] {
        let ball = synth::Scene {
            radius,
            marking: [marking, 128.0, 128.0],
            noise: 2.0,
            ..synth::Scene::default()
        };
        let centre = Point::new(300.0, 200.0);
        let image = ball.render(Pose { centre, angle: 0.4 }, 1);
        for size in [0.85, 1.0, 1.15] {
            let object = Object::sized(&image, centre, size * radius);
            assert!(!object.is_cut(&image), "radius {radius}, size {size}");
        }
    }
}

#[test]
fn lab() {
    let from: u64 = std::env::var("FROM").unwrap().parse().unwrap();
    for whole in [false, true] {
        for (name, sizes) in [("small", (6.0, 20.0)), ("large", (30.0, 60.0))] {
            for coloured in [false, true] {
                let mut t = [0; 4];
                let (mut over1, mut over2, mut cut, mut worst) = (0, 0, 0, 0.0f64);
                for seed in from..from + 60 {
                    let s = scene(seed, sizes, whole, coloured);
                    let Ok((off, end)) = std::panic::catch_unwind(|| slide(&s, seed)) else {
                        t[3] += 1;
                        continue;
                    };
                    t[if off > 0.5 { 2 } else { usize::from(!end) }] += 1;
                    println!("RUN block {whole} {name} {coloured} {seed} {off:.3} {end}");
                    let first = s.picture(0, seed);
                    cut += usize::from(Object::sized(&first, s.at(0.0), s.radius).is_cut(&first));
                    over1 += usize::from(off > 0.1);
                    over2 += usize::from(off > 0.2);
                    worst = worst.max(off);
                }
                println!(
                    "LAB block whole {whole} {name} coloured {coloured}: {} followed, {} asked, {} wrong, {} crashed, over .1 {over1}, over .2 {over2}, worst {worst:.2}, warned {cut}",
                    t[0], t[1], t[2], t[3]
                );
            }
        }
    }
}

#[test]
fn a_time() {
    for radius in [8.0, 15.0, 30.0, 60.0, 120.0] {
        let (mut spent, mut count) = (vec![], 0);
        for seed in 0..12 {
            let s = scene(seed, (radius, radius), true, false);
            let first = s.picture(0, seed);
            let object = Object::sized(&first, s.at(0.0), s.radius);
            let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
            for k in (1..12).take_while(|k| s.in_view(s.at(f64::from(*k)))) {
                let picture = s.picture(k as usize, seed);
                let t = std::time::Instant::now();
                let _ = std::hint::black_box(tracker.step(picture, f64::from(k) / 30.0));
                spent.push(1000.0 * t.elapsed().as_secs_f64());
                count += 1;
            }
        }
        spent.sort_by(f64::total_cmp);
        println!(
            "LAB time radius {radius}: median {:.2} ms, 95 % {:.2} ms, of {count} pictures",
            spent[count / 2],
            spent[95 * count / 100]
        );
    }
}
