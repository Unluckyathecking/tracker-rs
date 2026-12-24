//! A run is to check from end to end if the object moves far for its size.

use tracker_core::follow::Step;
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::track::Miss;

const FRAMES: usize = 40;
const RADIUS: f64 = 6.0;

fn empty() -> Project {
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("Ball"));
    project
}

/// Click in frame `start` and find the object after moving so many radii in each frame that
/// follows, or miss it.
fn follow(project: &mut Project, start: usize, moves: &[Option<f64>]) {
    let run = Some(project.objects[0].next_run());
    let (mut x, mut frame) = (50.0, start);
    let mut record = |x: f64, frame: usize, found: bool| {
        let sigma = if frame == start { 0.0 } else { 0.05 };
        let mark = Mark {
            cov: Cov2::round(sigma),
            run,
            ..Mark::by_hand(frame as f64 / 30.0, Point::new(x, 50.0), RADIUS)
        };
        let step = Step {
            frame,
            found: if found { Ok(mark) } else { Err(Miss::Unlike) },
            end: FRAMES - 1,
            picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
        };
        project.record(0, &step);
    };
    record(x, frame, true);
    for moved in moves {
        frame += 1;
        x += moved.unwrap_or(0.0) * RADIUS;
        record(x, frame, moved.is_some());
    }
}

fn followed(moves: &[f64]) -> Project {
    let mut project = empty();
    follow(
        &mut project,
        0,
        &moves.iter().map(|m| Some(*m)).collect::<Vec<_>>(),
    );
    project
}

fn frames(range: std::ops::Range<usize>) -> Vec<usize> {
    range.collect()
}

#[test]
fn one_long_move_puts_the_whole_run_to_check() {
    let project = followed(&[1.4; 9]);
    assert!(project.to_check(0).is_empty() && !project.objects[0].hard_to_follow);
    // First, in the middle, or last. The click itself is never in doubt.
    for long in [0, 4, 8] {
        let mut moves = [0.1; 9];
        moves[long] = 1.6;
        let project = followed(&moves);
        assert_eq!(project.to_check(0), frames(1..10), "{long}");
        assert!(project.objects[0].hard_to_follow);
    }
}

#[test]
fn a_move_is_counted_per_frame() {
    let mut project = empty();
    follow(
        &mut project,
        0,
        &[Some(1.0), Some(1.0), None, Some(2.8), Some(1.0)],
    );
    assert!(!project.objects[0].hard_to_follow);
    let mut project = empty();
    follow(
        &mut project,
        0,
        &[Some(1.0), Some(1.0), None, Some(3.2), Some(1.0)],
    );
    assert!(project.objects[0].hard_to_follow);
    assert_eq!(project.to_check(0), [1, 2, 4, 5]);
}

#[test]
fn places_put_by_hand_and_other_runs_are_left_alone() {
    let mut project = followed(&[0.1; 9]);
    let far = Mark::by_hand(1.0, Point::new(400.0, 300.0), RADIUS);
    project.put(0, 13, far);
    // With a place by hand far from its path.
    follow(&mut project, 10, &[Some(1.0); 6]);
    assert!(project.to_check(0).is_empty() && !project.objects[0].hard_to_follow);
    follow(&mut project, 10, &[Some(1.6); 6]);
    assert_eq!(project.to_check(0), [11, 12, 14, 15, 16]);
    assert_eq!(project.objects[0].marks[&13], far);
}

#[test]
fn the_reason_goes_with_the_last_place_it_was_given_for() {
    let mut project = followed(&[1.6; 9]);
    follow(&mut project, 5, &[Some(0.1); 9]);
    assert_eq!(project.to_check(0), frames(1..5));
    assert!(project.objects[0].hard_to_follow);
    follow(&mut project, 0, &[Some(0.1), None]);
    assert_eq!(project.to_check(0), [1]);
    assert!(!project.objects[0].hard_to_follow);
}
