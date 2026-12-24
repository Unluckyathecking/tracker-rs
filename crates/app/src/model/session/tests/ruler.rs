use super::*;
use crate::model::Unit;
use tracker_core::project::Project;

/// Marks every 10 cm along a level ruler, as a lens that bends the picture shows them.
fn bent(s: &Session) -> Vec<Point> {
    let mut project = Project::new(s.project().clip.clone());
    project.calibration.lens.bulge = -0.12;
    project.calibration.origin = Some(Point::new(320.0, 240.0));
    let mapping = project.mapping().unwrap();
    let mark = |k: i32| Point::new(f64::from(80 * k - 280), 60.0);
    (0..8).map(|k| mapping.to_pixel(mark(k))).collect()
}

fn marks(s: &Session) -> usize {
    s.project().calibration.marks_between.len()
}

/// With eight marks on the ruler in use.
fn ruled() -> Session {
    let mut s = session();
    let ruler = bent(&s);
    s.set_marks(&ruler, 10.0, Unit::Centimetres).unwrap();
    s
}

#[test]
fn marks_along_a_ruler_set_the_scale_and_undo_the_bend() {
    let mut s = ruled();
    assert_eq!((s.step(), marks(&s)), (Step::Object, 6));
    assert_eq!(s.unit(), Some(Unit::Centimetres));
    let ruler = bent(&s);
    let mapping = s.project().mapping().unwrap();
    for pair in ruler.windows(2) {
        let step = mapping
            .to_world(pair[0])
            .distance(mapping.to_world(pair[1]));
        assert!((step - 10.0).abs() < 0.2, "{step}");
    }
    assert_eq!(s.ruler_marks(), Some((ruler, 10.0)));
    s.undo();
    assert_eq!(
        (s.step(), s.aim(), marks(&s)),
        (Step::Length, Aim::Length, 0)
    );
}

#[test]
fn marks_can_be_clicked_in_any_order() {
    let s = session();
    let ruler = bent(&s);
    let right = s.graduated(&ruler, 0.1, Unit::Metres).unwrap();
    let mixed: Vec<Point> = [1, 7, 0, 3, 2, 6, 5, 4].map(|k| ruler[k]).to_vec();
    let found = s.graduated(&mixed, 0.1, Unit::Metres).unwrap();
    assert_eq!(found.calibration, right.calibration);
    assert_eq!(found.errors, right.errors);
    // Nothing has been changed yet.
    assert!(s.can_undo().is_none());
}

#[test]
fn what_marks_cannot_settle_is_told() {
    let s = session();
    let ruler = bent(&s);
    let few = s.graduated(&ruler[..3], 0.1, Unit::Metres).unwrap();
    assert!(few.notes[0].contains("more marks are needed"), "{few:?}");
    assert!(few.errors.iter().all(|e| *e > 0.0 && *e < 0.1), "{few:?}");
    let mut missed = ruler.clone();
    missed.remove(3);
    let why = s.graduated(&missed, 0.1, Unit::Metres).unwrap_err();
    assert!(why.contains("One may be missing"), "{why}");
}

/// The marks are where they were on the ruler, whatever it is said to be long.
#[test]
fn another_length_keeps_the_marks_and_a_moved_end_does_not() {
    let mut s = ruled();
    s.length_text = "140".into();
    s.set_length();
    assert_eq!(marks(&s), 6);
    assert_eq!(s.ruler_marks().unwrap().1, 20.0);

    s.move_end(End::First, Point::new(30.0, 200.0));
    s.settle();
    assert_eq!(marks(&s), 0);
    assert!(s.project().mapping().is_ok());
    s.undo();
    assert_eq!(marks(&s), 6);

    set_length(&mut s, "1");
    assert_eq!(marks(&s), 0);
    s.undo();
    s.remove_marks().unwrap();
    assert!(marks(&s) == 0 && s.line().is_some());
}

#[test]
fn a_ruler_takes_the_place_of_a_rectangle() {
    let mut s = session();
    let corners = [
        (100.0, 400.0),
        (500.0, 380.0),
        (480.0, 90.0),
        (120.0, 100.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    s.set_rectangle(corners, (1.2, 0.8), Unit::Metres).unwrap();
    s.turn_axes(0.3);
    let ruler = bent(&s);
    s.set_marks(&ruler, 0.1, Unit::Metres).unwrap();
    assert!(!s.has_rectangle() && s.project().calibration.angle == 0.0);
}
