//! How far off the places of an object followed in a colour plane are, and whether their ±
//! says so. Such a plane has half the detail.

use tracker_core::fit::{Datum, Model, fit};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::track::{Fix, Object, Tracker};

const PICTURES: usize = 24;

/// Hardly to be seen in brightness.
fn plain(radius: f64, noise: f64) -> Scene {
    Scene {
        width: 320,
        height: 240,
        radius,
        ball: [125.0, 88.0, 165.0],
        marking: [125.0, 88.0, 165.0],
        background: [120.0, 128.0, 128.0],
        texture: 0.0,
        noise,
        ..Scene::default()
    }
}

fn marked(radius: f64, noise: f64) -> Scene {
    Scene {
        marking: [122.0, 118.0, 138.0],
        ..plain(radius, noise)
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

/// Every place, less where the ball was and how far off its middle the click was.
fn follow(pictures: &[Yuv], plane: usize, start: Object, truth: impl Fn(f64) -> Point) -> Vec<Fix> {
    let object = Object { plane, ..start };
    let off = object.centre - truth(0.0);
    let mut tracker = Tracker::new(&pictures[0], object, 0.0).unwrap();
    (1..pictures.len())
        .map(|k| {
            let fix = tracker.step(pictures[k].clone(), k as f64).unwrap();
            Fix {
                centre: fix.centre - truth(k as f64) - off,
                ..fix
            }
        })
        .collect()
}

fn mean(points: impl ExactSizeIterator<Item = Point>) -> Point {
    let share = 1.0 / points.len() as f64;
    points.fold(Point::default(), |sum, p| sum + p) * share
}

/// The streak of a moving ball turns with its path, and a plain ball shows no other turn. A
/// point beside its middle must not go round for that.
#[test]
fn a_click_off_the_middle_stays_as_far_off() {
    for radius in [14.0, 30.0] {
        let scene = plain(radius, 2.0);
        let at = |k: f64| Pose {
            centre: bend(4.0, k),
            angle: 0.0,
        };
        let pictures: Vec<Yuv> = (0..PICTURES).map(|k| picture(&scene, at, k, 1)).collect();
        let start = Object {
            centre: at(0.0).centre + Point::new(0.08, -0.06) * radius,
            radius,
            plane: 0,
        };
        for plane in [1, 2] {
            let fixes = follow(&pictures, plane, start, |k| at(k).centre);
            let worst = fixes.iter().map(|f| f.centre.length()).fold(0.0, f64::max);
            assert!(worst < 0.25, "{radius}, plane {plane}: {worst:.2} px");
        }
    }
}

/// A stripe runs to its outline here, so that the outline does not show where its middle is.
/// The turn is real and has to be followed.
#[test]
fn a_striped_ball_that_turns_is_followed_by_its_middle() {
    for radius in [14.0, 20.0, 40.0] {
        let scene = marked(radius, 1.0);
        let at = |k: f64| Pose {
            centre: Point::new(120.3, 110.8) + Point::new(1.7, 0.4) * k,
            angle: 0.2 * k,
        };
        let pictures: Vec<Yuv> = (0..PICTURES).map(|k| picture(&scene, at, k, 2)).collect();
        let start = Object {
            centre: at(0.0).centre,
            radius,
            plane: 0,
        };
        for plane in [1, 2] {
            let fixes = follow(&pictures, plane, start, |k| at(k).centre);
            let middle = mean(fixes.iter().map(|f| f.centre));
            let away = fixes.iter().map(|f| f.centre.distance(middle).powi(2));
            let rms = (away.sum::<f64>() / (2 * fixes.len()) as f64).sqrt();
            println!("{radius}, plane {plane}: {rms:.4} px");
            assert!(rms < 0.05, "{radius}, plane {plane}: {rms:.3} px");
        }
    }
}

/// A constant distance from the middle does no harm to a motion, so it is taken away first.
#[test]
fn the_error_in_a_colour_plane_is_as_large_as_stated() {
    let (mut within, mut within_twice, mut all) = (0, 0, 0);
    let (mut errors, mut stated) = (0.0, 0.0);
    for seed in 0..24 {
        let mut random = Noise::new(710_000 + seed);
        let radius = [9.0, 12.0, 18.0, 28.0][seed as usize % 4];
        let scene = plain(radius, 1.0 + 2.0 * random.uniform());
        let speed = 3.0 * random.uniform();
        let at = |k: f64| Pose {
            centre: bend(speed, k),
            angle: 0.0,
        };
        let click = Point::new(random.gaussian(), random.gaussian()) * (0.03 * radius);
        let start = Object {
            centre: at(0.0).centre + click,
            radius,
            plane: 0,
        };
        let pictures: Vec<Yuv> = (0..PICTURES)
            .map(|k| picture(&scene, at, k, 10 + seed))
            .collect();
        for plane in [1, 2] {
            let fixes = follow(&pictures, plane, start, |k| at(k).centre);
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
    }
    let share = |n: usize| 100.0 * n as f64 / all as f64;
    let (once, twice) = (share(within), share(within_twice));
    let wide = f64::sqrt(stated / errors);
    println!("PASSMARK ± of a place in colour: {once:.0} % within, {twice:.0} % within twice");
    assert!(once >= 65.0 && twice >= 93.0, "{once:.1} %, {twice:.1} %");
    assert!(wide < 2.5, "the ± is {wide:.1} times the error");
}

/// As when coding repeats a picture.
#[test]
fn a_place_in_a_colour_plane_is_never_without_error() {
    let at = Pose {
        centre: Point::new(150.4, 120.7),
        angle: 0.0,
    };
    let pictures = vec![plain(15.0, 0.0).render(at, 0); 5];
    let start = Object {
        centre: at.centre,
        radius: 15.0,
        plane: 0,
    };
    for fix in follow(&pictures, 1, start, |_| at.centre) {
        let (x, y) = (fix.cov.sigma_x(), fix.cov.sigma_y());
        assert!(x >= 0.01 && y >= 0.01, "{x}, {y}");
    }
}

/// `g` from a parabola through the heights, with the ball clicked off its middle.
#[test]
fn a_thrown_coloured_ball_gives_g() {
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
        let start = Object {
            centre: at(0.0).centre + Point::new(-0.07, 0.07) * radius,
            radius,
            plane: 0,
        };
        for plane in [1, 2] {
            let fixes = follow(&pictures, plane, start, |k| at(k).centre);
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
            println!("{radius}, plane {plane}: g wrong by {wrong:.2} %");
            assert!(wrong.abs() < 0.5, "{radius}, {plane}: {wrong:.2} %");
        }
    }
}
