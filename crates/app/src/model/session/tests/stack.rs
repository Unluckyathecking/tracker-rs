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
fn adding_removing_and_changing_are_steps_to_undo() {
    let mut s = finished();
    s.draw(VX.0, VX.1);
    s.show_here(Y.0, Y.1);
    let mut states = vec![(s.graphs(), s.chosen_graph())];
    let steps: [fn(&mut Session); 5] = [
        |s| s.add_graph().unwrap(),
        |s| s.add_graph().unwrap(),
        |s| s.show_here(Kind::Velocity, Way::Overall),
        |s| s.remove_graph().unwrap(),
        |s| s.remove_graph().unwrap(),
    ];
    for step in steps {
        step(&mut s);
        states.push((s.graphs(), s.chosen_graph()));
    }
    assert_eq!(states[5], (vec![Y], 0));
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
    let labels: Vec<_> = (0..5)
        .map(|_| {
            let label = s.can_undo().unwrap();
            s.undo();
            label
        })
        .collect();
    let expected = [
        "removing a graph",
        "removing a graph",
        "what the graph shows",
        "adding a graph",
        "adding a graph",
    ];
    assert_eq!(labels, expected);
}

/// It is only looking: no step, nothing worked out again, and what was undone can come back.
#[test]
fn choosing_is_no_step() {
    let mut s = three();
    s.set_window(9);
    s.settle();
    s.set_window(11);
    s.settle();
    s.undo();
    let before = (s.can_undo(), s.can_redo(), s.revision());
    s.choose_graph(0);
    assert_eq!((s.can_undo(), s.can_redo(), s.revision()), before);
    // It is kept with the project, and undo and redo of other things leave it.
    assert!(s.is_unsaved());
    s.redo();
    assert_eq!((s.chosen_graph(), s.project().window), (0, 11));
    s.undo();
    s.undo();
    assert_eq!(s.chosen_graph(), 0);
    assert_ne!(s.project().window, 9);
}

#[test]
fn a_best_fit_turns_along_without_a_step() {
    let mut s = three();
    s.choose_graph(0);
    s.set_curve(Some(Model::Parabola));
    s.choose_graph(2);
    s.show_here(X.0, X.1);
    s.set_window(9);
    s.settle();
    s.undo();
    let steps = (s.can_undo(), s.can_redo());
    let axis = |s: &Session| s.fit().unwrap().0;
    s.choose_graph(0);
    assert_eq!(axis(&s), tracker_core::project::Axis::Y);
    assert!(!s.graph().curve.is_empty());
    assert_eq!((s.can_undo(), s.can_redo()), steps);
    s.redo();
    assert_eq!(chosen(&s), Y);
    assert_eq!(axis(&s), tracker_core::project::Axis::Y);
    s.undo();
    s.undo();
    assert_eq!(s.graphs(), [Y, VY, AY]);
}

/// The object that was on show may be gone by then.
#[test]
fn undo_can_take_an_object_away_after_a_graph_was_chosen() {
    let mut s = three();
    s.add_object();
    assert_eq!(s.project().objects.len(), 2);
    s.choose_graph(0);
    while s.can_undo().is_some_and(|label| label != "adding a graph") {
        s.undo();
        assert_eq!((s.graphs().len(), s.chosen_graph()), (3, 0));
    }
    assert_eq!(s.project().objects.len(), 1);
}

/// Another one may have been chosen between undo and redo.
#[test]
fn redo_of_removing_leaves_the_same_graph_as_before() {
    for removed in [0, 1] {
        let mut s = finished();
        s.draw(Y.0, Y.1);
        s.add_graph().unwrap();
        s.choose_graph(removed);
        s.remove_graph().unwrap();
        let left = s.graphs();
        s.undo();
        s.choose_graph(1 - removed);
        s.redo();
        assert_eq!(s.graphs(), left);
    }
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

/// Every point is seen to come, but the times that were set are there again afterwards.
#[test]
fn the_times_outlive_a_change_while_points_arrive() {
    let x = Some([0.2, 0.6]);
    let times = |s: &Session| {
        let kept = s.part::<std::collections::BTreeMap<String, Limits>>("limits");
        let kept = kept.unwrap();
        s.graphs()
            .iter()
            .map(|(kind, way)| kept.get(crate::model::quantity(*kind, *way).symbol()))
            .map(|limits| limits.and_then(|limits| limits.x))
            .collect::<Vec<_>>()
    };
    let changes: [fn(&mut Session); 2] = [
        |s| s.choose_graph(1),
        |s| s.show_here(Kind::Velocity, Way::Across),
    ];
    for change in changes {
        let mut s = three();
        s.set_limits("y", Limits { x, y: None }).unwrap();
        s.go_to(Step::Object);
        s.track(0, circle(place(0)));
        let run = started(&mut s);
        s.follow_step(&step(0, Ok(tracked(0, 0, run))));
        assert!(!s.is_settled());
        change(&mut s);
        assert_eq!(times(&s), [x; 3]);
    }
}

/// Two objects, of which only the second has a curve.
fn with_a_curve_on_the_other() -> Session {
    let mut project = finished().project().clone();
    let mut other = project.objects[0].clone();
    other.name = "Other".into();
    other.fit = Some(tracker_core::project::FitChoice {
        axis: tracker_core::project::Axis::Y,
        model: Model::Parabola,
        between: None,
    });
    project.objects.push(other);
    let mut s = Session::new(Opened {
        project,
        ..opened()
    });
    s.choose_object(0);
    s.draw(Y.0, Y.1);
    s
}

#[test]
fn undo_of_graphs_leaves_the_object_and_the_tool() {
    let mut s = with_a_curve_on_the_other();
    s.add_graph().unwrap();
    s.show_here(VX.0, VX.1);
    s.remove_graph().unwrap();
    s.pick_up("gradient");
    let on = |s: &Session| (s.chosen_object().place, s.in_hand(), s.step());
    let before = on(&s);
    for _ in 0..3 {
        s.undo();
        assert_eq!(on(&s), before);
    }
    assert_eq!(s.graphs(), [Y]);
    for _ in 0..3 {
        s.redo();
        assert_eq!(on(&s), before);
    }
}
