//! Speeds on each side of a bounce that the user has confirmed.

#[allow(dead_code, reason = "not every test needs all of it")]
mod throw;

use throw::{Coverage, G, HEIGHT, analyse, error, linked_errors, place, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{FitChoice, MOST_BOUNCES, Mark, Project};
use tracker_core::synth::Noise;

/// The share of its speed that the ball keeps.
const KEPT: f64 = 0.7;

/// Height and speed upwards of a ball that bounces at `hit`, on its way down.
fn height(t: f64, hit: f64) -> (f64, f64) {
    if t < hit {
        return (place(t).y, 1275.0 - G * t);
    }
    let (after, up) = (t - hit, KEPT * (G * hit - 1275.0));
    (
        place(hit).y + up * after - G * after * after / 2.0,
        up - G * after,
    )
}

/// Followed from one click, through a bounce.
fn bounced(hit: f64, rng: &mut Noise) -> Project {
    bounced_linked(hit, 0.0, rng)
}

/// As [`bounced`], with this correlation between the errors of neighbouring frames.
fn bounced_linked(hit: f64, link: f64, rng: &mut Noise) -> Project {
    let click = error(rng, throw::CLICK);
    let errors = linked_errors(60, link, rng);
    let marks = (10..70).zip(errors).map(|(frame, off)| {
        let t = time(frame);
        let real = Point::new(place(t).x, 480.0 - height(t, hit).0);
        let mark = Mark {
            cov: Cov2::round(0.02),
            run: Some(0),
            ..Mark::by_hand(t, real + click + off, 14.0)
        };
        (frame, mark)
    });
    project(marks)
}

const RUNS: usize = 600;

/// Anywhere between two frames.
fn hit(run: usize) -> f64 {
    0.65 + 0.1 * run as f64 / RUNS as f64
}

/// The first frame after it.
fn after(hit: f64) -> usize {
    (0..100).find(|frame| time(*frame) >= hit).unwrap()
}

#[test]
fn speeds_beside_a_bounce_are_right_once_it_is_marked() {
    for link in [0.0, 0.85] {
        let mut rng = Noise::new(31);
        let (mut smoothed, mut split) = (Coverage::default(), Coverage::default());
        for run in 0..RUNS {
            let hit = hit(run);
            let mut project = bounced_linked(hit, link, &mut rng);
            for speeds in [&mut smoothed, &mut split] {
                let analysis = analyse(&project);
                let beside = |frame: usize| (after(hit) - 3..after(hit) + 3).contains(&frame);
                for row in analysis.rows.iter().filter(|row| beside(row.frame)) {
                    let truth = height(time(row.frame), hit).1;
                    speeds.add(analysis.value(row, Quantity::Vy).unwrap(), truth);
                }
                project.objects[0].bounces = [after(hit)].into();
            }
        }
        split.check_followed(&format!("speed beside a marked bounce, link {link}"));
        // Otherwise this test would prove nothing.
        let smoothed = smoothed.share(&format!("speed smoothed across a bounce, link {link}"));
        assert!(smoothed < 0.5);
    }
}

/// Nobody can tell from the picture between which two frames it was.
#[test]
fn the_points_place_a_bounce_that_was_seen_a_frame_or_so_away() {
    let mut rng = Noise::new(32);
    let mut right = 0;
    for run in 0..RUNS {
        let hit = hit(run);
        let analysis = analyse(&bounced(hit, &mut rng));
        let seen = after(hit) + run % 3 - 1;
        let found = analysis.bounce_near(seen).unwrap();
        assert!(found.abs_diff(after(hit)) <= 1, "{found} for {hit}");
        right += usize::from(found == after(hit));
    }
    println!("PASSMARK bounces put between the right frames: {right} of {RUNS}");
    assert!(right > RUNS * 9 / 10, "{right}");
}

#[test]
fn a_bounce_with_too_few_points_beside_it_is_put_where_it_was_seen() {
    let mut project = bounced(0.7, &mut Noise::new(33));
    project.objects[0]
        .marks
        .retain(|frame, _| (40..46).contains(frame));
    let near = |frame| analyse(&project).bounce_near(frame);
    assert_eq!((near(43), near(40), near(46)), (Some(43), Some(41), None));
    project.objects[0].marks.clear();
    assert_eq!(analyse(&project).bounce_near(43), None);
}

#[test]
fn a_bounce_is_told_and_so_is_a_curve_across_it() {
    let hit = 0.7;
    let mut project = bounced(hit, &mut Noise::new(34));
    let told = |project: &Project, choice: FitChoice| {
        let analysis = analyse(project);
        let across = analysis.fit_with_notes(choice).unwrap().1;
        let across = across
            .iter()
            .any(|note| note.contains("goes across a bounce"));
        (
            analysis
                .notes
                .join(" ")
                .contains("a bounce just before frame 42"),
            across,
        )
    };
    assert_eq!(told(&project, HEIGHT), (false, false));
    project.objects[0].bounces = [42].into();
    assert_eq!(told(&project, HEIGHT), (true, true));
    for between in [(time(10), time(41)), (time(42), time(69))] {
        let side = FitChoice {
            model: Model::Parabola,
            between: Some(between),
            ..HEIGHT
        };
        assert_eq!(told(&project, side), (true, false));
        let analysis = analyse(&project);
        let g = analysis.fit(side).unwrap().parameters[2];
        assert!((g.value + G).abs() < 4.0 * g.sigma, "{g:?}");
    }
}

/// Such as one from before the points were taken away.
#[test]
fn a_bounce_outside_the_points_changes_nothing() {
    let mut project = bounced(0.7, &mut Noise::new(35));
    let before = analyse(&project);
    project.objects[0].bounces = [3, 10, 70, 99].into();
    assert_eq!(analyse(&project), before);
}

#[test]
fn no_gap_is_filled_across_a_bounce_or_from_beyond_it() {
    let filled = |bounce: usize| {
        let mut project = bounced(0.7, &mut Noise::new(36));
        project.objects[0].bounces = [42, bounce].into();
        project.objects[0]
            .marks
            .retain(|frame, _| !(50..53).contains(frame));
        let analysis = analyse(&project);
        let gap = analysis.gaps[0];
        analysis.estimate(&project, &project.objects[0], &gap, time)
    };
    for bounce in [50, 53] {
        assert!(filled(bounce).unwrap_err().contains("a bounce in this gap"));
    }
    // Six points are left on the near side.
    let points = filled(44).unwrap().points;
    for point in &points {
        let real = 480.0 - height(time(point.frame), 0.7).0;
        assert!((point.pixel.y - real).abs() < 2.5, "{point:?}");
    }
    // Four are too few.
    assert!(filled(46).unwrap_err().contains("at least 6"));
}

/// Each one is drawn, and a file can hold anything.
#[test]
fn a_file_with_absurdly_many_bounces_is_refused() {
    let mut project = bounced(0.7, &mut Noise::new(37));
    project.clip.frames = 10 * MOST_BOUNCES;
    project.objects[0].bounces = (1..=MOST_BOUNCES).collect();
    assert!(project.to_bytes().is_ok());
    project.objects[0].bounces.insert(MOST_BOUNCES + 1);
    assert!(project.to_bytes().is_err());
}
