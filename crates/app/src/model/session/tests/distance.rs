//! What was said about how far away the known length was.

use super::*;
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::export::{clipboard, csv};
use tracker_core::table::Decimal;

const NEARER: Distance = Distance::Other {
    line: 2.5,
    motion: 2.0,
};

#[test]
fn the_answer_is_kept_with_its_line_and_undone_with_it() {
    let mut s = session();
    s.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    let empty = s.project().clone();
    s.set_distance(NEARER).unwrap();
    assert_eq!(s.project(), &empty);
    s.length_text = "1".into();
    s.set_length();
    assert_eq!(s.distance(), NEARER);
    s.undo();
    assert_eq!(s.project(), &empty);
    assert_eq!((s.step(), s.distance()), (Step::Length, Distance::Unknown));
    s.redo();
    assert_eq!((s.step(), s.distance()), (Step::Object, NEARER));
    s.go_to(Step::Length);
    s.length_text = "2".into();
    s.set_length();
    assert_eq!(s.distance(), NEARER);

    // The same line in other places is still that line, and a new one is not.
    s.move_end(End::Second, Point::new(50.0, 250.0));
    s.move_line(Point::new(5.0, 0.0));
    s.settle();
    s.change_unit(Unit::Centimetres);
    assert_eq!(s.distance(), NEARER);
    s.go_to(Step::Length);
    s.draw_line(Point::new(0.0, 0.0), Point::new(90.0, 0.0));
    assert_eq!(s.distance(), Distance::Unknown);
    s.set_distance(NEARER).unwrap();
    s.draw_line(Point::new(0.0, 9.0), Point::new(90.0, 9.0));
    assert_eq!(s.distance(), Distance::Unknown);
    s.length_text = "1".into();
    s.set_length();
    assert_eq!(s.distance(), Distance::Unknown);
    assert_eq!(s.project().distance_doubt(), None);
}

#[test]
fn a_no_is_said_wherever_there_are_results_and_changes_no_number() {
    let mut s = finished();
    s.set_curve(Some(Model::Parabola));
    let (graph, before, warnings) = (s.graph(), s.table(), s.warnings());

    s.set_distance(NEARER).unwrap();
    s.settle();
    let doubt = "Every length is too large: divide it by about 1.25.";
    assert!(s.warnings()[0].starts_with(doubt));
    // The notes of the core have it as well.
    assert_eq!(s.warnings()[1..], warnings);
    assert!(s.table_text().contains(doubt));
    // Every export prints one or the other.
    let after = s.table();
    let covered = after.coverage();
    assert!(covered.full.starts_with(doubt) && covered.full.ends_with(&before.coverage().full));
    assert!(covered.brief.starts_with(doubt) && covered.brief.ends_with(&before.coverage().brief));
    assert_eq!(after.columns(), before.columns());
    assert_eq!(s.graph(), graph);

    s.set_distance(Distance::Same).unwrap();
    assert_eq!(s.warnings(), warnings);
    assert!(s.left_out().unwrap().contains("as you said"));
    assert!(!s.table_text().contains(doubt));
    assert_eq!(s.table().columns(), before.columns());
    s.settle();
    s.undo();
    s.undo();
    assert_eq!((s.step(), s.distance()), (Step::Graph, Distance::Unknown));
}

#[test]
fn a_no_is_about_every_object_and_said_once() {
    let mut s = objects::two();
    s.set_distance(NEARER).unwrap();
    s.settle();
    let doubt = s.project().distance_doubt().unwrap();
    let is_said_once = |s: &Session| {
        let told = s.warnings();
        let said = told.iter().filter(|told| told.contains(&doubt)).count();
        assert!(said == 1 && told[0] == doubt, "{told:?}");
    };
    for place in [0, 1] {
        s.choose_object(place);
        is_said_once(&s);
        let table = s.table_to_save();
        let texts = [csv, clipboard].map(|made| made(&table, Decimal::Point));
        for text in texts.iter().chain([&table.coverage().brief]) {
            assert_eq!(text.matches(&doubt).count(), 1, "{text}");
            assert!(!text.contains(&format!(": {doubt}")), "{text}");
            // One is followed and one marked by hand, so the rest is not the same.
            for name in ["Object A: ", "Object B: "] {
                assert_eq!(text.matches(name).count(), 1, "{name} in {text}");
            }
        }
        let alone = s.table();
        for (all, alone) in [
            (&table.coverage().full, &alone.coverage().full),
            (&table.coverage().brief, &alone.coverage().brief),
        ] {
            let own = alone.strip_prefix(&doubt).unwrap().trim();
            let named = format!("{}: {own}", s.chosen_object().name);
            assert!(all.contains(&named), "{named} in {all}");
        }
    }
    // It has no points and no notes then.
    s.restart_object(1);
    is_said_once(&s);
}

#[test]
fn without_a_line_there_is_nothing_to_say_about_it() {
    let mut s = session();
    s.skip_length();
    follow(&mut s, 0, FRAMES);
    s.follow_ended();
    s.caught_up();
    // As in a file whose scale is something else now.
    s.set_distance(NEARER).unwrap();
    let doubt = |s: &Session| s.project().distance_doubt();
    assert_eq!((s.distance(), doubt(&s)), (NEARER, None));
    // It is about the line that comes back.
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    s.edit("known length", |p| {
        p.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    });
    assert_eq!(doubt(&s), NEARER.doubt());
}

/// A later version may have said that every length is wrong.
#[test]
fn what_cannot_be_read_is_a_warning_and_is_left_alone() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    enum Later {
        #[default]
        Unknown,
        Behind,
        Other {
            line: f64,
            motion: f64,
            lens: f64,
        },
    }
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Kept {
        distance: Later,
    }
    let (line, motion, lens) = (1.0, 2.0, 3.0);
    for distance in [Later::Behind, Later::Other { line, motion, lens }] {
        let mut s = finished();
        s.set_part("length line", "", &Kept { distance }).unwrap();
        let before = s.project().clone();
        assert!(s.warnings()[0].contains("cannot be read"));
        assert!(s.table_text().contains("cannot be read"));
        assert!(s.set_distance(Distance::Same).is_err());
        assert_eq!(s.project(), &before);
    }
}

#[test]
fn distances_from_a_file_are_checked() {
    let mut s = finished();
    let (line, motion) = (-1.0, 2.0);
    s.set_distance(Distance::Other { line, motion }).unwrap();
    let (line, motion) = (0.0, 0.0);
    assert_eq!(s.distance(), Distance::Other { line, motion });
    assert!(s.warnings()[0].starts_with("The line was not as far"));
}
