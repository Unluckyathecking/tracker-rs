//! What a moving camera can do to the fixed points, and what is said of it.

mod moved;

use moved::{By, Film, HEIGHT, How, Marked, Moves, WIDTH, filmed, spots, two};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::geom::Point;
use tracker_core::project::{FixedPoint, Project};
use tracker_core::synth::Noise;

const MOVES: [Moves; 4] = [Moves::Still, Moves::Shake, Moves::Pan, Moves::Zoom];

fn how(moves: Moves, fixed: By, count: usize) -> How {
    How {
        moves,
        rate: 30.0,
        seconds: 1.0,
        object: By::Following,
        fixed,
        count,
    }
}

fn analysed(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn says(analysis: &Analysis, text: &str) -> bool {
    analysis.notes.iter().any(|note| note.contains(text))
}

const NOT_USED: &str = "not used";
const DISAGREE: &str = "do not move together";

#[test]
fn good_points_are_hardly_ever_doubted() {
    let (mut doubted, mut all) = (0, 0);
    for seed in 5000..5060 {
        for moves in MOVES {
            for fixed in [By::Following, By::Hand] {
                let clip = filmed(&mut Noise::new(seed), &how(moves, fixed, 5));
                let analysis = analysed(&clip.project);
                all += 1;
                let is_doubted = says(&analysis, NOT_USED)
                    || says(&analysis, DISAGREE)
                    || says(&analysis, "do not agree");
                doubted += usize::from(is_doubted);
            }
        }
    }
    println!("{doubted} of {all}");
    assert!(doubted * 50 <= all, "{doubted} of {all}");
}

/// One of the points is on something that does not stand still.
#[test]
fn a_point_that_moves_is_named() {
    let (mut named, mut warned, mut all) = (0, 0, 0);
    for seed in 5100..5140 {
        for moves in [Moves::Still, Moves::Shake, Moves::Zoom] {
            for fixed in [By::Following, By::Hand] {
                let noise = &mut Noise::new(seed);
                let Marked {
                    film, mut project, ..
                } = filmed(noise, &how(moves, fixed, 4));
                let at = spots(noise, 4, moves)[1];
                // It creeps by 30 pixels in the clip.
                let points = &mut project.camera.as_mut().unwrap().points;
                points[1] = FixedPoint {
                    marks: film.marks(noise, fixed, 0, 1.0, false, |t| {
                        at + Point::new(18.0, -24.0) * t
                    }),
                };
                let analysis = analysed(&project);
                all += 1;
                named += usize::from(says(&analysis, "Fixed point 2 does not move"));
                warned += usize::from(says(&analysis, NOT_USED) || says(&analysis, DISAGREE));
            }
        }
    }
    println!("named {named}, warned {warned} of {all}");
    assert_eq!(warned, all);
    assert!(10 * named >= 9 * all, "{named} of {all}");
}

/// A camera that is carried along by a tenth of the distance to the motion, past points at
/// several distances.
#[test]
fn a_camera_that_walks_is_warned_of() {
    let (mut warned, mut all) = (0, 0);
    for seed in 5200..5240 {
        for fixed in [By::Following, By::Hand] {
            for count in [3, 4, 6] {
                let noise = &mut Noise::new(seed);
                let mut film = Film::new(noise, Moves::Shake, 30.0, 30);
                for (k, look) in film.looks.iter_mut().enumerate() {
                    look.carried = 0.1 * k as f64 / 29.0;
                }
                let Marked { mut project, .. } = filmed(noise, &how(Moves::Shake, fixed, count));
                let points = spots(noise, count, Moves::Shake).into_iter().enumerate();
                let points = points.map(|(k, at)| FixedPoint {
                    marks: film.marks(noise, fixed, 0, 1.0 + 0.4 * k as f64, false, |_| at),
                });
                let points = points.collect();
                let camera = project.camera.as_mut().unwrap();
                (camera.points, camera.frame) = (points, film.chosen);
                let analysis = analysed(&project);
                all += 1;
                warned += usize::from(says(&analysis, NOT_USED) || says(&analysis, DISAGREE));
            }
        }
    }
    println!("{warned} of {all}");
    assert!(100 * warned >= 95 * all, "{warned} of {all}");
}

#[test]
fn no_place_is_guessed_where_the_points_are_out_of_sight() {
    for fixed in [By::Following, By::Hand] {
        let mut clip = filmed(&mut Noise::new(5300), &how(Moves::Shake, fixed, 3));
        clip.project.camera.as_mut().unwrap().frame = 0;
        let whole = analysed(&clip.project);
        assert_eq!(whole.rows.len(), 30);
        let points = &mut clip.project.camera.as_mut().unwrap().points;
        // From frame 20 only one is left, and between 10 and 13 none.
        for point in &mut points[1..] {
            point.marks.retain(|frame, _| *frame < 20);
        }
        for point in points {
            point.marks.retain(|frame, _| !(10..13).contains(frame));
        }
        let analysis = analysed(&clip.project);
        let frames: Vec<usize> = analysis.rows.iter().map(|row| row.frame).collect();
        let known: Vec<usize> = (0..10).chain(13..20).collect();
        assert_eq!(frames, known);
        assert!(
            says(&analysis, "13 places have no result"),
            "{:#?}",
            analysis.notes
        );
        assert!(says(&analysis, "Fixed point 3 was not seen after frame 19"));
        // The first thing to read, and it is no small matter.
        assert!(
            analysis.notes[0].contains("no result"),
            "{:#?}",
            analysis.notes
        );
    }
}

/// The length and the axes can be set in different frames, and mean the same as in one.
#[test]
fn axes_are_taken_back_from_the_frame_they_were_set_in() {
    let (mut within, mut all) = (0, 0);
    for seed in 5400..5500 {
        for moves in [Moves::Shake, Moves::Pan, Moves::Zoom] {
            let noise = &mut Noise::new(seed);
            let Marked {
                film,
                throw,
                mut project,
            } = filmed(noise, &how(moves, By::Following, 6));
            // On the wall at this place, and along a line that leans.
            let (zero, lean) = (Point::new(900.0, 600.0), 0.3f64);
            let along = zero + Point::new(lean.cos(), -lean.sin()) * 100.0;
            let camera = project.camera.as_mut().unwrap();
            let set_in = (0..film.looks.len())
                .find(|frame| {
                    let seen = |point: &&FixedPoint| point.marks.contains_key(frame);
                    *frame != film.chosen && camera.points.iter().filter(seen).count() > 2
                })
                .unwrap();
            camera.axes_set_in(set_in);
            assert_eq!(camera.axes_in, Some(set_in));
            let [at, to] = [zero, along].map(|place| film.seen(set_in, place, 1.0));
            project.calibration.origin = Some(at);
            project.calibration.angle = -(to - at).y.atan2((to - at).x);
            let analysis = analysed(&project);
            for row in &analysis.rows {
                let place = throw.pixel(row.video_time) - zero;
                let metres = Point::new(place.x, -place.y) * (1.0 / moved::METRE);
                let (sin, cos) = lean.sin_cos();
                let truth = [
                    metres.x * cos + metres.y * sin,
                    metres.y * cos - metres.x * sin,
                ];
                for (quantity, truth) in [Quantity::X, Quantity::Y].into_iter().zip(truth) {
                    let found = analysis.value(row, quantity).unwrap();
                    all += 1;
                    within += usize::from((found.value - truth).abs() <= 1.96 * found.sigma);
                }
            }
        }
    }
    let share = within as f64 / all as f64;
    println!("{share:.3}");
    assert!(share >= 0.93, "{share}");
}

/// What is told of the camera itself has its uncertainty too.
#[test]
fn the_shift_turn_and_size_are_as_good_as_they_say() {
    let mut within = [0; 4];
    let mut all = 0;
    for seed in 5500..5600 {
        for moves in MOVES {
            for fixed in [By::Following, By::Hand] {
                let clip = filmed(&mut Noise::new(seed), &how(moves, fixed, 5));
                let steady = clip.project.steady().unwrap().unwrap();
                let film = &clip.film;
                let middle = Point::new(WIDTH / 2.0, HEIGHT / 2.0);
                for frame in steady.frames().filter(|frame| *frame != film.chosen) {
                    let found = steady.change(frame).unwrap();
                    let shift = film.seen(frame, middle, 1.0) - middle;
                    let roll = film.looks[frame].angles[2] - film.looks[film.chosen].angles[2];
                    let off = [
                        found.shift.x - shift.x,
                        found.shift.y - shift.y,
                        found.turn + roll,
                        found.size - film.size(frame),
                    ];
                    all += 1;
                    for k in 0..4 {
                        let sigma = found.cov[(k, k)].sqrt();
                        within[k] += usize::from(off[k].abs() <= 1.96 * sigma);
                    }
                }
            }
        }
    }
    let shares = within.map(|n| n as f64 / all as f64);
    println!("{shares:.3?}");
    // The roll of the model is about another axis for a frame that is turned far away, which
    // this comparison does not follow. All else counts.
    assert!(shares.iter().all(|share| *share >= 0.93), "{shares:.3?}");
}

/// Of the points themselves, two in one place say nothing about a turn.
#[test]
fn too_few_points_are_refused_in_words() {
    let clip = filmed(&mut Noise::new(5601), &how(Moves::Shake, By::Following, 3));
    let refused = |change: &dyn Fn(&mut Project)| {
        let mut project = clip.project.clone();
        change(&mut project);
        project
            .analyse(&project.objects[0])
            .unwrap_err()
            .to_string()
    };
    let one = refused(&|p| p.camera.as_mut().unwrap().points.truncate(1));
    assert!(one.contains("at least two"), "{one}");
    let chosen = clip.film.chosen;
    let unseen = refused(&|p| {
        for point in &mut p.camera.as_mut().unwrap().points[1..] {
            point.marks.remove(&chosen);
        }
    });
    assert!(unseen.contains(&format!("frame {chosen}")), "{unseen}");
    let same = refused(&|p| {
        let points = &mut p.camera.as_mut().unwrap().points;
        points[1] = points[0].clone();
        points[2] = points[0].clone();
    });
    assert_eq!(same, unseen);
    let axes = refused(&|p| {
        p.calibration.origin = Some(two(&mut Noise::new(1), 5.0));
        let camera = p.camera.as_mut().unwrap();
        let other = (chosen + 1) % 30;
        camera.axes_set_in(other);
        for point in &mut camera.points {
            point.marks.remove(&other);
        }
    });
    assert!(axes.contains("axes"), "{axes}");
    let bent = refused(&|p| p.calibration.lens.bulge = 0.01);
    assert!(bent.contains("straight edge"), "{bent}");
}

/// What works on the picture alone would be wrong, so it says so.
#[test]
fn nothing_measures_on_the_picture_as_if_it_had_stood_still() {
    let mut project = filmed(&mut Noise::new(5602), &how(Moves::Pan, By::Hand, 4)).project;
    let why = project.mapping().unwrap_err().to_string();
    assert!(why.contains("camera moved"), "{why}");
    assert!(tracker_core::measure::Ruler::new(&project).is_err());
    assert!(analysed(&project).scale_error.is_infinite());
    // Without a single point there is nothing to take out. That is all that is new.
    project.camera.as_mut().unwrap().points.clear();
    let plain = Project {
        camera: None,
        ..project.clone()
    };
    let (left_in, plain) = (analysed(&project), analysed(&plain));
    assert_eq!(left_in.rows, plain.rows);
    assert_eq!(left_in.notes[1..], plain.notes);
}

/// A second click on a fixed point takes a little other spot on it. That is no motion.
#[test]
fn a_point_can_be_clicked_again() {
    let (mut within, mut all) = (0, 0);
    for seed in 5800..5920 {
        let noise = &mut Noise::new(seed);
        let Marked {
            film,
            throw,
            mut project,
        } = filmed(noise, &how(Moves::Shake, By::Following, 3));
        let at = spots(noise, 3, Moves::Shake);
        let points = &mut project.camera.as_mut().unwrap().points;
        for (point, at) in points.iter_mut().zip(at) {
            let first = film.marks(noise, By::Following, 0, 1.0, false, |_| at);
            let again = at + two(noise, moved::CLICK);
            let second = film.marks(noise, By::Following, 1, 1.0, false, |_| again);
            point.marks = first.into_iter().filter(|(k, _)| *k < 15).collect();
            point
                .marks
                .extend(second.into_iter().filter(|(k, _)| *k >= 15));
        }
        let analysis = analysed(&project);
        assert!(!says(&analysis, DISAGREE), "{:#?}", analysis.notes);
        let start = throw.at(analysis.rows[0].video_time)[0];
        for row in &analysis.rows[1..] {
            let truth = throw.at(row.video_time);
            let place = truth[0] - start;
            let numbers = [
                (Quantity::X, place.x),
                (Quantity::Y, place.y),
                (Quantity::Vx, truth[1].x),
                (Quantity::Vy, truth[1].y),
            ];
            for (quantity, truth) in numbers {
                let found = analysis.value(row, quantity).unwrap();
                all += 1;
                within += usize::from((found.value - truth).abs() <= 1.96 * found.sigma);
            }
        }
    }
    let share = within as f64 / all as f64;
    println!("{share:.3}");
    assert!(share >= 0.93, "{share}");
}

/// In a pan things come into view and go again. Two are seen throughout, one in the first half
/// and one in the second.
fn come_and_go(noise: &mut Noise, fixed: By, creeps: f64) -> Marked {
    let mut clip = filmed(noise, &how(Moves::Shake, fixed, 4));
    let at = spots(noise, 4, Moves::Shake);
    let way = Point::new(0.6, -0.8) * creeps;
    let marks = |noise: &mut Noise, k: usize| {
        let place = |t: f64| at[k] + if k == 3 { way * t } else { Point::default() };
        let mut marks = clip.film.marks(noise, fixed, 0, 1.0, false, place);
        marks.retain(|frame, _| match k {
            2 => *frame < 15,
            3 => *frame >= 15,
            _ => true,
        });
        FixedPoint { marks }
    };
    let points = (0..4).map(|k| marks(noise, k)).collect();
    clip.project.camera.as_mut().unwrap().points = points;
    clip
}

#[test]
fn the_right_one_is_named_among_points_that_come_and_go() {
    let (mut named, mut wrong, mut all) = (0, 0, 0);
    for seed in 5800..5820 {
        for fixed in [By::Following, By::Hand] {
            // About 70 pixels while it is seen.
            let clip = come_and_go(&mut Noise::new(seed), fixed, 140.0);
            let analysis = analysed(&clip.project);
            all += 1;
            named += usize::from(says(&analysis, "Fixed point 4 does not move"));
            let others = [1, 2, 3].map(|k| format!("Fixed point {k} does not move"));
            wrong += usize::from(others.iter().any(|told| says(&analysis, told)));
        }
    }
    println!("named {named}, wrong {wrong} of {all}");
    assert_eq!(wrong, 0);
    assert!(10 * named >= 9 * all, "{named} of {all}");
}

#[test]
fn good_points_can_come_and_go() {
    let (mut doubted, mut within, mut all, mut clips) = (0, 0, 0, 0);
    for seed in 5820..5880 {
        for fixed in [By::Following, By::Hand] {
            let clip = come_and_go(&mut Noise::new(seed), fixed, 0.0);
            let analysis = analysed(&clip.project);
            clips += 1;
            doubted += usize::from(says(&analysis, NOT_USED) || says(&analysis, DISAGREE));
            for row in &analysis.rows {
                let [_, truth, _] = clip.throw.at(row.video_time);
                for (quantity, truth) in [(Quantity::Vx, truth.x), (Quantity::Vy, truth.y)] {
                    let Some(found) = analysis.value(row, quantity) else {
                        continue;
                    };
                    all += 1;
                    within += usize::from((found.value - truth).abs() <= 1.96 * found.sigma);
                }
            }
        }
    }
    println!("doubted {doubted} of {clips}, {within} of {all}");
    assert!(50 * doubted <= clips, "{doubted} of {clips}");
    assert!(100 * within >= 93 * all, "{within} of {all}");
}

/// The first click may be in the chosen frame, and nobody has drawn a length yet.
#[test]
fn without_a_length_every_uncertainty_is_a_number() {
    let clip = filmed(&mut Noise::new(5900), &how(Moves::Shake, By::Following, 4));
    let mut project = clip.project;
    project.calibration.scale = None;
    let chosen = project.camera.as_ref().unwrap().frame;
    let mut one = project.clone();
    one.objects[0].marks.retain(|frame, _| *frame == chosen);
    assert_eq!(one.objects[0].marks.len(), 1);
    for project in [project, one] {
        let analysis = analysed(&project);
        assert!(!analysis.rows.is_empty());
        for row in &analysis.rows {
            for quantity in Quantity::ALL {
                if let Some(found) = analysis.value(row, quantity) {
                    assert!(found.sigma.is_finite(), "{quantity:?} {found:?}");
                }
            }
        }
    }
}

/// A fifth point in two frames, 50 pixels apart, and in one where it is alone.
#[test]
fn one_bad_point_does_not_lose_the_clip() {
    let noise = &mut Noise::new(5901);
    let mut clip = filmed(noise, &how(Moves::Shake, By::Following, 4));
    let film = &clip.film;
    let camera = clip.project.camera.as_mut().unwrap();
    let lonely = (film.chosen + 9) % 30;
    let good = [(film.chosen + 3) % 30, (film.chosen + 6) % 30];
    for point in &mut camera.points {
        point.marks.remove(&lonely);
    }
    let at = Point::new(960.0, 500.0);
    let mut marks = film.marks(noise, By::Hand, 0, 1.0, false, |_| at);
    marks.retain(|frame, _| good.contains(frame) || *frame == lonely);
    marks.get_mut(&good[1]).unwrap().pixel.x += 50.0;
    camera.points.push(FixedPoint { marks });
    let analysis = clip.project.analyse(&clip.project.objects[0]).unwrap();
    assert!(analysis.rows.len() >= 27, "{}", analysis.rows.len());
}

#[test]
fn a_camera_without_a_fixed_point_is_told_of() {
    let clip = filmed(&mut Noise::new(5902), &how(Moves::Shake, By::Following, 4));
    let mut project = clip.project;
    project.camera.as_mut().unwrap().points.clear();
    let analysis = analysed(&project);
    let told = &analysis.notes[0];
    assert!(told.contains("nothing shows how"), "{:#?}", analysis.notes);
    assert!(project.notes_for_all().contains(told));
}

/// The clock of the window and of a film counts from the same moment as the table.
#[test]
fn time_counts_from_the_first_place_that_is_known() {
    let mut clip = filmed(&mut Noise::new(5903), &how(Moves::Shake, By::Following, 4));
    let camera = clip.project.camera.as_mut().unwrap();
    camera.frame = 12;
    for point in &mut camera.points {
        point.marks.retain(|frame, _| *frame >= 5);
    }
    let analysis = analysed(&clip.project);
    let first = &analysis.rows[0];
    assert_eq!((first.frame, first.state.time), (5, 0.0));
    assert_eq!(clip.project.zero().time, first.video_time);
}
