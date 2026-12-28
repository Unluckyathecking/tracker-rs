//! How far off the places of a round object followed by its brightness are, and whether their ±
//! says so.

use tracker_core::fit::{Datum, Model, fit};
use tracker_core::follow::{Circle, Follower};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::track::{Fix, Object, Tracker};

const PICTURES: usize = 24;

fn plain(radius: f64, noise: f64) -> Scene {
    Scene {
        width: 320,
        height: 240,
        radius,
        ball: [180.0, 128.0, 128.0],
        marking: [180.0, 128.0, 128.0],
        background: [100.0, 128.0, 128.0],
        texture: 0.0,
        noise,
        ..Scene::default()
    }
}

/// Round part of a circle, `speed` pixels from picture to picture.
fn bend(speed: f64, picture: f64) -> Point {
    const ACROSS: f64 = 60.0;
    let turn = speed * picture / ACROSS - 0.8;
    Point::new(160.3, 115.6) + Point::new(ACROSS, 0.0).rotated(turn) - Point::new(ACROSS, 0.0)
}

/// With the shutter open for half of the time.
fn picture(scene: &Scene, at: impl Fn(f64) -> Pose, k: usize, seed: u64) -> Yuv {
    let poses = [-0.25, -0.15, -0.05, 0.05, 0.15, 0.25].map(|part| at(k as f64 + part));
    scene.render_blurred(&poses, seed * 1000 + k as u64)
}

/// Every place, less where the followed point really was.
fn follow(pictures: &[Yuv], start: Object, truth: impl Fn(f64) -> Point) -> Vec<Fix> {
    let mut tracker = Tracker::new(&pictures[0], start, 0.0).unwrap();
    (1..pictures.len())
        .map(|k| {
            let fix = tracker.step(pictures[k].clone(), k as f64).unwrap();
            Fix {
                centre: fix.centre - truth(k as f64),
                ..fix
            }
        })
        .collect()
}

fn mean(points: impl ExactSizeIterator<Item = Point>) -> Point {
    let share = 1.0 / points.len() as f64;
    points.fold(Point::default(), |sum, p| sum + p) * share
}

fn object(centre: Point, radius: f64) -> Object {
    Object {
        centre,
        radius,
        plane: 0,
    }
}

/// The streak of a moving ball turns with its path, and a plain ball shows no other turn. A
/// point beside its middle must not go round for that.
#[test]
fn a_click_off_the_middle_stays_as_far_off() {
    for radius in [10.0, 14.0, 30.0, 45.0] {
        let scene = plain(radius, 2.0);
        let at = |k: f64| Pose {
            centre: bend(4.0, k),
            angle: 0.0,
        };
        let pictures: Vec<Yuv> = (0..PICTURES).map(|k| picture(&scene, at, k, 1)).collect();
        let off = Point::new(0.08, -0.06) * radius;
        let start = object(at(0.0).centre + off, radius);
        let fixes = follow(&pictures, start, |k| at(k).centre + off);
        let worst = fixes.iter().map(|f| f.centre.length()).fold(0.0, f64::max);
        println!("{radius}: {worst:.3} px");
        assert!(worst < 0.25, "{radius}: {worst:.2} px");
    }
}

/// The outline of such a ball is as clean as that of a plain one, but the spot shows how it
/// turns, and the clicked point turns with it.
#[test]
fn a_point_on_a_spotted_ball_turns_with_it() {
    for radius in [14.0, 20.0, 40.0] {
        let scene = plain(radius, 1.0);
        let at = |k: f64| Pose {
            centre: Point::new(120.3, 110.8) + Point::new(1.7, 0.4) * k,
            angle: 0.2 * k,
        };
        let spotted = |k: usize| {
            let pose = at(k as f64);
            let mut data = scene.render(pose, 2000 + k as u64).data;
            let spot = pose.centre + Point::new(0.4 * radius, 0.0).rotated(pose.angle);
            for (i, value) in data[..scene.width * scene.height].iter_mut().enumerate() {
                let pixel = Point::new(
                    (i % scene.width) as f64 + 0.5,
                    (i / scene.width) as f64 + 0.5,
                );
                let part = (0.3 * radius + 0.5 - pixel.distance(spot)).clamp(0.0, 1.0);
                *value = (f64::from(*value) - 60.0 * part).round() as u8;
            }
            Yuv::new(scene.width, scene.height, data).unwrap()
        };
        let pictures: Vec<Yuv> = (0..PICTURES).map(spotted).collect();
        let off = Point::new(-0.12, 0.09) * radius;
        let truth = |k: f64| at(k).centre + off.rotated(at(k).angle);
        let fixes = follow(&pictures, object(truth(0.0), radius), truth);
        let worst = fixes.iter().map(|f| f.centre.length()).fold(0.0, f64::max);
        println!("{radius}: {worst:.3} px");
        assert!(worst < 0.2, "{radius}: {worst:.2} px");
    }
}

/// The streak of a small ball changes its shape more than its place tells. Held upright only,
/// it is lost.
#[test]
fn a_small_blurred_ball_is_followed_to_the_end() {
    for radius in [6.0, 7.5, 9.0] {
        let scene = plain(radius, 2.0);
        let at = |k: f64| Pose {
            centre: bend(8.0, k),
            angle: 0.0,
        };
        let pictures: Vec<Yuv> = (0..PICTURES).map(|k| picture(&scene, at, k, 3)).collect();
        let start = object(at(0.0).centre, radius);
        for fix in follow(&pictures, start, |k| at(k).centre) {
            let error = fix.centre.length();
            assert!(error < 0.25 * radius, "{radius}: {error:.2} px");
        }
    }
}

/// Its ± grows with its streak. That is no reason to give it up while it is found rightly. Many
/// places are lost all the same, because the streaks are far longer than the ball.
#[test]
fn small_thrown_balls_are_followed_however_long_the_streak() {
    /// Pixels to a picture squared, as at 30 pictures a second.
    const G: f64 = 3.0;
    const LONG: usize = 22;
    let (mut found, mut all) = (0, 0);
    for seed in 0..12 {
        let mut random = Noise::new(740_000 + seed);
        let radius = 5.5 + 2.0 * random.uniform();
        let scene = Scene {
            height: 480,
            texture: 6.0,
            ..plain(radius, 2.0)
        };
        let at = |k: f64| Pose {
            centre: Point::new(90.3 + 3.0 * k, 360.6 - 30.0 * k + G * k * k / 2.0),
            angle: 0.0,
        };
        let shot = |k: usize| picture(&scene, at, k, 90 + seed);
        let circle = Circle::Found(object(at(0.0).centre, radius));
        let (mut follower, _) = Follower::start_on(&shot(0), 0.0, circle, 0).unwrap();
        found += (1..LONG)
            .filter(|k| {
                let truth = at(*k as f64).centre;
                let mark = follower.step(shot(*k), *k as f64);
                mark.is_ok_and(|mark| mark.pixel.distance(truth) < 0.25 * radius)
            })
            .count();
        all += LONG - 1;
    }
    println!("{found} of {all} places");
    assert!(3 * found >= all, "{found} of {all} places");
}

/// A constant distance from the middle does no harm to a motion, so it is taken away first.
#[test]
fn the_error_in_brightness_is_as_large_as_stated() {
    let (mut within, mut within_twice, mut all) = (0, 0, 0);
    let (mut errors, mut stated) = (0.0, 0.0);
    for seed in 0..48 {
        let mut random = Noise::new(720_000 + seed);
        let radius = [6.0, 9.0, 18.0, 36.0][seed as usize % 4];
        let scene = Scene {
            texture: [0.0, 8.0][seed as usize / 4 % 2],
            ..plain(radius, 1.0 + 3.0 * random.uniform())
        };
        let speed = 4.0 * random.uniform();
        let at = |k: f64| Pose {
            centre: bend(speed, k),
            angle: 0.0,
        };
        let off = Point::new(random.gaussian(), random.gaussian()) * (0.05 * radius);
        let pictures: Vec<Yuv> = (0..PICTURES)
            .map(|k| picture(&scene, at, k, 10 + seed))
            .collect();
        let start = object(at(0.0).centre + off, radius);
        let fixes = follow(&pictures, start, |k| at(k).centre + off);
        let middle = mean(fixes.iter().map(|f| f.centre));
        for fix in fixes {
            let error = fix.centre - middle;
            for (e, s) in [(error.x, fix.cov.sigma_x()), (error.y, fix.cov.sigma_y())] {
                all += 1;
                within += usize::from(e.abs() <= s);
                within_twice += usize::from(e.abs() <= 2.0 * s);
                errors += e * e;
                stated += s * s;
            }
        }
    }
    let share = |n: usize| 100.0 * n as f64 / all as f64;
    let (once, twice) = (share(within), share(within_twice));
    let wide = f64::sqrt(stated / errors);
    println!("PASSMARK ± of a place in brightness: {once:.0} % within, {twice:.0} % within twice");
    assert!(once >= 65.0 && twice >= 92.0, "{once:.1} %, {twice:.1} %");
    assert!(wide < 2.5, "the ± is {wide:.1} times the error");
}

/// As when coding repeats a picture.
#[test]
fn a_place_is_never_without_error() {
    let at = Pose {
        centre: Point::new(150.4, 120.7),
        angle: 0.0,
    };
    let pictures = vec![plain(15.0, 0.0).render(at, 0); 5];
    for fix in follow(&pictures, object(at.centre, 15.0), |_| at.centre) {
        let (x, y) = (fix.cov.sigma_x(), fix.cov.sigma_y());
        assert!(x > 0.009 && y > 0.009, "{x}, {y}");
    }
}

/// `g` from a parabola through the heights, with the ball clicked off its middle.
#[test]
fn a_thrown_plain_ball_gives_g() {
    /// Pixels to a picture squared.
    const G: f64 = 0.45;
    for (seed, radius) in [(0, 12.0), (1, 24.0), (2, 36.0)] {
        let scene = plain(radius, 2.0);
        let at = |k: f64| Pose {
            centre: Point::new(60.3 + 8.0 * k, 180.6 - 5.4 * k + G * k * k / 2.0),
            angle: 0.0,
        };
        let pictures: Vec<Yuv> = (0..PICTURES)
            .map(|k| picture(&scene, at, k, 50 + seed))
            .collect();
        let off = Point::new(-0.07, 0.07) * radius;
        let start = object(at(0.0).centre + off, radius);
        let fixes = follow(&pictures, start, |k| at(k).centre + off);
        let data: Vec<Datum> = fixes
            .iter()
            .zip(1..)
            .map(|(fix, k)| Datum {
                time: f64::from(k),
                value: at(f64::from(k)).centre.y + fix.centre.y,
                sigma: 1.0,
            })
            .collect();
        let g = fit(Model::Parabola, &data).unwrap().parameters[2].value;
        let wrong = 100.0 * (g / G - 1.0);
        println!("{radius}: g wrong by {wrong:.2} %");
        assert!(wrong.abs() < 0.5, "{radius}: {wrong:.2} %");
    }
}
