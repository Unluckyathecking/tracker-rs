//! How many places to check were found right, and which ones to look at next.

use tracker_core::analysis::Analysis;
use tracker_core::export::{Graph, csv, svg};
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Checks, Clip, ENOUGH, FitChoice, Mark, Project, TrackedObject};
use tracker_core::table::Decimal;

const FRAMES: usize = 60;
/// The object moves further here than anywhere else, and in this order.
const FASTEST: [usize; ENOUGH + 1] = [40, 12, 13, 55, 31, 24];

fn time(frame: usize) -> f64 {
    frame as f64 / 30.0
}

/// Clicked in the first frame and followed in all others, which are to check.
fn followed() -> Project {
    let clip = Clip {
        name: "fall.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    let mut x = 20.0;
    for frame in 0..FRAMES {
        let rank = FASTEST.iter().position(|fast| *fast == frame);
        x += rank.map_or(2.0, |rank| 20.0 - rank as f64);
        let mark = Mark {
            cov: Cov2::round(if frame == 0 { 0.0 } else { 0.05 }),
            run: Some(0),
            ..Mark::by_hand(time(frame), Point::new(x, 100.0), 6.0)
        };
        project.put(0, frame, mark);
    }
    let ball = &mut project.objects[0];
    ball.to_check = (1..FRAMES).collect();
    ball.hard_to_follow = true;
    project
}

fn look_at(project: &Project) -> Vec<usize> {
    project.objects[0].look_at(project.checks(0), project.to_check(0))
}

fn by_hand(project: &mut Project, frame: usize) {
    let mark = project.objects[0].marks[&frame];
    let moved = Point::new(mark.pixel.x + 3.0, mark.pixel.y);
    project.put(0, frame, Mark::by_hand(mark.time, moved, mark.radius));
}

fn told(project: &Project) -> Option<String> {
    project.checks(0).told()
}

fn sorted(frames: &[usize]) -> Vec<usize> {
    let mut frames = frames.to_vec();
    frames.sort_unstable();
    frames
}

#[test]
fn the_places_where_it_moved_fastest_come_first() {
    let mut project = followed();
    assert_eq!(look_at(&project), sorted(&FASTEST[..ENOUGH]));
    // One that was looked at is not asked for again, nor is another in its place.
    project.confirm(0, &[FASTEST[0]]);
    assert_eq!(look_at(&project), sorted(&FASTEST[1..ENOUGH]));
}

/// After frames without a place it has had longer to get there.
#[test]
fn how_fast_it_moved_is_counted_from_one_picture_to_the_next() {
    let mut project = followed();
    let gone: Vec<usize> = (32..40).collect();
    project.remove(0, &gone);
    let fastest = look_at(&project);
    assert!(!fastest.contains(&40), "{fastest:?}");
    assert_eq!(fastest, sorted(&FASTEST[1..]));
}

#[test]
fn enough_right_in_a_row_make_the_warning_a_quiet_line() {
    let mut project = followed();
    for (k, frame) in FASTEST[..ENOUGH].iter().enumerate() {
        assert_eq!(told(&project), None, "after {k}");
        assert_eq!(look_at(&project).len(), ENOUGH - k);
        project.confirm(0, &[*frame]);
    }
    let quiet = "5 of 59 places checked. The others may still be wrong.";
    assert_eq!(told(&project).as_deref(), Some(quiet));
    assert!(project.checks(0).is_advice());
    assert_eq!(project.to_check(0).len(), FRAMES - 1 - ENOUGH);
    // Nothing is left to say once every one was looked at.
    assert_eq!(look_at(&project), project.to_check(0));
    project.confirm(0, &project.to_check(0));
    assert_eq!(told(&project), None);
}

/// The same place again says nothing new, and nor does one that needed no check.
#[test]
fn only_a_place_that_was_to_check_counts_and_only_once() {
    let mut project = followed();
    project.confirm(0, &[0, 7, 7, FRAMES + 5]);
    project.confirm(0, &[7]);
    let checks = project.checks(0);
    assert_eq!((checks.checked, checks.right_in_a_row), (1, 1));
    assert_eq!(project.checked(0), [7]);
}

type Change = fn(&mut Project);

#[test]
fn a_wrong_place_starts_the_count_again() {
    let wrong: [(&str, Change); 4] = [
        ("moved", |p| by_hand(p, 50)),
        ("taken away", |p| p.remove(0, &[50])),
        ("moved after all", |p| by_hand(p, FASTEST[0])),
        ("taken away after all", |p| p.remove(0, &[FASTEST[0]])),
    ];
    for (name, change) in wrong {
        let mut project = followed();
        project.confirm(0, &FASTEST[..ENOUGH]);
        assert!(told(&project).is_some());
        change(&mut project);
        assert_eq!(told(&project), None, "{name}");
        assert_eq!(look_at(&project).len(), ENOUGH, "{name}");
        assert!(!project.checked(0).contains(&50), "{name}");
        // As many again are needed, however many were right before.
        let next = look_at(&project);
        project.confirm(0, &next[1..]);
        assert_eq!(told(&project), None, "{name}");
        project.confirm(0, &next[..1]);
        assert!(told(&project).is_some(), "{name}");
    }
}

#[test]
fn a_place_that_was_never_in_doubt_does_not_start_the_count_again() {
    let mut project = followed();
    project.objects[0].to_check.remove(&50);
    project.confirm(0, &FASTEST[..ENOUGH]);
    by_hand(&mut project, 50);
    project.remove(0, &[0]);
    assert!(told(&project).is_some());
}

fn curve(from: usize, to: usize) -> FitChoice {
    FitChoice {
        axis: Axis::X,
        model: Model::Line,
        between: Some((time(from) - 0.001, time(to) + 0.001)),
    }
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

/// What was right elsewhere says nothing about the places behind a value.
#[test]
fn only_places_that_the_curve_uses_make_its_warning_quiet() {
    let mut project = followed();
    project.confirm(0, &FASTEST[..ENOUGH]);
    let analysis = analyse(&project);
    let all = analysis.unchecked(curve(0, FRAMES)).unwrap();
    assert!(all.starts_with("5 of 59 places checked."), "{all}");
    let part = curve(0, 20);
    let checks = analysis.checks(part);
    assert_eq!((checks.left, checks.checked), (18, 2));
    let told = analysis.unchecked(part).unwrap();
    assert!(told.starts_with("This object moved fast"), "{told}");
    // So these are the ones to look at.
    let left = analysis.to_check(part);
    assert_eq!(
        left,
        (1..=20)
            .filter(|k| ![12, 13].contains(k))
            .collect::<Vec<_>>()
    );
    let next = project.objects[0].look_at(checks, left);
    assert_eq!(next.len(), ENOUGH - 2);
    project.confirm(0, &next);
    let told = analyse(&project).unchecked(part).unwrap();
    assert!(told.starts_with("5 of 20 places checked."), "{told}");
}

#[test]
fn everything_written_says_how_many_were_checked() {
    let mut project = followed();
    project.confirm(0, &FASTEST[..ENOUGH]);
    let (analysis, quiet) = (
        analyse(&project),
        "5 of 59 places checked. The others may still be wrong.",
    );
    let table = analysis.table();
    let told = format!(
        "{quiet} Those not checked say yes under \"Check this place\". The uncertainty does not allow for that."
    );
    assert!(csv(&table, Decimal::Point).contains("Check this place"));
    assert!(analysis.csv().contains("5 of 59 places checked."));
    assert!(analysis.about_uncertainties().ends_with(&told));
    let (graph, _) = Graph::of_fit(&analysis, curve(0, FRAMES), Decimal::Point).unwrap();
    let drawn = svg(&table, &graph, Decimal::Point).unwrap();
    assert!(drawn.contains("Note: 5 of 59 places checked."), "{drawn}");
    assert!(!drawn.contains("moved fast"));
}

/// A file can say anything, but only places that were checked count.
#[test]
fn a_count_from_a_file_is_not_enough_by_itself() {
    let mut project = followed();
    project.objects[0].right_in_a_row = usize::MAX;
    assert_eq!(told(&project), None);
    project.confirm(0, &[1]);
    let checks: Checks = project.checks(0);
    assert_eq!((checks.checked, checks.right_in_a_row), (1, usize::MAX));
    assert!(!checks.are_enough());
}
