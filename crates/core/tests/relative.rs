//! The motion of one object as seen from another, against clips whose truth is known.

use tracker_core::analysis::{Quantity, Relative};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Bounce, Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
const FRAMES: usize = 40;
const PER_METRE: f64 = 200.0;
/// The error of a click in pixels, for a picture this wide.
const CLICK: f64 = 0.8;
const ALL: [Quantity; 6] = [
    Quantity::X,
    Quantity::Y,
    Quantity::Vx,
    Quantity::Vy,
    Quantity::Ax,
    Quantity::Ay,
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// From one click, with errors that the next frame mostly keeps.
    Followed,
    ByHand,
}
use Way::{ByHand, Followed};

fn empty() -> Project {
    Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: RATE,
    })
}

/// Marks of something that is at these pixels.
fn object(way: Way, at: impl Fn(usize) -> Point, rng: &mut Noise) -> TrackedObject {
    const SCATTER: f64 = 0.05;
    const LINK: f64 = 0.85;
    let mut two = |size: f64| Point::new(rng.gaussian(), rng.gaussian()) * size;
    let mut object = TrackedObject::new("Object");
    let click = two(CLICK);
    let mut off = two(SCATTER);
    for frame in 0..FRAMES {
        let time = frame as f64 / RATE;
        let mark = match way {
            ByHand => Mark::by_hand(time, at(frame) + two(CLICK), 12.0),
            Followed => {
                off = off * LINK + two(SCATTER * (1.0 - LINK * LINK).sqrt());
                Mark {
                    cov: Cov2::round(if frame == 0 { 0.0 } else { 0.02 }),
                    run: Some(1),
                    ..Mark::by_hand(time, at(frame) + click + off, 12.0)
                }
            }
        };
        object.marks.insert(frame, mark);
    }
    object
}

/// In metres and up, a ball thrown from a trolley that speeds up, and that trolley.
fn ball(t: f64) -> Point {
    trolley(t) + thrown(t)
}

fn trolley(t: f64) -> Point {
    Point::new(0.4 + 0.8 * t + 0.3 * t * t, 0.3)
}

fn thrown(t: f64) -> Point {
    Point::new(0.1 + 0.3 * t, 0.2 + 3.2 * t - 4.905 * t * t)
}

/// What the ball does as seen from the trolley, in the order of [`ALL`].
fn truth(t: f64) -> [f64; 6] {
    let at = thrown(t);
    [at.x, at.y, 0.3, 3.2 - 9.81 * t, 0.0, -9.81]
}

fn relative(project: &Project) -> Relative {
    let [object, other] = &project.objects[..] else {
        panic!("two objects");
    };
    project.relative(object, other).unwrap()
}

fn in_picture(at: Point) -> Point {
    Point::new(PER_METRE * at.x, 460.0 - PER_METRE * at.y)
}

fn line(slip: [Point; 2]) -> Scale {
    Scale::Line {
        a: Point::new(100.0, 470.0) + slip[0],
        b: Point::new(400.0, 470.0) + slip[1],
        length: 1.5,
    }
}

/// How often the truth is inside ±, for each of [`ALL`].
fn coverage(clips: u32, mut clip: impl FnMut(&mut Noise) -> Project, seed: u64) -> [f64; 6] {
    let mut rng = Noise::new(seed);
    let (mut inside, mut total) = ([0_u32; 6], 0_u32);
    for _ in 0..clips {
        let found = relative(&clip(&mut rng));
        assert_eq!(found.rows.len(), FRAMES);
        for row in found.rows {
            // Times count from the first mark, which is in the first frame.
            let truth = truth(row.state.time);
            for (k, quantity) in ALL.into_iter().enumerate() {
                let value = quantity.of(&row.state).unwrap();
                let off = (value.value - truth[k]).abs();
                inside[k] += u32::from(off <= 1.96 * value.sigma);
            }
            total += 1;
        }
    }
    inside.map(|inside| f64::from(inside) / f64::from(total))
}

fn check(name: &str, found: [f64; 6]) {
    println!("PASSMARK {name}: {found:.3?}");
    for (quantity, found) in ALL.into_iter().zip(found) {
        assert!(found >= 0.93, "{name}, {}: {found}", quantity.name());
    }
}

/// The camera shakes far more than the places scatter, in every kind of clip.
#[test]
fn the_intervals_hold_the_truth_however_the_two_were_marked() {
    for (k, ways) in [
        [Followed, Followed],
        [Followed, ByHand],
        [ByHand, Followed],
        [ByHand, ByHand],
    ]
    .into_iter()
    .enumerate()
    {
        let clip = |rng: &mut Noise| {
            let mut slip = || Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
            let scale = line([slip(), slip()]);
            let shake: Vec<Point> = (0..FRAMES).map(|_| slip() * 5.0).collect();
            let time = |frame: usize| frame as f64 / RATE;
            let mut project = empty();
            project.calibration.scale = Some(scale);
            project.objects = vec![
                object(ways[0], |f| in_picture(ball(time(f))) + shake[f], rng),
                object(ways[1], |f| in_picture(trolley(time(f))) + shake[f], rng),
            ];
            project
        };
        let found = coverage(400, clip, 40 + k as u64);
        check(&format!("{ways:?}"), found);
        // Clicks one by one show all of their error, so ± need not be wider than it is.
        if ways.contains(&ByHand) {
            assert!(found.iter().all(|held| *held < 0.985), "{found:?}");
        }
    }
}

/// A board that is filmed from one side, on which both move.
#[test]
fn the_intervals_hold_the_truth_on_a_tilted_plane() {
    let corners = [
        Point::new(80.0, 440.0),
        Point::new(560.0, 400.0),
        Point::new(560.0, 100.0),
        Point::new(80.0, 40.0),
    ];
    let rectangle = |corners| Scale::Rectangle {
        corners,
        width: 2.0,
        height: 1.6,
    };
    let mut real = empty();
    real.calibration.scale = Some(rectangle(corners));
    real.calibration.origin = Some(corners[0]);
    let mapping = real.mapping().unwrap();
    for (k, ways) in [[Followed, Followed], [ByHand, ByHand]]
        .into_iter()
        .enumerate()
    {
        let clip = |rng: &mut Noise| {
            let mut slip = || Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
            let slipped = corners.map(|corner| corner + slip());
            let mut project = empty();
            project.calibration.scale = Some(rectangle(slipped));
            let at = |path: fn(f64) -> Point| {
                move |frame: usize| mapping.to_pixel(path(frame as f64 / RATE))
            };
            project.objects = vec![
                object(ways[0], at(ball), rng),
                object(ways[1], at(trolley), rng),
            ];
            project
        };
        let found = coverage(100, clip, 60 + k as u64);
        check(&format!("{ways:?} on a plane"), found);
    }
}

/// As exact as marks can be, so that values can be compared.
fn exact(runs: [Option<u32>; 2]) -> Project {
    let mut project = empty();
    project.calibration.scale = Some(line([Point::default(); 2]));
    let paths = [ball as fn(f64) -> Point, trolley];
    let objects = runs.into_iter().zip(paths).map(|(run, path)| {
        let mut object = TrackedObject::new("Object");
        for frame in 0..FRAMES {
            let time = frame as f64 / RATE;
            let mark = Mark {
                run,
                cov: Cov2::round(0.02),
                ..Mark::by_hand(time, in_picture(path(time)), 12.0)
            };
            object.marks.insert(frame, mark);
        }
        object
    });
    project.objects = objects.collect();
    project
}

fn frames(found: &Relative, has: impl Fn(&tracker_core::analysis::Apart) -> bool) -> Vec<usize> {
    let rows = found.rows.iter().filter(|row| has(row));
    rows.map(|row| row.frame).collect()
}

#[test]
fn the_values_are_those_of_the_throw_and_not_of_the_trolley() {
    for runs in [[Some(1), Some(1)], [Some(1), None], [None, None]] {
        let found = relative(&exact(runs));
        assert_eq!(found.is_followed, runs != [None, None]);
        for row in &found.rows {
            for (quantity, truth) in ALL.into_iter().zip(truth(row.state.time)) {
                let value = quantity.of(&row.state).unwrap().value;
                assert!((value - truth).abs() < 1e-6, "{quantity:?} {value} {truth}");
            }
        }
    }
}

/// Only the frames that have both have a value, and none is made up for the rest.
#[test]
fn a_frame_that_misses_one_of_them_is_not_there() {
    let mut project = exact([Some(1), Some(1)]);
    project.objects[0].marks.remove(&3);
    project.objects[1].marks.remove(&10);
    project.objects[1].left_out.insert(20);
    let found = relative(&project);
    let there: Vec<usize> = (0..FRAMES).filter(|f| ![3, 10, 20].contains(f)).collect();
    assert_eq!(frames(&found, |_| true), there);
    // Nor for times that do not agree, which only a file can have.
    let mark = project.objects[1].marks.get_mut(&30).unwrap();
    mark.time += 0.004;
    assert!(!frames(&relative(&project), |_| true).contains(&30));
    project.objects[1].marks.clear();
    assert_eq!(relative(&project).rows, []);
}

/// The origin and the angle are exact for a way from here to there. Its length is not.
#[test]
fn the_scale_counts_and_the_zero_does_not() {
    let project = exact([Some(1), Some(1)]);
    let before = relative(&project);
    let mut moved = project.clone();
    moved.calibration.origin = Some(Point::new(5.0, 300.0));
    for (a, b) in before.rows.iter().zip(&relative(&moved).rows) {
        for quantity in ALL {
            let [a, b] = [a, b].map(|row| quantity.of(&row.state).unwrap());
            assert!((a.value - b.value).abs() < 1e-9, "{quantity:?}");
            assert!((a.sigma - b.sigma).abs() < 1e-9, "{quantity:?}");
        }
    }
    let part = project.calibration.scale_uncertainty().unwrap();
    for row in &before.rows {
        for quantity in ALL {
            let value = quantity.of(&row.state).unwrap();
            assert!(value.sigma >= part * value.value.abs(), "{quantity:?}");
        }
    }
    // Both clicks move every place of their runs together, so both are in each.
    let clicks = project.calibration.click_error() * 2_f64.sqrt() / PER_METRE;
    assert!(
        before
            .rows
            .iter()
            .all(|r| r.state.position.x.sigma > clicks)
    );
}

/// Places can jump at a new click on either of them, which is no speed.
#[test]
fn no_speed_is_worked_out_across_a_new_click() {
    let mut project = exact([Some(1), Some(1)]);
    for (frame, mark) in &mut project.objects[1].marks {
        if *frame >= 20 {
            mark.run = Some(2);
            mark.pixel.x += 3.0;
        }
    }
    let found = relative(&project);
    for row in &found.rows {
        let speed = row.state.velocity.unwrap().x.value;
        assert!((speed - 0.3).abs() < 1e-6, "{speed} in frame {}", row.frame);
    }
}

/// The middle of a hole that is far longer than the steps says nothing about a speed.
#[test]
fn no_speed_is_worked_out_across_a_hole() {
    let mut project = exact([None, None]);
    let marked = [0, 2, 4, 6, 8, 30, 39];
    for object in &mut project.objects {
        object.marks.retain(|frame, _| marked.contains(frame));
    }
    let found = relative(&project);
    assert_eq!(frames(&found, |_| true), marked);
    let with_speed = frames(&found, |row| row.state.velocity.is_some());
    assert_eq!(with_speed, [0, 2, 4, 6, 8]);
    assert_eq!(found.longest_step, 2);
    assert!((found.longest_time - 2.0 / RATE).abs() < 1e-12);
    assert_eq!(found.assumed, 0);
    // Two steps, one of them long.
    for object in &mut project.objects {
        object.marks.retain(|frame, _| [0, 2, 30].contains(frame));
    }
    let found = relative(&project);
    assert!(frames(&found, |row| row.state.velocity.is_some()).is_empty());
    assert_eq!(found.longest_step, 0);
    assert_eq!(found.assumed, 3);
}

/// The three put right by hand are a kind of their own, and most of a swing apart.
#[test]
fn no_speed_is_worked_out_between_a_few_places_put_right_by_hand() {
    let mut project = exact([Some(1), Some(1)]);
    let nudged = [5, 18, 31];
    for frame in nudged {
        let mark = project.objects[0].marks.get_mut(&frame).unwrap();
        mark.run = None;
        mark.pixel.x += 8.0 * (frame as f64).sin();
    }
    let found = relative(&project);
    assert_eq!(found.rows.len(), FRAMES);
    let without = frames(&found, |row| row.state.velocity.is_none());
    assert_eq!(without, nudged);
    assert_eq!(found.longest_step, 2);
    assert_eq!(found.assumed, 3, "the other 37 were judged");
}

#[test]
fn a_place_to_check_on_either_is_told() {
    let mut project = exact([Some(1), Some(1)]);
    assert!(frames(&relative(&project), |row| row.to_check).is_empty());
    for (object, frame) in [(0, 5), (1, 9)] {
        project.objects[object].to_check.insert(frame);
    }
    assert_eq!(frames(&relative(&project), |row| row.to_check), [5, 9]);
}

/// Numbers from a damaged file must not stop the program.
#[test]
fn marks_that_make_no_sense_are_passed_over() {
    let mut project = exact([Some(1), Some(1)]);
    let marks = &mut project.objects[1].marks;
    marks.get_mut(&4).unwrap().pixel.x = f64::NAN;
    marks.get_mut(&5).unwrap().time = f64::INFINITY;
    marks.get_mut(&6).unwrap().cov.xx = f64::NAN;
    marks.get_mut(&7).unwrap().pixel.y = 1e300;
    for row in relative(&project).rows {
        for quantity in ALL {
            let value = quantity.of(&row.state).unwrap();
            assert!(value.value.is_finite(), "{quantity:?} in {}", row.frame);
        }
    }
    assert!(!frames(&relative(&project), |_| true).contains(&4));
}

/// When the ball is knocked, between two frames, and what that does to its velocity.
const HIT: f64 = 20.5 / RATE;
const KNOCK: Point = Point::new(-1.5, 2.5);

fn knocked(t: f64, hit: f64) -> Point {
    ball(t) + KNOCK * (t - hit).max(0.0)
}

fn truth_of_knocked(t: f64, hit: f64) -> [f64; 6] {
    let [x, y, vx, vy, ax, ay] = truth(t);
    let since = (t - hit).max(0.0);
    let is_after = if t > hit { 1.0 } else { 0.0 };
    [
        x + KNOCK.x * since,
        y + KNOCK.y * since,
        vx + KNOCK.x * is_after,
        vy + KNOCK.y * is_after,
        ax,
        ay,
    ]
}

/// The knock is on the first of the two, which is the object or the one it is seen from.
#[test]
fn the_intervals_hold_the_truth_beside_a_marked_bounce_of_either() {
    let clips = 500;
    let mut seed = 80;
    for ways in [
        [Followed, Followed],
        [Followed, ByHand],
        [ByHand, Followed],
        [ByHand, ByHand],
    ] {
        for is_other in [false, true] {
            seed += 1;
            let mut rng = Noise::new(seed);
            let (mut inside, mut total) = ([0_u32; 6], 0_u32);
            for _ in 0..clips {
                let hit = HIT + (rng.uniform() - 0.5) / RATE;
                let time = |frame: usize| frame as f64 / RATE;
                let mut slip = || Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
                let mut project = empty();
                project.calibration.scale = Some(line([slip(), slip()]));
                let mut ball = object(ways[0], |f| in_picture(knocked(time(f), hit)), &mut rng);
                ball.bounces = vec![Bounce::after(20)];
                let trolley = object(ways[1], |f| in_picture(trolley(time(f))), &mut rng);
                project.objects = if is_other {
                    vec![trolley, ball]
                } else {
                    vec![ball, trolley]
                };
                let way = if is_other { -1.0 } else { 1.0 };
                let found = relative(&project);
                assert_eq!(found.rows.len(), FRAMES);
                // Those beside it, where a curve across it would be the most wrong.
                for row in found.rows.iter().filter(|r| (18..=23).contains(&r.frame)) {
                    let truth = truth_of_knocked(row.state.time, hit);
                    for (k, quantity) in ALL.into_iter().enumerate() {
                        let value = quantity.of(&row.state).unwrap();
                        let off = (value.value - way * truth[k]).abs();
                        inside[k] += u32::from(off <= 1.96 * value.sigma);
                    }
                    total += 1;
                }
            }
            let found = inside.map(|inside| f64::from(inside) / f64::from(total));
            check(&format!("{ways:?} beside a bounce, {is_other}"), found);
        }
    }
}

#[test]
fn no_speed_is_worked_out_across_a_marked_bounce_of_either() {
    let mut project = exact([Some(1), Some(1)]);
    for (frame, mark) in &mut project.objects[0].marks {
        mark.pixel = in_picture(knocked(*frame as f64 / RATE, HIT));
    }
    let unmarked = relative(&project);
    let off = |found: &Relative| {
        let rows = found.rows.iter().filter_map(|row| {
            let vy = row.state.velocity?.y.value;
            Some((vy - truth_of_knocked(row.state.time, HIT)[3]).abs())
        });
        rows.fold(0.0, f64::max)
    };
    assert!(off(&unmarked) > 0.5);
    for which in [0, 1] {
        let mut marked = project.clone();
        marked.objects[which].bounces = vec![Bounce::after(20)];
        let found = relative(&marked);
        assert!(off(&found) < 1e-6, "{}", off(&found));
        assert!(found.rows.iter().all(|row| row.state.velocity.is_some()));
        // Points inside a mark keep their place, and have no speed.
        let wide = Bounce {
            before: 18,
            after: 23,
        };
        marked.objects[which].bounces = vec![wide];
        let found = relative(&marked);
        assert_eq!(frames(&found, |_| true).len(), FRAMES);
        let without = frames(&found, |row| row.state.velocity.is_none());
        assert_eq!(without, [19, 20, 21, 22]);
        let without = frames(&found, |row| row.state.acceleration.is_none());
        assert_eq!(without, [19, 20, 21, 22]);
        assert!(off(&found) < 1e-6);
    }
}

/// Eight points with a mark in the middle say no less of either half than four points alone.
#[test]
fn short_pieces_beside_a_marked_bounce_are_not_widened_twice() {
    let mut whole = exact([Some(1), Some(1)]);
    for object in &mut whole.objects {
        object.marks.retain(|frame, _| *frame < 8);
    }
    let mut half = whole.clone();
    for object in &mut whole.objects {
        object.bounces = vec![Bounce::after(3)];
    }
    for object in &mut half.objects {
        object.marks.retain(|frame, _| *frame < 4);
    }
    let [whole, half] = [relative(&whole), relative(&half)];
    for (a, b) in whole.rows.iter().zip(&half.rows) {
        for quantity in ALL {
            let [a, b] = [a, b].map(|row| quantity.of(&row.state).unwrap().sigma);
            assert!((a / b - 1.0).abs() < 0.01, "{quantity:?}: {a} {b}");
        }
    }
}
