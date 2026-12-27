//! When to say what helps against a blur: only where an object that moved fast was lost.

use tracker_core::follow::{GIVE_UP, IF_BLURRED, Step, if_blurred_at_once};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::track::Miss;

const FRAMES: usize = 60;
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

/// Click in frame `start`, find the object at these places from there on, and then lose it.
/// `None` is a frame where it is missed.
fn follow(project: &mut Project, start: usize, places: &[Option<Point>]) {
    let run = project.objects[0].next_run();
    let gone = std::iter::repeat_n(&None, GIVE_UP);
    for (frame, place) in (start..).zip(places.iter().chain(gone)) {
        let found = place.ok_or(Miss::Unlike).map(|pixel| Mark {
            cov: Cov2::round(if frame == start { 0.0 } else { 0.05 }),
            run: Some(run),
            ..Mark::by_hand(frame as f64 / 30.0, pixel, RADIUS)
        });
        let step = Step {
            frame,
            found,
            end: FRAMES - 1,
            picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
            slid: None,
            block: None,
        };
        project.record(0, &step);
    }
}

/// So many radii from the middle of the picture, to the right and down.
fn at(right: f64, down: f64) -> Option<Point> {
    Some(Point::new(320.0 + right * RADIUS, 240.0 + down * RADIUS))
}

fn followed(places: &[Option<Point>]) -> Project {
    let mut project = empty();
    follow(&mut project, 0, places);
    project
}

/// Whether it is said where the object was lost after the last of these places.
fn says(places: &[Option<Point>]) -> bool {
    let said = followed(places).if_blurred(0, places.len(), Miss::Unlike);
    assert!(said.is_none_or(|words| words == IF_BLURRED));
    said.is_some()
}

#[test]
fn the_words_are_the_agreed_ones() {
    assert_eq!(
        IF_BLURRED,
        "If it is a blur here, film with more light, or at 60 pictures a second or more."
    );
}

#[test]
fn it_is_said_after_a_last_step_of_two_radii_in_any_direction() {
    for (step, is_fast) in [(1.9, false), (2.1, true)] {
        let slanted = step / 2f64.sqrt();
        for (right, down) in [
            (step, 0.0),
            (-step, 0.0),
            (0.0, step),
            (0.0, -step),
            (slanted, slanted),
        ] {
            let places = [at(0.0, 0.0), at(right, down)];
            assert_eq!(says(&places), is_fast, "{right}, {down}");
        }
    }
}

#[test]
fn only_the_last_step_counts() {
    assert!(!says(&[at(0.0, 0.0), at(0.0, 3.0), at(0.0, 4.0)]));
    assert!(says(&[at(0.0, 0.0), at(0.0, 1.0), at(0.0, 4.0)]));
}

#[test]
fn a_step_over_one_missed_frame_is_shared_between_two() {
    assert!(!says(&[at(0.0, 0.0), None, at(0.0, 3.8)]));
    assert!(says(&[at(0.0, 0.0), None, at(0.0, 4.2)]));
    // Over more than that, nobody knows how fast it was at the end.
    assert!(!says(&[at(0.0, 0.0), None, None, at(0.0, 30.0)]));
}

#[test]
fn one_place_alone_has_no_speed() {
    assert!(!says(&[at(0.0, 0.0)]));
}

#[test]
fn a_place_from_the_run_before_counts_if_it_is_near() {
    for (start, is_near) in [(3, true), (4, false)] {
        let mut project = followed(&[at(0.0, 0.0), at(0.0, 1.0)]);
        follow(&mut project, start, &[at(0.0, 20.0)]);
        let said = project.if_blurred(0, start + 1, Miss::Unlike);
        assert_eq!(said.is_some(), is_near, "from frame {start}");
    }
}

#[test]
fn the_size_is_that_of_the_clicked_circle() {
    let mut project = followed(&[at(0.0, 0.0), at(0.0, 1.0), at(0.0, 3.1)]);
    let last = project.objects[0].marks.get_mut(&2).unwrap();
    last.radius = 2.0 * RADIUS;
    assert!(project.if_blurred(0, 3, Miss::Unlike).is_some());
}

/// The user saw the object there, so what stopped the following is something else.
#[test]
fn places_put_by_hand_do_not_count() {
    let mut project = followed(&[at(0.0, 0.0)]);
    let by_hand = Mark::by_hand(1.0 / 30.0, at(0.0, 9.0).unwrap(), RADIUS);
    project.put(0, 1, by_hand);
    assert_eq!(project.if_blurred(0, 2, Miss::Unlike), None);
}

#[test]
fn it_is_said_only_where_the_object_was_not_made_out() {
    let project = followed(&[at(0.0, 0.0), at(0.0, 5.0)]);
    for (why, is_said) in [
        (Miss::Unlike, true),
        (Miss::Vague, true),
        (Miss::Edge, false),
        (Miss::Tied, false),
        (Miss::Ambiguous, false),
    ] {
        let said = project.if_blurred(0, 2, why);
        assert_eq!(said.is_some(), is_said, "{why:?}");
        let at_once = if_blurred_at_once(why);
        assert_eq!(
            at_once.is_some(),
            is_said,
            "{why:?} straight after the click"
        );
    }
    // Nor away from the place where it was lost.
    assert_eq!(project.if_blurred(0, 1, Miss::Unlike), None);
    assert_eq!(project.if_blurred(0, 5, Miss::Unlike), None);
    assert_eq!(project.if_blurred(0, 0, Miss::Unlike), None);
}
