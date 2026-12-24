//! What a file with several objects in it warns of.

use super::exports::{printed, sheet};
use super::objects::runs_nothing;
use super::*;
use crate::model::Opened;
use crate::model::testing::opened;
use tracker_core::export::{Graph, Origin, clipboard, csv, svg, xlsx};
use tracker_core::fit::Doubt;
use tracker_core::project::FAST;
use tracker_core::table::{Decimal, Table};

const LOST: &str = "Some places near where the object was lost may be wrong.";

/// An object with places to check, and one for which the wall was taken.
fn ball_and_wall(ball: &str, wall: &str) -> Session {
    let mut project = lost().project().clone();
    let mut still = project.objects[0].clone();
    project.objects[0].name = ball.into();
    still.name = wall.into();
    still.to_check.clear();
    for mark in still.marks.values_mut() {
        mark.pixel = place(0);
    }
    project.objects.push(still);
    Session::new(Opened {
        project,
        ..opened()
    })
}

/// The words of everything that can be made from a table.
fn all_made_from(table: &Table) -> [String; 5] {
    let graph = Graph {
        x: 2,
        y: 3,
        ..Graph::default()
    };
    let file = xlsx(table, &Origin::default(), Some(&graph)).unwrap();
    let page = |name| {
        let cells = sheet(&file, name).concat();
        let cells = cells.iter().map(ToString::to_string);
        cells.collect::<Vec<_>>().join("\n")
    };
    let drawing = printed(&svg(table, &graph, Decimal::Point).unwrap());
    let drawing: Vec<&str> = drawing.split_whitespace().collect();
    [
        csv(table, Decimal::Point),
        clipboard(table, Decimal::Point),
        page("About"),
        page("Graph"),
        drawing.join(" "),
    ]
}

/// Someone else may only ever see the file.
#[test]
fn each_warning_is_saved_once_with_the_name_of_its_object() {
    let still = Doubt::HardlyMoved.to_string();
    let mut s = ball_and_wall("Ball", "Wall");
    for chosen in [0, 1] {
        s.choose_object(chosen);
        for text in all_made_from(&s.table_to_save()) {
            for (name, told) in [("Warning: Wall", &still[..]), ("Ball", LOST)] {
                let named = format!("{name}: {told}");
                assert_eq!(text.matches(&named).count(), 1, "{named} in {text}");
                assert_eq!(text.matches(told).count(), 1, "{told} in {text}");
            }
        }
    }
}

/// Nothing says that an object was lost if none was.
#[test]
fn an_object_that_only_moved_fast_is_told_by_its_name() {
    let mut s = ball_and_wall("Object B", "Object A");
    s.edit("", |p| {
        p.objects[0].hard_to_follow = true;
        p.objects[0].was_lost = false;
    });
    let named = format!("Object B: {FAST}");
    for text in all_made_from(&s.table_to_save()) {
        assert_eq!(text.matches(&named).count(), 1, "{text}");
        assert!(!text.contains("object was lost"), "{text}");
    }
}

#[test]
fn an_object_alone_with_points_keeps_its_warning() {
    for (empty, told) in [
        (0, format!("Warning: Wall: {}", Doubt::HardlyMoved)),
        (1, format!("Ball: {LOST}")),
    ] {
        let mut s = ball_and_wall("Ball", "Wall");
        s.restart_object(empty);
        let text = s.table_text();
        assert_eq!(text.matches(&told).count(), 1, "{told} in {text}");
    }
}

#[test]
fn a_name_cannot_put_a_formula_in_a_warning() {
    for name in ["=1+1", "a,=1+1", "a;=1+1;", "\"=1+1", "a\",=1", "a\n=1"] {
        let text = ball_and_wall(name, name).table_text();
        assert!(text.contains("Warning: ") && text.contains(LOST), "{text}");
        runs_nothing(&text);
    }
}
