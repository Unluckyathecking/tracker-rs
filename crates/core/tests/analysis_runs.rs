//! Whether the stated uncertainties hold when an object is clicked again.

mod throw;

use throw::{
    CLICK, Coverage, G, HEIGHT, analyse, error, follow_linked, mark, place, project, time,
};
use tracker_core::analysis::{Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, ClipRange, FitChoice, Mark, Project};
use tracker_core::synth::Noise;

/// Tracking whose errors have nothing to do with each other.
fn follow(frames: std::ops::Range<usize>, run: u32, rng: &mut Noise) -> Vec<(usize, Mark)> {
    follow_linked(frames, run, 0.0, rng)
}

#[test]
fn g_is_right_after_carrying_on_from_a_second_click() {
    let mut rng = Noise::new(21);
    let (mut held, mut mistaken) = (Coverage::default(), Coverage::default());
    for _ in 0..1000 {
        let first = follow(0..45, 0, &mut rng);
        // Further off than most clicks are, so that it matters which run it is in.
        let second = moved(follow(45..60, 1, &mut rng), 2.0);
        let marks: Vec<(usize, Mark)> = [first, second].concat();
        held.add(
            analyse(&project(marks.clone()))
                .fit(HEIGHT)
                .unwrap()
                .parameters[2],
            -G,
        );
        // What happens if the second click is taken for part of the first run.
        let as_one = marks.into_iter().map(|(frame, mark)| {
            let run = Some(0);
            (frame, Mark { run, ..mark })
        });
        mistaken.add(
            analyse(&project(as_one)).fit(HEIGHT).unwrap().parameters[2],
            -G,
        );
    }
    held.check_followed("g across two runs");
    // Otherwise this test would prove nothing.
    assert!(mistaken.share("g if they were one run") < 0.3);
}

#[test]
fn every_kind_of_run_gives_honest_speeds_accelerations_and_places() {
    let mut rng = Noise::new(22);
    // Speed and acceleration by run, then places.
    let names = ["long", "short", "last"];
    let mut slopes: [[Coverage; 2]; 3] = Default::default();
    let mut places: [Coverage; 3] = Default::default();
    for _ in 0..1500 {
        let first = follow(0..30, 0, &mut rng);
        let second = follow(30..34, 1, &mut rng);
        let third = follow(36..56, 2, &mut rng);
        let analysis = analyse(&project([first, second, third].concat()));
        for row in &analysis.rows {
            let run = row.run.unwrap() as usize;
            let t = time(row.frame);
            let get = |q| analysis.value(row, q).unwrap();
            slopes[run][0].add(get(Quantity::Vy), 1275.0 - G * t);
            slopes[run][1].add(get(Quantity::Ay), -G);
        }
        // One place from each.
        for (k, frame) in [20, 32, 45].into_iter().enumerate() {
            let row = analysis.rows.iter().find(|r| r.frame == frame).unwrap();
            let truth = place(time(frame)).x;
            places[k].add(analysis.value(row, Quantity::X).unwrap(), truth);
        }
    }
    for k in 0..3 {
        slopes[k][0].check_followed(&format!("speed in the {} run", names[k]));
        slopes[k][1].check_followed(&format!("acceleration in the {} run", names[k]));
        places[k].check_followed(&format!("place in the {} run", names[k]));
    }
}

/// `marks`, moved down by some pixels.
fn moved(marks: Vec<(usize, Mark)>, by: f64) -> Vec<(usize, Mark)> {
    let shift = |(frame, mark): (usize, Mark)| {
        let pixel = mark.pixel + Point::new(0.0, by);
        (frame, Mark { pixel, ..mark })
    };
    marks.into_iter().map(shift).collect()
}

fn told(project: &Project, choice: FitChoice) -> Vec<String> {
    analyse(project).fit_with_notes(choice).unwrap().1
}

#[test]
fn an_object_that_moved_between_two_clicks_is_mentioned_but_a_poor_click_is_not() {
    let mut rng = Noise::new(5);
    let mut count = |by: f64| {
        let share = |_| {
            let first = follow(0..40, 0, &mut rng);
            let second = follow(40..60, 1, &mut rng);
            let notes = told(&project([first, moved(second, by)].concat()), HEIGHT);
            let right = |n: &String| n.starts_with("The points from frame 40 to 59 lie ");
            assert!(notes.iter().all(right), "{notes:?}");
            notes.len()
        };
        (0..400).map(share).sum::<usize>()
    };
    // Two clicks differ by more than 3.4 pixels 3 times in 1000.
    assert!(count(0.0) <= 6);
    assert!(count(8.0) >= 390);
}

#[test]
fn a_note_names_the_points_that_were_fitted() {
    let mut rng = Noise::new(6);
    let first = follow(0..40, 0, &mut rng);
    let second = follow(40..60, 1, &mut rng);
    let mut project = project([first, moved(second, 9.0)].concat());
    // Neither the click nor the end is used, for two reasons.
    project.objects[0].left_out = [40].into();
    let choice = |axis, to| FitChoice {
        axis,
        between: Some((0.0, time(to))),
        ..HEIGHT
    };
    let notes = told(&project, choice(Axis::Y, 55));
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].starts_with("The points from frame 41 to 55 lie "),
        "{notes:?}"
    );
    assert!(notes[0].ends_with(
        "px off the curve, more than small errors in clicking would cause. Try another curve, \
         or check that every click was on the same part of the object."
    ));
    // The object moved neither sideways nor in the first part.
    assert_eq!(told(&project, choice(Axis::X, 55)), [""; 0]);
    assert_eq!(told(&project, choice(Axis::Y, 39)), [""; 0]);
}

#[test]
fn a_note_does_not_say_that_tracked_points_were_placed_by_hand() {
    let mut rng = Noise::new(8);
    let first = follow(0..40, 0, &mut rng);
    // One is used from each of these runs.
    let alone = [45, 50, 55].map(|k| moved(follow(k - 1..k + 1, k as u32, &mut rng), 9.0));
    let by_hand = [45, 50, 55].map(|k| mark(k, Point::new(0.0, 9.0), CLICK, None));
    let mut separate = project([first.clone(), alone.concat()].concat());
    separate.objects[0].left_out = [44, 49, 54].into();
    let notes = told(&separate, HEIGHT);
    assert!(
        notes[0].starts_with("The separate points from frame 45 to 55 lie"),
        "{notes:?}"
    );
    let notes = told(&project([first, by_hand.to_vec()].concat()), HEIGHT);
    assert!(
        notes[0].starts_with("The points placed by hand from frame 45 to 55 lie"),
        "{notes:?}"
    );
}

#[test]
fn a_small_distance_has_one_pair_of_brackets() {
    let mut rng = Noise::new(9);
    let first = follow(0..40, 0, &mut rng);
    let second = follow(40..60, 1, &mut rng);
    let mut project = project([first, moved(second, 9.0)].concat());
    for length in [1.0, 0.01] {
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(0.0, 0.0),
            b: Point::new(400.0, 0.0),
            length,
        });
        let notes = told(&project, HEIGHT);
        assert!(notes[0].contains(" m off the curve"), "{notes:?}");
        assert!(
            !notes[0].contains("((") && !notes[0].contains("))"),
            "{notes:?}"
        );
    }
}

#[test]
fn a_curve_says_how_well_its_height_is_known() {
    let mut rng = Noise::new(23);
    let mut held: [Coverage; 3] = Default::default();
    for _ in 0..1000 {
        // The curve goes through the longer run.
        let first = follow(0..12, 0, &mut rng);
        let second = follow(12..60, 1, &mut rng);
        let found = analyse(&project([first, second].concat()));
        let truth = [80.0, 1275.0, -G];
        for (k, p) in found.fit(HEIGHT).unwrap().parameters.iter().enumerate() {
            held[k].add(*p, truth[k]);
        }
    }
    for (coverage, name) in held.iter().zip(["height", "speed", "g"]) {
        coverage.check_followed(&format!("{name} from the longer run"));
    }
}

#[test]
fn places_put_by_hand_are_judged_by_themselves() {
    // Links between the errors of neighbouring frames, which must not make clicks look better.
    for link in [0.0, 0.45, 0.85] {
        let mut rng = Noise::new(24);
        let mut held: [Coverage; 3] = Default::default();
        for _ in 0..1000 {
            let tracked = follow_linked(0..30, 0, link, &mut rng);
            // A click that nothing was followed from is no better than any other.
            let by_hand = (30..60).step_by(2).map(|frame| {
                let run = (frame % 4 == 0).then_some(frame as u32);
                let sigma = if run.is_some() { 0.0 } else { CLICK };
                mark(frame, error(&mut rng, CLICK), sigma, run)
            });
            let marks: Vec<(usize, Mark)> = tracked.into_iter().chain(by_hand).collect();
            let analysis = analyse(&project(marks.clone()));
            held[0].add(analysis.fit(HEIGHT).unwrap().parameters[2], -G);
            let row = analysis.rows.iter().find(|row| row.frame == 44).unwrap();
            held[1].add(
                analysis.value(row, Quantity::Vy).unwrap(),
                1275.0 - G * time(44),
            );
            let alone = analyse(&project(marks.into_iter().skip(30)));
            held[2].add(alone.fit(HEIGHT).unwrap().parameters[2], -G);
        }
        held[0].check_followed(&format!("g from tracking, link {link}, and places by hand"));
        held[1].check("speed from places by hand");
        held[2].check("g from places by hand alone");
    }
}

#[test]
fn a_tracked_place_left_alone_is_no_better_than_its_click() {
    let mut rng = Noise::new(26);
    let mut held: [Coverage; 4] = Default::default();
    for _ in 0..1500 {
        let runs = (0..8).flat_map(|k| follow(10 * k..10 * k + 10, k as u32, &mut rng));
        let mut project = project(runs.collect::<Vec<_>>());
        // Using every tenth frame leaves one place from each click.
        for (end, places) in [(35, 4), (75, 8)] {
            project.range = Some(ClipRange {
                start: 5,
                end,
                step: 10.try_into().unwrap(),
            });
            let analysis = analyse(&project);
            assert_eq!(analysis.rows.len(), places);
            let g = analysis.fit(HEIGHT).unwrap().parameters[2];
            if places == 8 {
                held[1].add(g, -G);
                continue;
            }
            held[3].add(g, -G);
            for row in &analysis.rows {
                let speed = analysis.value(row, Quantity::Vy).unwrap();
                held[0].add(speed, 1275.0 - G * time(row.frame));
            }
        }
        // The same when all but three marks from three runs are left out.
        project.range = None;
        project.objects[0].left_out = (0..80).filter(|k| ![3, 18, 31].contains(k)).collect();
        let analysis = analyse(&project);
        let speed = analysis.value(&analysis.rows[1], Quantity::Vy).unwrap();
        held[2].add(speed, 1275.0 - G * time(18));
    }
    held[0].check("speed from every tenth frame");
    held[1].check("g from every tenth frame");
    held[2].check("speed from three marks left in");
    held[3].check("g from four marks");
}

#[test]
fn a_file_full_of_runs_is_still_quick() {
    let mut rng = Noise::new(25);
    let marks: Vec<(usize, Mark)> = (0..20_000)
        .map(|k| mark(k, error(&mut rng, CLICK), 0.0, Some(k as u32 / 2)))
        .collect();
    let mut project = project([]);
    project.clip.frames = 20_000;
    project.objects[0].marks = marks.into_iter().collect();
    let began = std::time::Instant::now();
    let analysis = analyse(&project);
    let rows: Vec<&Row> = analysis.rows.iter().collect();
    assert_eq!(rows.len(), 20_000);
    assert!(analysis.fit(HEIGHT).is_ok());
    println!("10,000 runs in {:.2} s", began.elapsed().as_secs_f64());
    assert!(began.elapsed().as_secs() < 20);
}
