use super::*;
use crate::model::Way;
use crate::model::testing::{FRAMES, RATE, opened, tracked};
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::{Project, TrackedObject};

/// Thrown upwards at 5 m/s, and along at 1.5 m/s, without any error. It is highest after
/// frame 30.
fn thrown(kind: Kind, way: Way) -> Session {
    thrown_with(kind, way, |_| ())
}

/// The same, once this has been done to the project.
fn thrown_with(kind: Kind, way: Way, change: impl Fn(&mut Project)) -> Session {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 2.0 });
    opened.project.calibration.unit = "m".into();
    let mut object = TrackedObject::new("Ball");
    let marks = (0..FRAMES).map(|frame| (frame, tracked(frame, 0, 0)));
    object.marks.extend(marks);
    opened.project.objects.push(object);
    change(&mut opened.project);
    let mut session = Session::new(opened);
    session.draw(kind, way);
    session
}

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

fn height(frame: usize) -> f64 {
    let t = time(frame);
    5.0 * t - 0.5 * 9.81 * t * t
}

/// A number and half its uncertainty, from `Area = 1.20 ± 0.01 m`.
fn number_in(session: &Session, part: Part, name: &str) -> (f64, f64, String) {
    let read = session.read(part).unwrap();
    let start = format!("{name} = ");
    let text = read.numbers.iter().find_map(|n| n.strip_prefix(&start));
    let text = text.unwrap_or_else(|| panic!("no {name}: {read:?}"));
    let text = text.replace('−', "-");
    let (value, rest) = text.split_once(" ± ").unwrap_or_else(|| panic!("{text}"));
    let (half, unit) = rest.split_once(' ').unwrap();
    let [value, half]: [f64; 2] = [value, half].map(|n| n.parse().unwrap());
    (value, half, unit.to_owned())
}

/// The uncertainty must hold the truth, and be of some use.
fn check(session: &Session, part: Part, name: &str, truth: f64, unit: &str) {
    let (value, half, its_unit) = number_in(session, part, name);
    let told = format!("{name}: {value} ± {half} {its_unit}, not {truth} {unit}");
    assert!((value - truth).abs() <= half, "{told}");
    assert!(half < 0.2 * truth.abs().max(1.0), "{told}");
    assert_eq!(its_unit, unit, "{told}");
}

/// All that a velocity up says of a part.
fn check_velocity(session: &Session, part: Part) {
    let moved = height(part.last) - height(part.first);
    let seconds = time(part.last) - time(part.first);
    check(session, part, "Gradient", -9.81, "m s⁻²");
    check(session, part, "Area", moved, "m");
    check(session, part, "Average over time", moved / seconds, "m s⁻¹");
}

fn remarks(session: &Session, part: Part) -> Vec<String> {
    let remarks = session.read(part).unwrap().remarks;
    remarks.into_iter().map(|remark| remark.text).collect()
}

#[test]
fn a_velocity_gives_the_acceleration_and_the_displacement() {
    let session = thrown(Kind::Velocity, Way::Up);
    let part = Part::between(25, 5);
    check_velocity(&session, part);
    let read = session.read(part).unwrap();
    assert!(read.stretch.ends_with(", 21 points"), "{}", read.stretch);
}

/// On the way down, and once with as much above the axis as below.
#[test]
fn an_area_below_the_axis_is_negative() {
    let session = thrown(Kind::Velocity, Way::Up);
    let down = Part::between(35, 57);
    assert!(height(57) - height(35) < -0.5);
    check_velocity(&session, down);
    let both = Part::between(10, 51);
    assert!((height(51) - height(10)).abs() < 0.02);
    check_velocity(&session, both);
    let about = session.read(both).unwrap().about.join(" ");
    assert!(about.contains("Area below the axis counts as negative."));
}

#[test]
fn an_acceleration_gives_the_change_in_velocity() {
    let session = thrown(Kind::Acceleration, Way::Up);
    let part = Part::between(10, 40);
    check(&session, part, "Area", -9.81 * 0.5, "m s⁻¹");
    check(&session, part, "Average over time", -9.81, "m s⁻²");
    let read = session.read(part).unwrap();
    assert_eq!(read.numbers.len(), 2, "{read:?}");
}

#[test]
fn only_a_straight_part_of_a_position_has_a_gradient() {
    let part = Part::between(5, 45);
    let across = thrown(Kind::Position, Way::Across);
    check(&across, part, "Gradient", 1.5, "m s⁻¹");
    assert_eq!(across.read(part).unwrap().numbers.len(), 1);
    let up = thrown(Kind::Position, Way::Up).read(part).unwrap();
    assert_eq!(
        up.numbers,
        ["No gradient: This part is not straight. Choose a shorter one."]
    );
}

/// What the whole graph adds up to agrees with what its two ends say.
#[test]
fn the_area_is_that_between_the_points_and_the_axis() {
    let uneven = |project: &mut Project| {
        let object = &mut project.objects[0];
        object
            .marks
            .retain(|frame, _| *frame < 20 || frame % 2 == 0);
        object.left_out.extend([7, 30]);
    };
    for way in [Way::Up, Way::Across] {
        let session = thrown_with(Kind::Velocity, way, uneven);
        let (times, readings) = session.analysis().readings(quantity(Kind::Velocity, way));
        for part in [Part::between(4, 26), Part::between(12, 50)] {
            let added = area(&times, &readings, time(part.first), time(part.last)).unwrap();
            let added = added.reading.measured().value;
            let (value, half, _) = number_in(&session, part, "Area");
            assert!((value - added).abs() < half.max(0.002), "{value} {added}");
        }
    }
}

/// Two of them are far off, as they are where somebody left them out.
#[test]
fn points_left_out_change_nothing() {
    let session = thrown_with(Kind::Velocity, Way::Up, |project| {
        let object = &mut project.objects[0];
        for frame in [15, 16] {
            object.marks.get_mut(&frame).unwrap().pixel.y += 80.0;
            object.left_out.insert(frame);
        }
    });
    let part = Part::between(5, 40);
    check_velocity(&session, part);
    let read = session.read(part).unwrap();
    assert!(read.stretch.ends_with(", 34 points"), "{}", read.stretch);
}

/// The average is over time. Most of these points are on the way up.
#[test]
fn an_average_counts_seconds_and_not_points() {
    let session = thrown_with(Kind::Velocity, Way::Up, |project| {
        let marks = &mut project.objects[0].marks;
        marks.retain(|frame, _| *frame < 20 || frame % 2 == 0);
    });
    let part = Part::between(2, 56);
    check_velocity(&session, part);
    let dots = session.graph().dots;
    let dots = dots.iter().filter(|dot| (2..=56).contains(&dot.frame));
    let values: Vec<f64> = dots.map(|dot| dot.value).collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let (average, half, _) = number_in(&session, part, "Average over time");
    assert!((average - mean).abs() > 5.0 * half, "{average} {mean}");
}

#[test]
fn a_gap_is_told_and_does_not_change_the_area() {
    let session = thrown_with(Kind::Velocity, Way::Up, |project| {
        project.objects[0]
            .marks
            .retain(|frame, _| !(20..35).contains(frame));
    });
    let across = Part::between(8, 50);
    check_velocity(&session, across);
    let told = |part| remarks(&session, part).join(" ");
    let gap = "There are no points between 0.32 s and 0.58 s.";
    assert!(told(across).contains(gap), "{}", told(across));
    assert!(!told(Part::between(3, 18)).contains("no points between"));
}

/// A gap only matters to the gradient.
#[test]
fn that_every_length_is_wrong_is_said_once_and_before_a_gap() {
    let mut session = thrown_with(Kind::Velocity, Way::Up, |project| {
        project.objects[0]
            .marks
            .retain(|frame, _| !(20..35).contains(frame));
    });
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    let told = remarks(&session, Part::between(8, 50));
    let doubt = session.project().distance_doubt().unwrap();
    assert_eq!(told[0], doubt);
    assert!(told[1].starts_with("There are no points between"));
    assert!(!told[1..].contains(&doubt), "{told:?}");
}

/// Down to the unit that somebody made up.
#[test]
fn numbers_are_in_the_unit_of_the_graph() {
    let part = Part::between(5, 40);
    let moved = height(40) - height(5);
    for (unit, one) in [("cm", 100.0), ("hand", 10.0)] {
        let change = |project: &mut Project| {
            let calibration = &mut project.calibration;
            let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
            let length = 2.0 * one;
            calibration.scale = Some(Scale::Line { a, b, length });
            calibration.unit = unit.into();
        };
        let velocity = thrown_with(Kind::Velocity, Way::Up, change);
        let its = |of: &str| format!("{unit}{of}");
        for (name, truth, of) in [
            ("Gradient", -9.81, " s⁻²"),
            ("Area", moved, ""),
            ("Average over time", moved / time(35), " s⁻¹"),
        ] {
            let (value, half, told) = number_in(&velocity, part, name);
            assert!((value - truth * one).abs() <= half, "{name}: {value}");
            assert_eq!(told, its(of), "{name}");
        }
        let acceleration = thrown_with(Kind::Acceleration, Way::Up, change);
        assert_eq!(number_in(&acceleration, part, "Area").2, its(" s⁻¹"));
        let position = thrown_with(Kind::Position, Way::Across, change);
        assert_eq!(number_in(&position, part, "Gradient").2, its(" s⁻¹"));
    }
    let pixels = thrown_with(Kind::Velocity, Way::Up, |project| {
        project.calibration.scale = None;
    });
    assert_eq!(number_in(&pixels, part, "Area").2, "px");
    let told = "No scale is set, so lengths are in pixels.";
    assert!(remarks(&pixels, part).iter().any(|text| text == told));
}

#[test]
fn what_cannot_be_read_says_why() {
    let few = Err("Choose a part with at least 3 points.".to_owned());
    for kind in Kind::ALL {
        let session = thrown(kind, Way::Up);
        let few_parts = [(5, 6), (5, 5), (200, 300)];
        for (a, b) in few_parts {
            assert_eq!(session.read(Part::between(a, b)), few, "{kind:?}");
        }
        assert!(session.read(Part::between(5, 7)).is_ok(), "{kind:?}");
    }
    // A parabola goes through any three points, so nothing shows how good it is.
    let three = thrown(Kind::Velocity, Way::Up);
    let three = three.read(Part::between(5, 7)).unwrap();
    assert_eq!(
        three.numbers[0],
        "No gradient: Choose a part with at least 4 points."
    );
    assert!(three.numbers[1].starts_with("Area = "), "{three:?}");
    for kind in [Kind::Velocity, Kind::Acceleration] {
        let why = thrown(kind, Way::Overall).read(Part::between(5, 45));
        assert!(why.unwrap_err().starts_with("Choose Across (x) or Up (y)"));
    }
}

#[test]
fn an_object_that_hardly_moved_is_said_once_and_first() {
    let doubt = Doubt::HardlyMoved.to_string();
    let part = Part::between(5, 45);
    for kind in Kind::ALL {
        assert!(!remarks(&thrown(kind, Way::Up), part).contains(&doubt));
        let still = thrown_with(kind, Way::Up, |project| {
            let marks = &mut project.objects[0].marks;
            let pixel = marks[&0].pixel;
            marks.values_mut().for_each(|mark| mark.pixel = pixel);
        });
        let told = remarks(&still, part);
        assert_eq!(told[0], doubt, "{kind:?}");
        assert!(!told[1..].contains(&doubt), "{told:?}");
    }
}

/// Only by a part whose numbers come from them.
#[test]
fn unchecked_places_are_told() {
    let doubted = |kind| {
        thrown_with(kind, Way::Up, |project| {
            project.objects[0].to_check.extend([30, 31]);
        })
    };
    let session = doubted(Kind::Velocity);
    let told = remarks(&session, Part::between(20, 50));
    assert_eq!(
        told[0],
        "This part uses 2 unchecked places. Some may be wrong, and the uncertainty does not \
         allow for that."
    );
    let is_told = |session: &Session, part| {
        let told = remarks(session, part);
        told.iter().any(|text| text.contains("unchecked"))
    };
    assert!(!is_told(&session, Part::between(5, 29)));
    // The velocity at the end of this one comes from places after it.
    assert!(is_told(&doubted(Kind::Acceleration), Part::between(5, 29)));
    assert!(!is_told(&doubted(Kind::Acceleration), Part::between(5, 20)));
}

/// Nobody need have put a curve through it.
#[test]
fn a_part_is_not_spoken_of_as_a_curve() {
    let clicked_again = |project: &mut Project| {
        for (frame, mark) in &mut project.objects[0].marks {
            if *frame >= 30 {
                *mark = tracked(*frame, 30, 1);
                mark.pixel.y += 40.0;
            }
        }
    };
    let session = thrown_with(Kind::Velocity, Way::Up, clicked_again);
    let told = remarks(&session, Part::between(10, 50)).join(" ");
    assert!(told.contains("off the rest of this part"), "{told}");
    assert!(!told.contains("Try another curve"), "{told}");
    for doubt in [Doubt::Linked, Doubt::TooShort] {
        let told = about_line(doubt).unwrap().text;
        assert!(told.contains("may be too small") && !told.contains("curve"));
    }
}

/// Whether there is a curve, and which, is another matter.
#[test]
fn the_curve_changes_nothing() {
    let mut session = thrown(Kind::Velocity, Way::Up);
    let part = Part::between(5, 25);
    let before = session.read(part);
    for model in [Model::Line, Model::Parabola, Model::Sine] {
        session.set_curve(Some(model));
        assert_eq!(session.read(part), before, "{model:?}");
    }
}

#[test]
fn the_ends_of_a_part_stay_on_points_and_in_order() {
    let graph = thrown(Kind::Position, Way::Up).graph();
    let whole = Part::whole(&graph).unwrap();
    assert_eq!(whole, Part::between(0, FRAMES - 1));
    let beyond = Part::between(50, 500).on(&graph);
    assert_eq!(beyond, Some(Part::between(50, 59)));
    assert_eq!(Part::between(400, 500).on(&graph), None);
    let part = Part::between(10, 20);
    assert_eq!(part.moved(End::First, 40), Part::between(20, 20));
    assert_eq!(part.moved(End::Second, 5), Part::between(10, 10));
    assert_eq!(graph.nearest(12.3 / RATE), Some(12));
    assert_eq!(graph.along(0, -5), Some(0));
    assert_eq!(graph.along(55, 50), Some(59));
}
