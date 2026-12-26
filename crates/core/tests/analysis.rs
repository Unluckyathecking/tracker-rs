//! From marks to a table, a curve and notes.

use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};
use tracker_core::table::Cells;

/// The error of a click in a picture this wide, in pixels.
const CLICK: f64 = 640.0 / 800.0;

/// A mark every thirtieth of a second, 10 pixels further right each time.
fn mark(frame: usize) -> Mark {
    let place = Point::new(10.0 * frame as f64, 100.0);
    Mark::by_hand(frame as f64 / 30.0, place, 14.0)
}

fn tracked(frame: usize, run: u32) -> Mark {
    Mark {
        cov: Cov2::round(0.05),
        run: Some(run),
        ..mark(frame)
    }
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

fn scaled(mut project: Project, pixels: f64) -> Project {
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(pixels, 0.0),
        length: pixels / 100.0,
    });
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn notes(project: &Project) -> String {
    analyse(project).notes.join("\n")
}

const ALONG: FitChoice = FitChoice {
    axis: Axis::X,
    model: Model::Line,
    between: None,
};

#[test]
fn the_table_has_every_quantity_with_its_whole_uncertainty() {
    let mut marks: Vec<(usize, Mark)> = (0..20).map(|k| (k, tracked(k, 0))).collect();
    marks[4].1 = mark(4);
    let analysis = analyse(&scaled(project(marks), 40.0));
    let table = analysis.table();
    let headings: Vec<String> = table.columns().iter().map(|c| c.heading()).collect();
    assert_eq!(headings[..4], ["Frame", "Video time / s", "t / s", "x / m"]);
    let last = [
        "ay / m s⁻²",
        "a / m s⁻²",
        "Placed by hand",
        "Own click error assumed / px",
    ];
    assert_eq!(headings[9..], last);
    assert_eq!((headings.len(), table.rows()), (13, 20));
    let cell = |column: usize, row: usize| table.column(column).unwrap().value(row).unwrap();
    // No uncertainty is made up for what has none.
    assert_eq!((cell(0, 12).value(), cell(0, 12).half()), (12.0, None));
    assert_eq!((cell(2, 12).value(), cell(2, 12).half()), (0.4, None));
    for (k, q) in Quantity::ALL.into_iter().enumerate() {
        let expected = analysis.value(&analysis.rows[12], q).unwrap();
        let found = cell(3 + k, 12);
        assert_eq!(found.value(), expected.value);
        assert_eq!(found.half(), Some(1.96 * expected.sigma));
    }
    let Cells::Text(by_hand) = &table.column(11).unwrap().cells else {
        panic!("not text");
    };
    assert_eq!((by_hand[3].as_str(), by_hand[4].as_str()), ("no", "yes"));
    // One click is too few to judge from. Tracking has nothing to do with it.
    let assumed = |row: usize| table.column(12).unwrap().value(row).map(|v| v.value());
    assert_eq!((assumed(3), assumed(4)), (None, Some(CLICK)));
}

#[test]
fn a_table_without_marks_or_speeds_says_so_with_empty_places() {
    assert_eq!(analyse(&project([])).table().rows(), 0);
    let table = analyse(&project((0..2).map(|k| (k, mark(k))))).table();
    let filled = |column: usize| table.column(column).unwrap().value(1).is_some();
    assert!(filled(3) && filled(4) && !(5..11).any(filled));
}

#[test]
fn what_an_uncertainty_covers_is_said_beside_the_table_and_the_curve() {
    let marks = || (0..5).map(|k| (k, mark(k)));
    let swing = FitChoice {
        axis: Axis::Y,
        model: Model::Sine,
        between: None,
    };
    let table = "For lengths, speeds and accelerations ± includes the error of placing the \
                 scale, which shifts them all together. The uncertainty does not cover a scale \
                 nearer to the camera or further away than the object, or a lens that bends the \
                 picture.";
    let curve = "For c and A ± includes the error of placing the scale, which shifts them all \
                 together. The uncertainty does not cover a scale nearer to the camera or further \
                 away than the object, or a lens that bends the picture. The scale cannot change p \
                 or T, so its error is not in them.";
    let end = "Times are taken as exact. Any error in the length given for the scale, where you \
               put the zero point or how the axes were turned is not included. The uncertainty \
               of a position includes the error of your clicks where it matters, taken as 0.8 px \
               for a followed object. Points followed from one click share it, so distances \
               between them are known better.";
    let sound = Fit {
        model: Model::Sine,
        start: 0.0,
        parameters: vec![],
        rms: 0.0,
        offsets: vec![],
        doubts: vec![],
    };
    let misses = Fit {
        doubts: vec![Doubt::Misses],
        ..sound.clone()
    };
    let analysis = analyse(&scaled(project(marks()), 40.0));
    let spread = "± allows for small errors in placing the object and your marks. It does not \
                  cover an object followed to the wrong place, a wrong length, or a camera that \
                  moved or was tilted. Repeat the experiment. If the results spread by more than ±, \
                  use the spread.";
    let about = |what: &str| format!("{spread} {what} {end}");
    assert_eq!(analysis.about_uncertainties(), about(table));
    assert_eq!(analysis.about_fit(swing, &sound), about(curve));
    // There is no ± then, so nothing is included in it, but these are still not checked.
    let unknown = "The curve misses the points, so the uncertainties of these values are not \
                   known.";
    assert_eq!(
        analysis.about_fit(swing, &misses),
        format!(
            "{unknown} The uncertainty does not cover a scale nearer to the camera or further \
             away than the object, or a lens that bends the picture. Any error in the times, the \
             length given for the scale, where you put the zero point or how the axes were turned \
             can make some of them wrong too."
        )
    );
    // Without a scale it has no error to speak of.
    let unscaled = analyse(&project(marks()));
    assert!(!unscaled.about_uncertainties().contains("scale"));
    assert!(!unscaled.about_fit(swing, &sound).contains("scale"));
    assert_eq!(
        unscaled.about_fit(swing, &misses),
        format!(
            "{unknown} Any error in the times, where you put the zero point or how the axes were \
             turned can make some of them wrong too."
        )
    );
}

/// The two that a scale of two ends or four corners says nothing about.
#[test]
fn what_no_uncertainty_covers_is_one_sentence_wherever_there_is_a_scale() {
    let marks = || (0..5).map(|k| (k, mark(k)));
    let line = scaled(project(marks()), 40.0);
    let mut corners = line.clone();
    corners.calibration.scale = Some(Scale::Rectangle {
        corners: [(0.0, 90.0), (90.0, 90.0), (90.0, 0.0), (0.0, 0.0)]
            .map(|(x, y)| Point::new(x, y)),
        width: 1.0,
        height: 1.0,
    });
    for (clip, camera) in [(&line, "moved or was tilted"), (&corners, "moved")] {
        let analysis = analyse(clip);
        let said = &analysis.not_covered;
        assert!(said.contains("nearer to the camera") && said.contains("lens"));
        assert_eq!(said.matches('.').count(), 1, "{said}");
        // A usual size for it would be taken for theirs.
        assert!(!said.contains(|c: char| c.is_ascii_digit()), "{said}");
        for text in [
            analysis.about_uncertainties(),
            analysis.about_fit(ALONG, &analysis.fit(ALONG).unwrap()),
            analysis.csv(),
        ] {
            assert_eq!(text.matches(said).count(), 1, "{text}");
            let camera = format!("or a camera that {camera}. Repeat");
            assert_eq!(text.matches(&camera).count(), 1, "{text}");
        }
    }
    assert_eq!(analyse(&project(marks())).not_covered, "");
}

#[test]
fn tracking_that_is_off_for_several_frames_is_warned_of_wherever_a_value_is_explained() {
    let warning = "If tracking is off the same way for several frames, values may be less \
                   certain than stated.";
    let by_hand = analyse(&project((0..20).map(|k| (k, mark(k)))));
    let mixed = analyse(&project((0..20).map(|k| {
        let mark = if k < 10 { mark(k) } else { tracked(k, 0) };
        (k, mark)
    })));
    for (analysis, warns) in [(by_hand, false), (mixed, true)] {
        assert_eq!(analysis.if_tracking_is_off(), warns.then_some(warning));
        let curve = analysis.about_fit(ALONG, &analysis.fit(ALONG).unwrap());
        // It goes under a drawn graph.
        assert_eq!(analysis.coverage().brief.contains(warning), warns);
        for text in [analysis.about_uncertainties(), curve, analysis.csv()] {
            assert_eq!(text.matches(warning).count(), usize::from(warns), "{text}");
        }
    }
}

/// The power decides how much the error of the scale does to a value.
#[test]
fn every_quantity_goes_with_the_power_of_length_that_it_says() {
    let marks = (0..30).map(|k| {
        let t = f64::from(k) / 30.0;
        let place = Point::new(100.0 + 90.0 * t * t, 300.0 - 50.0 * t - 40.0 * t * t);
        let mark = Mark {
            pixel: place,
            ..tracked(k as usize, 0)
        };
        (k as usize, mark)
    });
    let short = scaled(project(marks), 40.0);
    let mut long = short.clone();
    let Some(Scale::Line { length, .. }) = &mut long.calibration.scale else {
        panic!("no scale");
    };
    *length *= 1.1;
    let (short, long) = (analyse(&short), analyse(&long));
    for quantity in Quantity::ALL {
        let [a, b] = [&short, &long].map(|a| a.value(&a.rows[20], quantity).unwrap().value);
        let by = 1.1f64.powi(quantity.lengths());
        assert!((b / a / by - 1.0).abs() < 1e-9, "{quantity:?} {a} {b}");
    }
}

#[test]
fn the_scale_is_said_to_matter_for_just_what_it_changes() {
    for model in Model::ALL {
        let sample = model.sample();
        let marks = (0..sample.points).map(|k| {
            let along = model.at(sample.parameters, k as f64 / 30.0);
            let place = Point::new(300.0 + 50.0 * along, 100.0);
            let mark = Mark {
                pixel: place,
                ..tracked(k, 0)
            };
            (k, mark)
        });
        let choice = FitChoice { model, ..ALONG };
        let short = scaled(project(marks), 40.0);
        let mut long = short.clone();
        let Some(Scale::Line { length, .. }) = &mut long.calibration.scale else {
            panic!("no scale");
        };
        *length *= 1.1;
        let (short, long) = (analyse(&short), analyse(&long));
        let about = short.about_fit(choice, &short.fit(choice).unwrap());
        let about = about.replace(&short.not_covered, "");
        let (with, without) = about.split_once("The scale cannot").unwrap_or((&about, ""));
        let values = |a: &Analysis| a.fit(choice).unwrap().parameters;
        let names = choice.parameters().into_iter().map(|(name, ..)| name);
        for (name, (a, b)) in names.zip(values(&short).iter().zip(values(&long))) {
            let changes = (b.value / a.value - 1.0).abs() > 0.05;
            let is_in = |text: &str| text.split([' ', ',']).any(|word| word == name);
            assert_eq!(
                (is_in(with), is_in(without)),
                (changes, !changes),
                "{name}: {about}"
            );
        }
    }
}

#[test]
fn a_table_has_a_line_for_each_mark() {
    let mut project = scaled(project((0..2).map(|k| (k, mark(k)))), 100.0);
    project.calibration.unit = "a,\"b".into();
    let csv = analyse(&project).csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    let start = "\u{feff}Frame,\"Video time / s\",\"t / s\",\"x / a,\"\"b\",\"± x / a,\"\"b\",";
    assert!(lines[0].starts_with(start), "{}", lines[0]);
    // Two points give a position but no speed, so nothing has an uncertainty there.
    assert!(lines[2].starts_with("1,0.03333333333333333,0.03333333333333333,0.1,"));
    assert_eq!(lines[0].matches('±').count(), 2);
    assert!(lines[2].ends_with(",,,,,,,\"yes\",0.8,"), "{}", lines[2]);
}

/// A project from someone else can have any unit, and a spreadsheet set to another language
/// may split the lines at semicolons.
#[test]
fn a_unit_never_becomes_a_formula_in_the_table() {
    let mut project = scaled(project((0..3).map(|k| (k, mark(k)))), 100.0);
    let signs = ["=", "+", "-", "@"].map(|sign| format!("{sign}A1"));
    for formula in signs {
        for unit in [
            formula.clone(),
            format!("m;{formula};"),
            format!("m,{formula},"),
            format!("m\";{formula}"),
            format!("m\",\"{formula}"),
        ] {
            project.calibration.unit = unit.clone();
            let csv = analyse(&project).csv();
            assert!(csv.contains("A1"), "{csv}");
            let separators: [&[char]; 3] = [&[','], &[';'], &[',', ';']];
            for separators in separators {
                let pieces = csv.lines().flat_map(|line| line.split(separators));
                let mut pieces = pieces.map(|piece| piece.trim_start_matches([' ', '"']));
                assert!(!pieces.any(|p| p.starts_with(&formula)), "{unit}: {csv}");
            }
        }
    }
}

#[test]
fn a_table_says_what_its_uncertainties_cover() {
    let analysis = analyse(&scaled(project((0..3).map(|k| (k, mark(k)))), 40.0));
    let about = analysis.about_uncertainties();
    let text = analysis.csv();
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].ends_with(",\"Placed by hand\",\"Own click error assumed / px\",\"Notes\""),
        "{}",
        lines[0]
    );
    // In quotation marks for its commas. None of the signs that start a formula.
    assert!(
        lines[1].ends_with(&format!(",\"yes\",0.8,\"{about}\"")),
        "{}",
        lines[1]
    );
    assert!(!about.starts_with(['=', '+', '-', '@', '\t']) && !about.contains('"'));
    // Then the note of the speeds, and nothing after it.
    let (second, rest) = lines[2..].split_first().unwrap();
    assert!(
        second.contains(",\"yes\",0.8,\"Neighbouring speeds are "),
        "{second}"
    );
    assert_eq!(rest.len(), 1);
    assert!(rest.iter().all(|line| line.ends_with(",\"yes\",0.8,")));
    // Without rows there is nothing to say it about.
    let none = analyse(&project([])).csv();
    assert_eq!(none.lines().count(), 1);
}

#[test]
fn the_error_of_the_scale_is_added_once_at_the_end() {
    let marks = || (0..20).map(|k| (k, tracked(k, 0)));
    let loose = analyse(&scaled(project(marks()), 40.0));
    let mut exact = loose.clone();
    exact.scale_error = 0.0;
    // Two clicks, over 40 pixels.
    let share = CLICK * 2f64.sqrt() / 40.0;
    assert!((loose.scale_error - share).abs() < 1e-12);
    let row = &loose.rows[12];
    for q in [Quantity::X, Quantity::Vx, Quantity::Speed] {
        let (with, without) = (loose.value(row, q).unwrap(), exact.value(row, q).unwrap());
        assert_eq!(with.value, without.value);
        let expected = without.sigma.hypot(share * without.value);
        assert!((with.sigma - expected).abs() < 1e-12);
    }
    let (with, without) = (loose.fit(ALONG).unwrap(), exact.fit(ALONG).unwrap());
    let speed = without.parameters[1];
    assert!((speed.value - 3.0).abs() < 1e-6);
    let expected = speed.sigma.hypot(share * speed.value);
    assert!((with.parameters[1].sigma - expected).abs() < 1e-12);
    // In the table too, as half the width of a 95 % interval.
    let csv = loose.csv();
    let half: f64 = csv
        .lines()
        .nth(13)
        .unwrap()
        .split(',')
        .nth(4)
        .unwrap()
        .parse()
        .unwrap();
    assert!((half - 1.96 * loose.value(row, Quantity::X).unwrap().sigma).abs() < 1e-12);
}

#[test]
fn a_period_does_not_depend_on_the_scale() {
    let swing = |k: usize| {
        let t = k as f64 / 30.0;
        let place = Point::new(300.0 + 50.0 * (7.0 * t).sin(), 100.0);
        (
            k,
            Mark {
                pixel: place,
                ..tracked(k, 0)
            },
        )
    };
    let loose = analyse(&scaled(project((0..60).map(swing)), 10.0));
    let mut exact = loose.clone();
    exact.scale_error = 0.0;
    let choice = FitChoice {
        model: Model::Sine,
        ..ALONG
    };
    let (with, without) = (loose.fit(choice).unwrap(), exact.fit(choice).unwrap());
    // Phase and period.
    assert_eq!(with.parameters[2..], without.parameters[2..]);
    assert!(with.parameters[1].sigma > 2.0 * without.parameters[1].sigma);
}

#[test]
fn the_chosen_part_stays_put_when_the_first_mark_goes() {
    let mut project = project((10..40).map(|k| (k, tracked(k, 0))));
    let choice = FitChoice {
        between: Some((0.49, 0.91)),
        ..ALONG
    };
    let before = analyse(&project);
    assert_eq!(before.rows[0].state.time, 0.0);
    let line = before.fit(choice).unwrap();
    // The curve's `t` is the one in the table.
    assert_eq!(line.start, 0.0);
    assert!((line.at(before.rows[9].state.time) - 90.0).abs() < 1e-6);
    project.objects[0].marks.remove(&10);
    let after = analyse(&project);
    assert_eq!(after.rows.len(), before.rows.len() - 1);
    // Time and place now count from the next mark, a frame and 10 pixels on.
    for (a, b) in after.rows.iter().zip(&before.rows[1..]) {
        assert_eq!((a.frame, a.video_time), (b.frame, b.video_time));
        assert!((b.state.time - a.state.time - 1.0 / 30.0).abs() < 1e-12);
    }
    // The same points are used, so the line is the same but for where it counts from.
    let moved = after.fit(choice).unwrap();
    for t in [0.0, 0.2, 0.7] {
        assert!((moved.at(t) + 10.0 - line.at(t + 1.0 / 30.0)).abs() < 1e-6);
    }
    let (new, old) = (moved.parameters[1], line.parameters[1]);
    assert!((new.value - old.value).abs() < 1e-6);
    assert!((new.sigma - old.sigma).abs() < 1e-9);
}

#[test]
fn a_chosen_part_that_holds_no_point_in_use_gives_way_to_all_of_them() {
    let mut project = project((10..40).map(|k| (k, tracked(k, 0))));
    let choice = FitChoice {
        between: Some((0.49, 0.91)),
        ..ALONG
    };
    let before = analyse(&project).fit(choice).unwrap();
    project.range = Some(ClipRange {
        start: 30,
        end: 39,
        step: 1.try_into().unwrap(),
    });
    let after = analyse(&project);
    assert_eq!(after.fit(choice), after.fit(ALONG));
    // It is said, as whoever chose it may think that it holds.
    let notes = |a: &Analysis, choice| a.fit_with_notes(choice).unwrap().1.join("\n");
    assert!(notes(&after, choice).starts_with("The stretch chosen for the curve has no points"));
    assert!(!notes(&after, ALONG).contains("stretch"));
    assert_eq!(after.fitted_between(choice), after.fitted_between(ALONG));
    let last = after.rows.last().unwrap().state.time;
    assert_eq!(after.fitted_between(choice), Some((0.0, last)));
    project.range = None;
    let again = analyse(&project);
    assert_eq!(again.fit(choice).unwrap(), before);
    assert!(!notes(&again, choice).contains("stretch"));
}

#[test]
fn slow_motion_is_put_back_to_life_speed() {
    let mut project = project((0..20).map(|k| (k, tracked(k, 0))));
    let speed = |p: &Project| analyse(p).rows[10].state.velocity.unwrap().x.value;
    assert!((speed(&project) - 300.0).abs() < 1e-6);
    project.filmed_at = Some(120.0);
    assert!((speed(&project) - 1200.0).abs() < 1e-6);
    project.clip.rate = 0.0;
    assert!((speed(&project) - 300.0).abs() < 1e-6);
    assert!(notes(&project).contains("does not say how fast it plays"));
}

#[test]
fn left_out_points_and_a_range_are_respected() {
    let mut project = project((0..30).map(|k| (k, tracked(k, 0))));
    project.objects[0].left_out = [5, 8, 50].into();
    project.range = Some(ClipRange {
        start: 2,
        end: 20,
        step: 3.try_into().unwrap(),
    });
    let analysis = analyse(&project);
    let frames: Vec<usize> = analysis.rows.iter().map(|r| r.frame).collect();
    assert_eq!(frames, [2, 11, 14, 17, 20]);
    let notes = analysis.notes.join("\n");
    assert!(notes.contains("left out 2 points"), "{notes}");
    assert!(!notes.contains("between the first"), "{notes}");
}

#[test]
fn notes_warn_about_scale_gaps_and_growth() {
    let marks = [0, 1, 2, 5, 6].map(|k| {
        let grown = Mark {
            radius: 14.0 + k as f64,
            ..tracked(k, 0)
        };
        (k, grown)
    });
    let text = notes(&project(marks));
    for part in ["in pixels", "2 frames between", "43 %"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    // A lens can do this too, so it is no measure of how far out the lengths are.
    let grown = "The object looked 43 % bigger in some frames than in others. Check whether it \
                 moved towards or away from the camera. A lens can also cause this near the edges \
                 of the picture.";
    assert!(text.lines().any(|line| line == grown), "{text}");
    assert_eq!(notes(&project([])), "");
    let short = scaled(project((0..9).map(|k| (k, tracked(k, 0)))), 20.0);
    assert!(notes(&short).contains("11.1 %"), "{}", notes(&short));
    let good = scaled(project((0..9).map(|k| (k, tracked(k, 0)))), 300.0);
    assert_eq!(notes(&good), "");
}

/// Where there is room for only one, it has to be the one that can spoil every length.
#[test]
fn the_most_serious_notes_come_first() {
    let marks = [0, 1, 2, 5, 6].map(|k| {
        let grown = Mark {
            radius: 14.0 + k as f64,
            ..tracked(k, 0)
        };
        (k, grown)
    });
    let mut project = project(
        marks
            .into_iter()
            .chain([(7, tracked(7, 1)), (8, tracked(8, 1))]),
    );
    project.objects[0].left_out = [0].into();
    project.objects[0].missed = [9].into();
    let order = [
        "No scale is set",
        "The object looked 33 % bigger",
        "The object was not found",
        "2 frames between",
        "The object was clicked again",
        "Time and place count from the first point",
        "You left out 1 point",
        "2 points have no speed",
    ];
    let found = analyse(&project).notes;
    let starts = |(note, start): (&String, &&str)| note.starts_with(*start);
    assert!(
        found.len() == order.len() && found.iter().zip(&order).all(starts),
        "{found:#?}"
    );
    let short = scaled(project, 20.0);
    let found = analyse(&short).notes;
    assert!(found[0].contains("looked 33 % bigger"), "{found:#?}");
    assert!(found[1].starts_with("The scale is short"), "{found:#?}");
}

#[test]
fn losing_the_object_at_the_end_is_noted_however_soon_the_video_ends() {
    let mut project = project((0..9).map(|k| (k, tracked(k, 0))));
    project.objects[0].missed = [9].into();
    let text = notes(&project);
    assert!(
        text.contains("the last 1 frame searched, after frame 8"),
        "{text}"
    );
    project.objects[0].missed = (9..14).collect();
    assert!(notes(&project).contains("the last 5 frames searched"));
    // Found again later, so it is a gap and not the end.
    project.put(0, 14, tracked(14, 1));
    let text = notes(&project);
    assert!(!text.contains("searched"), "{text}");
    assert!(text.contains("5 frames between"), "{text}");
}

#[test]
fn frames_passed_over_between_places_put_by_hand_are_not_gaps() {
    let every_other = (20..40).step_by(2).map(|k| (k, mark(k)));
    let mut project = project((0..15).map(|k| (k, tracked(k, 0))).chain(every_other));
    // It was lost from 15 on, and only looked for by eye from 20 on.
    project.objects[0].missed = (15..25).collect();
    let text = notes(&project);
    assert!(text.contains("5 frames between"), "{text}");
    // One more passed over.
    project.objects[0].marks.retain(|k, _| *k >= 20);
    project.objects[0].marks.remove(&30);
    let text = notes(&project);
    assert!(!text.contains("between"), "{text}");
}

#[test]
fn clicking_again_is_noted() {
    let marks = (0..9).map(|k| (k, tracked(k, 0)));
    let more = (9..15).map(|k| (k, tracked(k, 4)));
    let twice = marks.clone().chain(more.clone());
    let text = notes(&project(twice.clone()));
    assert!(text.contains("clicked again once. "), "{text}");
    let text = notes(&project(twice.chain((15..20).map(|k| (k, tracked(k, 5))))));
    assert!(text.contains("clicked again 2 times. "), "{text}");
}

#[test]
fn marks_that_cannot_be_used_do_not_shift_the_rest() {
    let mut project = project((0..12).map(|k| (k, tracked(k, 0))));
    let marks = &mut project.objects[0].marks;
    let spoil = |mark: &mut Mark, cov: Cov2| mark.cov = cov;
    let huge = Cov2 {
        xx: 1e308,
        xy: 1e308,
        yy: 1e308,
    };
    spoil(marks.get_mut(&3).unwrap(), huge);
    spoil(marks.get_mut(&5).unwrap(), Cov2::round(f64::NAN));
    marks.get_mut(&7).unwrap().time = f64::NAN;
    // Back in time.
    marks.get_mut(&9).unwrap().time = 0.0;
    let analysis = analyse(&project);
    for row in &analysis.rows {
        assert_eq!(row.state.position.x.value, 10.0 * row.frame as f64);
    }
    assert_eq!(analysis.rows.len(), 8);
    assert!(
        analysis
            .notes
            .join(" ")
            .contains("4 points could not be placed")
    );
    // Frame numbers as large as they come.
    let object = &mut project.objects[0];
    object.missed = [usize::MAX].into();
    object.marks.insert(usize::MAX, tracked(40, 0));
    assert_eq!(analyse(&project).rows.len(), 9);
}

#[test]
fn a_place_by_hand_whose_error_is_not_a_number_is_left_out() {
    let by_hand = |k| Mark {
        run: None,
        ..tracked(k, 0)
    };
    let mut project = project((0..8).map(|k| (k, by_hand(k))));
    project.objects[0].marks.get_mut(&3).unwrap().cov = Cov2::round(f64::NAN);
    let rows = analyse(&project).rows;
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(|row| row.frame != 3));
}

#[test]
fn a_curve_is_named_for_its_axis() {
    let up = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    assert!(up.equation().starts_with("y"), "{}", up.equation());
    assert!(!up.equation().contains('x'), "{}", up.equation());
    assert_eq!(up.parameters()[0].0, "y0");
    assert_eq!(ALONG.parameters()[0].0, "x0");
}

#[test]
fn units_are_written_from_their_powers() {
    assert_eq!(Quantity::Ay.unit("m"), "m/s^2");
}
