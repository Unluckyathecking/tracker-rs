//! How well a ball is followed when the same scene is stored as SDR, HLG or PQ.

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Object, Tracker};

/// Light of an SDR value on a screen whose white is 203 cd/m2 (BT.1886, BT.2408).
fn nits(v: u8) -> f64 {
    203.0 * ((f64::from(v) - 16.0) / 219.0).max(0.0).powf(2.4)
}

/// BT.2100 HLG for a 1000 cd/m2 screen.
fn hlg(nits: f64) -> f64 {
    let e = (nits / 1000.0).powf(1.0 / 1.2);
    if e <= 1.0 / 12.0 {
        (3.0 * e).sqrt()
    } else {
        0.178_832_77 * (12.0 * e - 0.284_668_92).ln() + 0.559_910_73
    }
}

/// SMPTE ST 2084.
fn pq(nits: f64) -> f64 {
    let y = (nits / 10_000.0).powf(0.159_301_757_812_5);
    ((0.835_937_5 + 18.851_562_5 * y) / (1.0 + 18.6875 * y)).powf(78.843_75)
}

fn stored(mut image: Yuv, curve: Option<fn(f64) -> f64>) -> Yuv {
    if let Some(curve) = curve {
        let luma = image.width * image.height;
        for v in &mut image.data[..luma] {
            *v = (16.0 + 219.0 * curve(nits(*v))).round() as u8;
        }
    }
    image
}

#[test]
fn following_the_same_scene_in_each_curve() {
    const FRAMES: usize = 40;
    const SEEDS: u64 = 10;
    let curves: [(&str, Option<fn(f64) -> f64>); 3] =
        [("SDR", None), ("HLG", Some(hlg)), ("PQ", Some(pq))];
    assert!((hlg(203.0) - 0.75).abs() < 0.002 && (pq(203.0) - 0.58).abs() < 0.002);
    println!(
        "HDRTAB | back | contrast | curve | outline found | started | frames found % | rms px |"
    );
    for back in [30.0, 90.0, 170.0] {
        for contrast in [-20.0, 8.0, 12.0, 16.0, 20.0, 30.0, 60.0] {
            for (name, curve) in curves {
                let (mut outlined, mut started, mut found, mut squares) = (0, 0, 0, 0.0);
                for seed in 0..SEEDS {
                    let scene = Scene {
                        ball: [back + contrast, 128.0, 128.0],
                        marking: [back + 0.3 * contrast, 128.0, 128.0],
                        background: [back, 128.0, 128.0],
                        texture: 3.0,
                        noise: 2.0,
                        ..Scene::default()
                    };
                    let start = Point::new(100.3 + 7.0 * seed as f64, 120.6);
                    let at = |n: usize| start + Point::new(5.0, 3.0) * n as f64;
                    let picture = |n: usize| {
                        let pose = Pose {
                            centre: at(n),
                            angle: 0.0,
                        };
                        stored(scene.render(pose, 1000 * seed + n as u64), curve)
                    };
                    let first = picture(0);
                    let object = Object::under(&first, at(0));
                    outlined += usize::from((object.radius - 14.0).abs() < 2.0);
                    let shift = object.centre - at(0);
                    let Some(mut tracker) = Tracker::new(&first, object, 0.0) else {
                        continue;
                    };
                    started += 1;
                    for n in 1..FRAMES {
                        if let Ok(fix) = tracker.step(picture(n), n as f64 / 30.0) {
                            found += 1;
                            squares += (fix.centre - shift).distance(at(n)).powi(2);
                        }
                    }
                }
                let share = 100.0 * found as f64 / (SEEDS as usize * (FRAMES - 1)) as f64;
                let rms = (squares / found.max(1) as f64).sqrt();
                println!(
                    "HDRTAB | {back} | {contrast} | {name} | {outlined}/{SEEDS} | {started}/{SEEDS} | {share:.0} | {rms:.3} |"
                );
            }
        }
    }
}
