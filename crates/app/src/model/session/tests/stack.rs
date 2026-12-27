//! Several graphs under one another.

use super::*;
use crate::model::testing::{opened, project};
use crate::model::{Limits, MOST_GRAPHS};
use serde_json::{Value, json};
use std::sync::Arc;
use tracker_core::project::Project;

const Y: (Kind, Way) = (Kind::Position, Way::Up);
const X: (Kind, Way) = (Kind::Position, Way::Across);
const VY: (Kind, Way) = (Kind::Velocity, Way::Up);
const VX: (Kind, Way) = (Kind::Velocity, Way::Across);
const AY: (Kind, Way) = (Kind::Acceleration, Way::Up);

fn chosen(s: &Session) -> (Kind, Way) {
    (s.kind(), s.way())
}

/// Position, velocity and acceleration, with the last one chosen.
fn three() -> Session {
    let mut s = finished();
    s.draw(Y.0, Y.1);
    s.add_graph().unwrap();
    s.add_graph().unwrap();
    s
}

/// The project of a finished session, with this in the place of its graphs.
fn from_file(part: Value) -> Session {
    let mut project = finished().project().clone();
    project.tools.insert("graphs".into(), Arc::new(part));
    Session::new(Opened {
        project,
        ..opened()
    })
}

#[test]
fn there_is_one_until_more_are_added_and_it_keeps_nothing() {
    let s = finished();
    assert_eq!(s.graphs(), [chosen(&s)]);
    assert_eq!(s.chosen_graph(), 0);
    assert!(s.project().tools.is_empty());
}

#[test]
fn the_velocity_comes_after_the_position_and_then_the_acceleration() {
    let mut s = finished();
    s.draw(Y.0, Y.1);
    s.add_graph().unwrap();
    assert_eq!((s.graphs(), chosen(&s)), (vec![Y, VY], VY));
    s.add_graph().unwrap();
    assert_eq!((s.graphs(), chosen(&s)), (vec![Y, VY, AY], AY));
    assert_eq!(s.graphs().len(), MOST_GRAPHS);
    assert!(s.add_graph().is_err());
    assert_eq!(s.graphs(), [Y, VY, AY]);
    // From any other one it is another one too.
    for kind in Kind::ALL {
        for way in kind.ways() {
            let mut s = finished();
            s.draw(kind, *way);
            s.add_graph().unwrap();
            s.add_graph().unwrap();
            let graphs = s.graphs();
            assert_eq!((graphs.len(), graphs[0]), (3, (kind, *way)));
            assert!(graphs[1] != graphs[0] && graphs[2] != graphs[1] && graphs[2] != graphs[0]);
        }
    }
}

#[test]
fn adding_removing_choosing_and_changing_are_steps_to_undo() {
    let mut s = finished();
    s.draw(VX.0, VX.1);
    s.show_here(Y.0, Y.1);
    let mut states = vec![(s.graphs(), s.chosen_graph())];
    let steps: [fn(&mut Session); 7] = [
        |s| s.add_graph().unwrap(),
        |s| s.add_graph().unwrap(),
        |s| s.choose_graph(1),
        |s| s.show_here(Kind::Velocity, Way::Overall),
        |s| s.remove_graph().unwrap(),
        |s| s.choose_graph(0),
        |s| s.remove_graph().unwrap(),
    ];
    for step in steps {
        step(&mut s);
        states.push((s.graphs(), s.chosen_graph()));
    }
    assert_eq!(states[7], (vec![AY], 0));
    assert!(!s.project().tools.contains_key("graphs"));
    for _ in 0..2 {
        for state in states.iter().rev().skip(1) {
            s.undo();
            assert_eq!((s.graphs(), s.chosen_graph()), *state);
        }
        for state in &states[1..] {
            s.redo();
            assert_eq!((s.graphs(), s.chosen_graph()), *state);
        }
    }
    let labels: Vec<_> = (0..4)
        .map(|_| {
            let label = s.can_undo().unwrap();
            s.undo();
            label
        })
        .collect();
    let expected = [
        "removing a graph",
        "choosing a graph",
        "removing a graph",
        "what the graph shows",
    ];
    assert_eq!(labels, expected);
}

/// The lower one can go just as well.
#[test]
fn the_one_that_was_not_chosen_is_left() {
    let mut s = finished();
    s.draw(Y.0, Y.1);
    s.add_graph().unwrap();
    s.remove_graph().unwrap();
    assert_eq!(s.graphs(), [Y]);
    s.undo();
    s.redo();
    assert_eq!(s.graphs(), [Y]);
}

#[test]
fn one_that_is_there_already_changes_places() {
    let mut s = three();
    s.show_here(Y.0, Y.1);
    assert_eq!((s.graphs(), chosen(&s)), (vec![AY, VY, Y], Y));
    // Whoever needs a graph is taken to it instead.
    s.draw(VY.0, VY.1);
    assert_eq!((s.graphs(), chosen(&s)), (vec![AY, VY, Y], VY));
    s.draw(VX.0, VX.1);
    assert_eq!((s.graphs(), chosen(&s)), (vec![AY, VX, Y], VX));
}

#[test]
fn the_curve_goes_along_with_the_chosen_graph() {
    let mut s = three();
    s.choose_graph(0);
    s.set_curve(Some(Model::Parabola));
    assert!(!s.graph().curve.is_empty());
    // The slope is on the graph of the velocity once that is chosen.
    s.choose_graph(1);
    assert!(!s.graph().curve.is_empty());
    assert!(s.graph_of(Y.0, Y.1).curve.is_empty());
    s.show_here(X.0, X.1);
    assert_eq!(s.fit().unwrap().0, tracker_core::project::Axis::X);
    assert!(!s.graph().curve.is_empty());
    s.choose_graph(0);
    assert_eq!(s.fit().unwrap().0, tracker_core::project::Axis::Y);
    s.undo();
    assert_eq!((chosen(&s), s.graph().curve.is_empty()), (X, false));
    s.undo();
    assert_eq!((chosen(&s), s.graph().curve.is_empty()), (VY, false));
}

#[test]
fn they_have_the_same_times_and_values_of_their_own() {
    let mut s = three();
    let (x, y) = (Some([0.2, 0.6]), Some([-1.0, 1.0]));
    s.set_limits("vy", Limits { x, y }).unwrap();
    let limits = |s: &Session| ["y", "vy", "ay"].map(|name| s.limits_of(name));
    let only_x = Limits { x, y: None };
    let together = [only_x, Limits { x, y }, only_x];
    assert_eq!(limits(&s), together);
    // Another quantity gets them as well.
    s.show_here(VX.0, VX.1);
    assert_eq!(s.limits(), only_x);
    s.undo();
    // All of it is one step to undo.
    s.undo();
    assert_eq!(limits(&s), [Limits::default(); 3]);
    s.redo();
    assert_eq!(limits(&s), together);
    s.set_limits("ay", Limits::default()).unwrap();
    assert_eq!(s.limits_of("y"), Limits::default());
    assert_eq!(s.limits_of("vy"), Limits { x: None, y });
}

#[test]
fn a_new_graph_starts_with_the_times_on_show_and_the_last_keeps_them() {
    let mut s = finished();
    s.draw(Y.0, Y.1);
    let limits = Limits {
        x: Some([0.2, 0.6]),
        y: Some([0.5, 1.5]),
    };
    s.set_limits("y", limits).unwrap();
    s.add_graph().unwrap();
    let only_x = Limits { y: None, ..limits };
    assert_eq!((s.limits_of("y"), s.limits_of("vy")), (limits, only_x));
    s.choose_graph(0);
    s.remove_graph().unwrap();
    assert_eq!((s.graph_name(), s.limits()), ("vy", only_x));
    s.undo();
    s.undo();
    s.undo();
    assert_eq!((s.graphs(), s.limits()), (vec![Y], limits));
    assert_eq!(s.limits_of("vy"), Limits::default());
}

#[test]
fn undo_of_something_else_leaves_the_chosen_graph() {
    let mut s = three();
    s.choose_graph(0);
    s.set_window(9);
    s.settle();
    s.undo();
    assert_eq!((s.graphs(), chosen(&s)), (vec![Y, VY, AY], Y));
}

/// They are kept while the object is followed again.
#[test]
fn they_can_be_chosen_while_points_arrive_but_not_added() {
    let mut s = three();
    s.go_to(Step::Object);
    s.track(0, circle(place(0)));
    assert!(!s.is_settled());
    assert!(s.add_graph().is_err() && s.remove_graph().is_err());
    s.choose_graph(1);
    assert_eq!((s.graphs(), chosen(&s)), (vec![Y, VY, AY], VY));
}

#[test]
fn they_come_back_from_a_file() {
    let mut s = three();
    s.choose_graph(1);
    let text = s.project().to_bytes().unwrap();
    let project = Project::from_bytes(&text).unwrap();
    let again = Session::new(Opened {
        project,
        ..opened()
    });
    assert_eq!((again.graphs(), again.chosen_graph()), (s.graphs(), 1));
}

#[test]
fn a_part_that_cannot_be_read_is_one_graph_and_stays_as_it_is() {
    for part in [
        json!({"graphs": ["y"], "chosen": 0}),
        json!({"graphs": ["y", "y"], "chosen": 0}),
        json!({"graphs": ["y", "vy"], "chosen": 2}),
        json!({"graphs": ["y", "vy"], "chosen": -1}),
        json!({"graphs": ["y", "energy"], "chosen": 0}),
        json!({"graphs": ["y", "vy", "ay", "x"], "chosen": 0}),
        json!({"graphs": ["y", "vy"], "chosen": 0, "colour": "red"}),
        json!({"graphs": 3}),
        json!({"chosen": 1}),
        json!([1, 2]),
        json!("y"),
        json!(null),
    ] {
        let mut s = from_file(part.clone());
        assert_eq!(s.graphs().len(), 1, "{part}");
        assert!(!s.has_stack(), "{part}");
        assert!(s.why_no_more_graphs().is_some(), "{part}");
        assert!(s.add_graph().is_err(), "{part}");
        s.remove_graph().unwrap();
        s.choose_graph(1);
        s.show_here(VX.0, VX.1);
        assert_eq!(s.graphs(), [VX]);
        s.set_limits("vx", Limits::default()).unwrap();
        assert_eq!(*s.project().tools["graphs"], part);
    }
}

/// The times in a file may differ, or be of a version to come.
#[test]
fn strange_limits_in_a_file_do_no_harm() {
    let graphs = json!({"graphs": ["y", "vy"], "chosen": 1});
    for (limits, x) in [
        (
            json!({"y": {"x": [0.1, 0.2]}, "vy": {"x": [5.0, 6.0]}}),
            Some([0.1, 0.2]),
        ),
        (
            json!({"y": {"x": [2.0, 1.0]}, "vy": {"x": [5.0, 6.0]}}),
            None,
        ),
        (json!({"y": {"x": [0.1, 0.2], "z": 1}}), None),
    ] {
        let mut project = finished().project().clone();
        project
            .tools
            .insert("graphs".into(), Arc::new(graphs.clone()));
        project
            .tools
            .insert("limits".into(), Arc::new(limits.clone()));
        let mut s = Session::new(Opened {
            project,
            ..opened()
        });
        assert_eq!(
            [s.limits_of("y").x, s.limits_of("vy").x],
            [x; 2],
            "{limits}"
        );
        s.add_graph().unwrap();
        s.remove_graph().unwrap();
        assert_eq!(s.graphs().len(), 2);
        if limits["y"].get("z").is_some() {
            assert_eq!(*s.project().tools["limits"], limits);
        }
    }
}

#[test]
fn a_picture_can_have_all_of_them() {
    let mut s = three();
    s.choose_graph(1);
    let others = s.other_pictures().unwrap();
    let places: Vec<usize> = others.iter().map(|(place, _)| *place).collect();
    assert_eq!(places, [0, 2]);
    let empty = Session::new(Opened {
        project: project(),
        ..opened()
    });
    assert!(empty.other_pictures().unwrap().is_empty());
}
