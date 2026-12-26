//! A line of known length that was not as far from the camera as the motion.

use tracker_core::analysis::{AboutLine, Analysis, Distance};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::table::Table;

const ALONG: FitChoice = FitChoice {
    axis: Axis::X,
    model: Model::Line,
    between: None,
};

const NEARER: Distance = Distance::Other {
    line: 2.5,
    motion: 2.0,
};

fn doubt(line: f64, motion: f64) -> String {
    Distance::Other { line, motion }.doubt().unwrap()
}

/// A ball that moves 10 pixels a frame, beside a metre of 100 pixels.
fn project(distance: Distance) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..20 {
        let at = Point::new(10.0 * frame as f64, 100.0);
        project.put(0, frame, Mark::by_hand(frame as f64 / 30.0, at, 14.0));
    }
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(100.0, 0.0),
        length: 1.0,
    });
    let about = AboutLine {
        hidden: false,
        distance,
    };
    project.set_part(AboutLine::KEY, &about).unwrap();
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn with(distance: Distance) -> Analysis {
    analyse(&project(distance))
}

fn with_fit(analysis: &Analysis) -> Table {
    analysis.table_with_fit(ALONG, &analysis.fit(ALONG).unwrap())
}

/// A metre at 2 m looks as long as 1.25 m do at 2.5 m, so with the line there
/// everything reads a quarter too long.
#[test]
fn a_nearer_motion_reads_too_large_and_a_further_one_too_small() {
    let near = doubt(2.5, 2.0);
    assert!(near.starts_with("Every length is too large: divide it by about 1.25."));
    assert!(near.contains("nearer to the camera"));
    let far = doubt(2.0, 2.5);
    assert!(far.starts_with("Every length is too small: multiply it by about 1.25."));
    assert!(far.contains("further from the camera"));
    assert!(doubt(2.0, 1.96).contains("by about 1.02."));
    assert!(doubt(20.0, 2.0).contains("by about 10."));
    assert!(doubt(2.002, 2.0).contains("by about 1.001."));
    for text in [near, far, doubt(0.0, 0.0)] {
        assert!(text.contains("Times are not affected."), "{text}");
    }
}

#[test]
fn only_a_no_puts_the_results_in_doubt() {
    let (line, motion) = (2.0, 2.0);
    for distance in [
        Distance::Unknown,
        Distance::Same,
        Distance::Other { line, motion },
    ] {
        assert_eq!(distance.doubt(), None);
        assert_eq!(with(distance).distance_doubt, None);
    }
    for (line, motion) in [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)] {
        assert!(doubt(line, motion).starts_with("The line was not as far"));
    }
}

#[test]
fn distances_that_make_no_sense_leave_the_no() {
    for (line, motion) in [(-1.0, 2.0), (f64::NAN, 1.0), (1.0, 1e300)] {
        let checked = Distance::Other { line, motion }.checked();
        assert_eq!(checked.doubt().unwrap(), doubt(0.0, 0.0));
    }
    let (line, motion) = (-1.0, 2.0);
    let said = with(Distance::Other { line, motion }).distance_doubt;
    assert_eq!(said, Some(doubt(0.0, 0.0)));
}

#[test]
fn a_no_is_first_in_the_notes_and_once_in_every_file() {
    let (before, after) = (with(Distance::Unknown), with(NEARER));
    let said = NEARER.doubt().unwrap();
    assert_eq!(after.notes[0], said);
    assert_eq!(after.notes[1..], before.notes);
    assert_eq!(after.rows, before.rows);
    for table in [after.table(), with_fit(&after)] {
        let covered = table.coverage();
        for text in [&covered.full, &covered.brief] {
            assert!(text.starts_with(&format!("{said} ")), "{text}");
            assert_eq!(text.matches(&said).count(), 1);
        }
    }
    assert_eq!(after.csv().matches(&said).count(), 1);
    assert!(!before.csv().contains("Every length is"));
}

/// The general doubt after a "Yes" would look as if nobody had listened.
#[test]
fn a_yes_takes_the_place_of_the_general_doubt() {
    let (before, after) = (with(Distance::Unknown), with(Distance::Same));
    let general = "nearer to the camera or further away";
    assert!(before.not_covered.contains(general));
    let said = &after.not_covered;
    assert!(!said.contains(general) && said.contains("as you said"));
    assert!(said.contains("a lens that bends the picture"), "{said}");
    assert!(after.csv().contains(said) && !after.csv().contains(general));
    assert_eq!(after.notes, before.notes);
}

/// As in a file whose scale is something else now.
#[test]
fn without_a_line_nothing_is_said_about_it() {
    for distance in [NEARER, Distance::Same] {
        let mut project = project(distance);
        let before = project.calibration.scale.take();
        let unscaled = analyse(&project);
        assert_eq!(
            (unscaled.distance_doubt, unscaled.not_covered),
            (None, String::new())
        );
        project.calibration.scale = Some(Scale::Rectangle {
            corners: [(0.0, 90.0), (90.0, 90.0), (90.0, 0.0), (0.0, 0.0)]
                .map(|(x, y)| Point::new(x, y)),
            width: 1.0,
            height: 1.0,
        });
        let corners = analyse(&project);
        assert_eq!(corners.distance_doubt, None);
        assert!(!corners.not_covered.contains("as you said"));
        project.calibration.scale = before;
        let line = analyse(&project);
        assert_eq!(line.distance_doubt, distance.doubt());
        let as_far = line.not_covered.contains("as you said");
        assert_eq!(as_far, distance == Distance::Same);
    }
}

/// A later version may have said that every length is wrong.
#[test]
fn what_cannot_be_read_is_a_doubt() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        distance: String,
    }
    let mut project = project(Distance::Unknown);
    let distance = "Behind".to_owned();
    project
        .set_part(AboutLine::KEY, &Later { distance })
        .unwrap();
    let analysis = analyse(&project);
    assert!(analysis.notes[0].contains("cannot be read"));
    assert!(analysis.csv().contains("cannot be read"));
}
