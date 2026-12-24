//! The final count, on a laboratory and seeds that were not used before.

mod paint;
mod scene;

use std::f64::consts::FRAC_PI_4;

use scene::{Ball, Behind, Lab, lab};
use tracker_core::geom::Point;
use tracker_core::track::{Guess, Object};

const SEEDS: [u64; 4] = [90_417, 23_856, 71_102, 58_339];
const SIZES: [f64; 5] = [7.0, 12.0, 20.0, 35.0, 60.0];
const BALLS: [Ball; 3] = [Ball::Dark, Ball::Light, Ball::Orange];

/// How far from the middle to click in each of eight directions, in radii.
const CLICKS: [(&str, f64); 3] = [("middle", 0.0), ("edge", 0.8), ("off", 1.25)];

fn is_ball(object: &Object, ball: Point, radius: f64) -> bool {
    let size = object.radius / radius;
    object.centre.distance(ball) <= 0.1 * radius + 1.0 && (0.9..1.1).contains(&size)
}

/// One line for each click. A person has no doubt about the middle of a ball on the
/// plain wall.
#[test]
fn counted() {
    for behind in [Behind::Board, Behind::Wall] {
        for radius in SIZES {
            for (ball, seed) in BALLS.into_iter().flat_map(|b| SEEDS.map(|seed| (b, seed))) {
                let lab = lab(seed, radius, ball, behind);
                for (name, out) in CLICKS {
                    let turns = if out > 0.0 { 8 } else { 1 };
                    for turn in 0..turns {
                        let way = Point::new(out * radius, 0.0);
                        let click = lab.ball + way.rotated(f64::from(turn) * FRAC_PI_4);
                        let answer = answer(&lab, radius, click);
                        println!(
                            "COUNT,{behind:?},{radius},{ball:?},{seed},{name},{turn},{answer}"
                        );
                    }
                }
            }
        }
    }
}

/// What the program answers, whether its first circle is the ball, and whether any is.
fn answer(lab: &Lab, radius: f64, click: Point) -> String {
    let (kind, all) = match Object::guess(&lab.image, click) {
        Guess::Clear(object) => ("clear", vec![object]),
        Guess::Far(object) => ("far", vec![object]),
        Guess::Unclear(all) => ("unclear", all),
        Guess::Nothing => ("nothing", Vec::new()),
    };
    let right = |object: &Object| is_ball(object, lab.ball, radius);
    let (first, any) = (all.first().is_some_and(right), all.iter().any(right));
    format!("{kind},{first},{any}")
}

/// Only for looking at, before anything is counted.
#[test]
fn pictures() {
    std::fs::create_dir_all("../../seen").unwrap();
    for behind in [Behind::Board, Behind::Wall] {
        for (radius, ball, seed) in SIZES
            .into_iter()
            .flat_map(|r| BALLS.map(|b| (r, b)))
            .flat_map(|(r, b)| SEEDS.map(|s| (r, b, s)))
        {
            let lab = lab(seed, radius, ball, behind);
            let (luma, w, h) = lab.image.plane(0);
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for (k, y) in luma.iter().enumerate() {
                let (i, j) = (k % w, k / w);
                let chroma = |plane| {
                    f64::from(lab.image.plane(plane).0[j / 2 * w.div_ceil(2) + i / 2]) - 128.0
                };
                let (y, u, v) = (f64::from(*y), chroma(1), chroma(2));
                let rgb = [y + 1.402 * v, y - 0.344 * u - 0.714 * v, y + 1.772 * u];
                out.extend(rgb.map(|c| c.clamp(0.0, 255.0) as u8));
            }
            let name = format!("../../seen/{behind:?}-{radius}-{ball:?}-{seed}.ppm");
            std::fs::write(name, out).unwrap();
        }
    }
}
