//! The same from pictures: a ball and signs on a wall, drawn as a moving camera sees them,
//! and followed as a student would have it done.

mod moved;

use moved::{Film, HEIGHT, METRE, Moves, Throw, WIDTH, spots};
use std::collections::BTreeMap;
use tracker_core::analysis::Quantity;
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::follow::{Circle, Follower};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{CameraMoves, Clip, FixedPoint, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

/// The pictures are drawn at a third of the size.
const PART: f64 = 1.0 / 3.0;
const BALL: f64 = 42.0;
const SIGN: f64 = 36.0;

/// Brightness of a disc with a light and a dark half, seen at this place from its middle.
fn disc(from: Point, radius: f64, light: f64, dark: f64) -> Option<f64> {
    (from.length() < radius).then_some(if from.x * from.y > 0.0 { light } else { dark })
}

fn wall(at: Point, signs: &[Point]) -> f64 {
    let pattern = (at.x / 61.0).sin() * (at.y / 47.0).cos() + (at.x / 23.0 + at.y / 31.0).sin();
    let sign = signs
        .iter()
        .find_map(|sign| disc(at - *sign, SIGN, 40.0, 170.0));
    sign.unwrap_or(105.0 + 6.0 * pattern)
}

fn picture(film: &Film, frame: usize, signs: &[Point], ball: Point, noise: &mut Noise) -> Yuv {
    let (width, height) = ((WIDTH * PART) as usize, (HEIGHT * PART) as usize);
    let back = film.back(frame);
    let mut data = Vec::with_capacity(Yuv::byte_len(width, height));
    for j in 0..height {
        for i in 0..width {
            let mut sum = 0.0;
            for (x, y) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let pixel = Point::new(i as f64 + x, j as f64 + y) * (1.0 / PART);
                let at = back(pixel);
                sum += disc(at - ball, BALL, 215.0, 190.0).unwrap_or_else(|| wall(at, signs));
            }
            data.push((sum / 4.0 + 1.5 * noise.gaussian()).clamp(0.0, 255.0) as u8);
        }
    }
    data.resize(Yuv::byte_len(width, height), 128);
    Yuv::new(width, height, data).unwrap()
}

/// Follow what is in the circle, forwards from the first frame that shows all of it.
fn followed(
    pictures: &[Yuv],
    rate: f64,
    at: impl Fn(usize) -> Point,
    radius: f64,
) -> BTreeMap<usize, Mark> {
    let margin = 1.6 * radius;
    let shows = |frame: &usize| {
        let Point { x, y } = at(*frame);
        (margin..WIDTH * PART - margin).contains(&x)
            && (margin..HEIGHT * PART - margin).contains(&y)
    };
    let Some(first) = (0..pictures.len()).find(shows) else {
        return BTreeMap::new();
    };
    let time = |frame: usize| frame as f64 / rate;
    let circle = Circle::Drawn {
        centre: at(first),
        radius,
    };
    let (mut follower, mark) =
        Follower::start_on(&pictures[first], time(first), circle, 0).unwrap();
    let mut marks = BTreeMap::from([(first, mark)]);
    for (frame, picture) in pictures.iter().enumerate().skip(first + 1) {
        if !shows(&frame) {
            // It leaves the picture, and a student stops there.
            break;
        }
        if let Ok(mark) = follower.step(picture.clone(), time(frame)) {
            marks.insert(frame, mark);
        }
    }
    marks
}

fn check(moves: Moves, rate: f64) {
    // How often the ranges hold in each clip is settled by a few errors that all its points
    // share, so several clips count together.
    let mut within = [(0, 0); 3];
    for seed in 5700..5702 {
        let noise = &mut Noise::new(seed);
        let film = Film::new(noise, moves, rate, rate as usize);
        let throw = Throw::new(noise, 1.0);
        let signs = spots(noise, if moves == Moves::Pan { 8 } else { 4 }, moves);
        let high = if moves == Moves::Zoom { 0.27 } else { 0.15 };
        // The ball flies through the middle, so the signs hang above and below.
        let signs: Vec<Point> = signs
            .iter()
            .enumerate()
            .map(|(k, at)| {
                Point::new(
                    at.x,
                    HEIGHT
                        * if k.is_multiple_of(2) {
                            high
                        } else {
                            1.0 - high
                        },
                )
            })
            .collect();
        let pictures: Vec<Yuv> = (0..film.looks.len())
            .map(|k| {
                let ball = throw.pixel(k as f64 / rate);
                picture(&film, k, &signs, ball, noise)
            })
            .collect();

        let small = |p: Point| p * PART;
        let clip = Clip {
            name: "wall.mp4".into(),
            width: pictures[0].width,
            height: pictures[0].height,
            frames: pictures.len(),
            rate,
        };
        let mut project = Project::new(clip);
        let (a, b) = (
            Point::new(400.0, 700.0),
            Point::new(400.0 + 1.5 * METRE, 700.0),
        );
        project.calibration = Calibration {
            scale: Some(Scale::Line {
                a: small(a),
                b: small(b),
                length: 1.5,
            }),
            unit: "m".into(),
            ..project.calibration
        };
        let mut object = TrackedObject::new("Ball");
        let size = |r: f64, moves: Moves| r * PART * if moves == Moves::Zoom { 0.8 } else { 1.0 };
        let ball = |k: usize| small(film.seen(k, throw.pixel(k as f64 / rate), 1.0));
        object.marks = followed(&pictures, rate, ball, size(BALL, moves));
        project.objects.push(object);
        let points = signs.iter().map(|sign| FixedPoint {
            marks: followed(
                &pictures,
                rate,
                |k| small(film.seen(k, *sign, 1.0)),
                size(SIGN, moves),
            ),
        });
        project.camera = Some(CameraMoves {
            frame: film.chosen,
            axes_in: None,
            points: points.collect(),
        });

        let analysis = project.analyse(&project.objects[0]).unwrap();
        let start = throw.at(analysis.rows[0].video_time)[0];
        assert!(analysis.rows.len() > 8, "{seed}: {}", analysis.rows.len());
        // One frame in which following slipped may be left out, and that is told. No sign may be
        // blamed.
        let doubts = ["not used", "do not move together"];
        let is_doubted = |note: &&String| doubts.iter().any(|doubt| note.contains(doubt));
        let doubted: Vec<&String> = analysis.notes.iter().filter(is_doubted).collect();
        assert!(doubted.is_empty(), "{moves:?} {rate} {seed}: {doubted:#?}");
        let groups = [
            [Quantity::X, Quantity::Y],
            [Quantity::Vx, Quantity::Vy],
            [Quantity::Ax, Quantity::Ay],
        ];
        for row in &analysis.rows[1..] {
            let mut truth = throw.at(row.video_time);
            truth[0] = truth[0] - start;
            for (group, quantities) in groups.iter().enumerate() {
                let truth = [truth[group].x, truth[group].y];
                for (quantity, truth) in quantities.iter().zip(truth) {
                    if let Some(found) = analysis.value(row, *quantity) {
                        let is_in = (found.value - truth).abs() <= 1.96 * found.sigma;
                        within[group].0 += usize::from(is_in);
                        within[group].1 += 1;
                    }
                }
            }
        }
    }
    let shares = within.map(|(hit, all)| hit as f64 / f64::from(all));
    println!("{moves:?} {rate}: {shares:.3?}");
    assert!(
        shares.iter().all(|share| *share >= 0.93),
        "{moves:?} {rate}: {shares:.3?}"
    );
}

#[test]
fn shaken_by_hand() {
    check(Moves::Shake, 30.0);
}

#[test]
fn shaken_at_sixty_frames() {
    check(Moves::Shake, 60.0);
}

#[test]
fn turned_to_follow() {
    check(Moves::Pan, 30.0);
}

#[test]
fn turned_at_sixty_frames() {
    check(Moves::Pan, 60.0);
}

#[test]
fn zoomed() {
    check(Moves::Zoom, 30.0);
}

#[test]
fn zoomed_at_sixty_frames() {
    check(Moves::Zoom, 60.0);
}
