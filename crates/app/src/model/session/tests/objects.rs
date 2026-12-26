//! Two objects in one clip.

use super::asking::{look, ready};
use super::*;
use crate::model::testing::{opened, project};
use crate::model::{Opened, Way};
use tracker_core::project::Mark;
use tracker_core::track::Guess;

/// Put a point by hand, `right` pixels to the right of where the throw is.
fn put(s: &mut Session, frame: usize, right: f64) {
    s.click(frame, place(frame) + Point::new(right, 0.0));
}

/// The throw followed in every frame, and a second object marked in frames 0 to 9.
pub(super) fn two() -> Session {
    let mut s = finished();
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    s.set_every(1);
    for frame in 0..10 {
        put(&mut s, frame, 200.0);
    }
    s.use_tool(None);
    s
}

fn names(s: &Session) -> Vec<&str> {
    s.objects().iter().map(|o| o.name.as_str()).collect()
}

fn numbers(s: &Session) -> Vec<u32> {
    s.objects().iter().map(|o| o.number).collect()
}

pub(super) fn reopened(s: &Session) -> Session {
    let bytes = s.project().to_bytes().unwrap();
    Session::new(Opened {
        project: Project::from_bytes(&bytes).unwrap(),
        ..opened()
    })
}

fn cells(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes());
    let rows = reader.records().map(|row| row.unwrap());
    rows.map(|row| row.iter().map(Into::into).collect())
        .collect()
}

#[test]
fn a_second_object_is_one_click_and_starts_where_the_first_did() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 7, 30);
    s.follow_ended();
    s.caught_up();
    s.add_object();
    assert_eq!(names(&s), ["Object A", "Object B"]);
    assert_eq!((s.chosen_object().place, s.frame()), (1, 7));
    assert_eq!(s.aim(), Aim::Object(Tool::Follow));
    follow(&mut s, 7, 20);
    s.follow_ended();
    s.caught_up();
    let marks = s.project().objects.iter().map(|o| o.marks.len());
    assert_eq!(marks.collect::<Vec<_>>(), [23, 13]);
    assert_eq!((s.step(), s.graph().dots.len()), (Step::Graph, 13));
    assert_eq!(s.other_dots()[0].1.len(), 23);
}

#[test]
fn names_go_on_from_the_first() {
    let mut s = finished();
    s.name_object(0, "Ball A");
    s.add_object();
    s.name_object(1, "Ball C");
    s.add_object();
    s.add_object();
    assert_eq!(names(&s), ["Ball A", "Ball C", "Ball D", "Ball E"]);
    let looks: Vec<usize> = s.objects().iter().map(|o| o.look).collect();
    assert_eq!(looks, [0, 1, 2, 3]);
}

#[test]
fn an_object_left_without_a_click_does_not_lock_the_graph() {
    let mut s = finished();
    s.add_object();
    assert_eq!(s.step(), Step::Object);
    assert!(s.can_go_to(Step::Graph));
    s.go_to(Step::Graph);
    assert_eq!((s.step(), s.object().marks.len()), (Step::Graph, FRAMES));
    s.choose_object(1);
    assert_eq!((s.step(), s.object().marks.len()), (Step::Object, 0));
}

#[test]
fn choosing_changes_what_is_measured_but_not_the_project() {
    let mut s = two();
    let revision = s.revision();
    assert_eq!(s.analysis().rows.len(), 10);
    s.choose_object(0);
    assert_eq!((s.analysis().rows.len(), s.revision()), (FRAMES, revision));
    s.choose_object_at(place(5) + Point::new(203.0, 0.0), 5.0);
    assert_eq!(s.chosen_object().place, 1);
    s.choose_object_at(Point::new(600.0, 20.0), 5.0);
    assert_eq!(s.chosen_object().place, 1);
}

#[test]
fn nothing_about_the_objects_changes_while_one_is_followed() {
    let mut s = two();
    s.choose_object(0);
    s.use_tool(Some(Tool::Follow));
    s.track(30, circle(place(30)));
    let before = s.project().clone();
    s.choose_object(1);
    s.add_object();
    s.remove_object(1);
    s.hide_object(1, true);
    s.restart_object(1);
    s.set_look(1, 4);
    s.name_object(1, "Red");
    assert_eq!((s.chosen_object().place, s.project()), (0, &before));
}

type Turn = fn(&mut Session);

/// Or tracking would begin for an object that nobody was asked about.
#[test]
fn a_question_about_one_object_goes_when_another_is_turned_to() {
    let (_, pictures) = ready();
    let clicked = || {
        let mut s = two();
        s.use_tool(Some(Tool::Follow));
        s.click(5, place(5));
        let (request, _) = look(&mut s, &pictures).unwrap();
        (s, request)
    };
    let found = Guess::Clear(object(place(5), 12.0));
    let turns: [(&str, Turn); 4] = [
        ("chosen", |s| s.choose_object(0)),
        ("added", Session::add_object),
        ("started again", |s| s.restart_object(1)),
        ("removed", |s| s.remove_object(1)),
    ];
    for (what, turn) in turns {
        let turned = |s: &mut Session| {
            turn(s);
            s.show(5);
        };
        let (mut late, request) = clicked();
        turned(&mut late);
        late.looked(request, found.clone());
        assert!(!late.is_looking() && !late.is_asking(), "late, {what}");

        let (mut open, request) = clicked();
        open.looked(request, found.clone());
        assert!(open.is_asking());
        turned(&mut open);
        assert!(!open.is_asking(), "open, {what}");

        let (mut drawn, _) = clicked();
        drawn.draw_circle(place(5), place(9));
        turned(&mut drawn);
        drawn.finish_circle(5);
        assert!(drawn.is_settled(), "half drawn, {what}");
    }
}

#[test]
fn undo_and_redo_go_to_the_object_that_they_change() {
    let mut s = two();
    s.choose_object(0);
    s.undo();
    assert_eq!((s.chosen_object().place, s.object().marks.len()), (1, 9));
    for _ in 0..9 {
        s.undo();
    }
    assert_eq!((s.chosen_object().place, s.step()), (1, Step::Object));
    s.undo();
    assert_eq!((names(&s), s.step()), (vec!["Object"], Step::Graph));
    assert_eq!(s.object().marks.len(), FRAMES);
    s.redo();
    assert_eq!((names(&s).len(), s.chosen_object().place), (2, 1));
    s.redo();
    assert_eq!((s.step(), s.object().marks.len()), (Step::Graph, 1));
}

#[test]
fn removing_the_first_object_leaves_the_second_as_it_was() {
    let mut s = two();
    let (second, listed) = (s.object().clone(), s.chosen_object().clone());
    s.remove_object(0);
    assert_eq!(s.object(), &second);
    let now = s.chosen_object();
    assert_eq!((now.number, now.look), (listed.number, listed.look));
    assert_eq!(s.analysis().rows.len(), 10);
    // The last one stays.
    s.remove_object(0);
    assert_eq!(s.objects().len(), 1);

    let again = reopened(&s);
    assert_eq!(again.objects(), s.objects());
    s.add_object();
    assert_eq!(numbers(&s), [1, 2]);

    s.undo();
    s.undo();
    assert_eq!(numbers(&s), [0, 1]);
    assert_eq!(
        (s.chosen_object().place, s.object().marks.len()),
        (0, FRAMES)
    );
}

#[test]
fn removing_the_chosen_object_goes_to_one_that_has_points() {
    let mut s = two();
    s.add_object();
    s.go_to(Step::Graph);
    s.choose_object(1);
    s.remove_object(1);
    assert_eq!((s.chosen_object().place, s.step()), (0, Step::Graph));
    s.remove_object(0);
    assert_eq!((names(&s), s.step()), (vec!["Object C"], Step::Object));
}

#[test]
fn a_hidden_object_is_not_drawn_but_stays_in_the_table() {
    let mut s = two();
    let table = s.table_text();
    s.hide_object(1, true);
    assert_eq!(s.chosen_object().place, 0);
    assert!(s.other_dots().is_empty());
    assert_eq!(s.marks().count(), 1);
    assert_eq!(s.table_text(), table);
    // Something has to be left to look at.
    assert!(!s.can_hide(0));
    s.hide_object(0, true);
    assert!(!s.objects()[0].is_hidden);
    assert!(reopened(&s).objects()[1].is_hidden);
    s.choose_object(1);
    assert!(!s.chosen_object().is_hidden);
    s.undo();
    assert_eq!(s.chosen_object().place, 0);
}

#[test]
fn starting_an_object_again_keeps_its_name_and_the_others() {
    let mut s = two();
    s.name_object(1, "Red");
    s.settle();
    s.choose_object(0);
    s.restart_object(1);
    assert_eq!(
        (names(&s), s.step()),
        (vec!["Object A", "Red"], Step::Object)
    );
    assert_eq!((s.object().marks.len(), s.frame()), (0, 0));
    assert_eq!(s.project().objects[0].marks.len(), FRAMES);
    s.undo();
    assert_eq!((s.object().marks.len(), s.step()), (10, Step::Graph));
}

#[test]
fn a_look_is_never_that_of_two_objects() {
    let mut s = two();
    s.set_look(1, 0);
    let looks: Vec<usize> = s.objects().iter().map(|o| o.look).collect();
    assert_eq!(looks, [1, 0]);
    s.undo();
    assert_eq!(s.chosen_object().look, 1);
    // Going back takes away no point and changes no step.
    assert_eq!((s.step(), s.object().marks.len()), (Step::Graph, 10));
}

#[test]
fn a_name_is_checked_and_typing_it_is_one_step() {
    let mut s = two();
    for bad in ["", "  ", "Object A", "a\u{202e}b", &"x".repeat(300)] {
        assert!(s.check_name(1, bad).is_err(), "{bad}");
        s.name_object(1, bad);
        assert_eq!(names(&s)[1], "Object B");
    }
    for typed in ["R", "Re", "Red"] {
        s.name_object(1, typed);
    }
    s.settle();
    assert_eq!(names(&reopened(&s)), ["Object A", "Red"]);
    s.undo();
    assert_eq!(names(&s), ["Object A", "Object B"]);
}

#[test]
fn objects_with_one_name_are_told_apart() {
    let mut opened = opened();
    for name in ["", "Ball", "Ball", "Object"] {
        opened.project.objects.push(TrackedObject::new(name));
    }
    let s = Session::new(opened);
    assert_eq!(names(&s), ["Object", "Ball", "Ball (2)", "Object (2)"]);
}

/// It is how two objects are compared, so it must not look like a fault.
#[test]
fn where_the_second_object_is_measured_from_is_told_but_no_warning() {
    let mut s = two();
    let told = s.measured_from().unwrap().to_owned();
    assert!(told.contains("first mark of another object, \"Object A\""));
    // That is the only other thing to be wary of here, and it is told once.
    let is_only_short = |s: &Session| {
        let told = s.warnings();
        matches!(&told[..], [short] if short.starts_with("The scale is short in the picture"))
    };
    assert!(is_only_short(&s), "{:?}", s.warnings());
    s.choose_object(0);
    assert_eq!(s.measured_from(), None);
    assert!(is_only_short(&s), "{:?}", s.warnings());
}

/// The graph has one direction, so the curves turn with it.
#[test]
fn one_choice_of_direction_is_for_all_objects() {
    let mut s = two();
    assert_eq!(s.way(), Way::Up);
    s.set_curve(Some(Model::Line));
    s.choose_object(0);
    s.set_curve(Some(Model::Parabola));
    s.draw(Kind::Position, Way::Across);
    for place in [1, 0] {
        s.choose_object(place);
        assert!(s.fit().is_some());
    }
}

#[test]
fn what_to_be_wary_of_names_the_other_object() {
    let mut s = two();
    let own = s.project().objects[1].left_out.is_empty();
    assert!(own);
    s.edit("", |p| {
        p.objects[1].left_out.insert(3);
    });
    assert!(s.warnings().contains(&"You left out 1 point.".to_owned()));
    s.choose_object(0);
    let told = "Object B: You left out 1 point.".to_owned();
    assert!(s.warnings().contains(&told), "{:?}", s.warnings());
    // The same words about this one are about another point.
    s.edit("", |p| {
        p.objects[0].left_out.insert(5);
    });
    let own = "You left out 1 point.".to_owned();
    let warnings = s.warnings();
    assert!(
        warnings.contains(&own) && warnings.contains(&told),
        "{warnings:?}"
    );
}

/// It may be what is behind the right one, and its numbers are on the graph and in the table.
#[test]
fn another_object_that_hardly_moved_is_a_warning_with_its_name() {
    let mut s = two();
    s.edit("", |p| {
        for mark in p.objects[0].marks.values_mut() {
            mark.pixel = place(0);
        }
    });
    let told = format!("Object A: {}", Doubt::HardlyMoved);
    assert!(s.warnings().contains(&told), "{:?}", s.warnings());
}

/// The next click would put a point of the object before on the one chosen.
#[test]
fn choosing_an_object_puts_down_what_was_in_hand() {
    for tool in [Tool::Mark, Tool::Follow] {
        let mut s = two();
        s.use_tool(Some(tool));
        assert_eq!(s.aim(), Aim::Object(tool));
        s.choose_object(0);
        assert_eq!((s.chosen_object().place, s.aim()), (0, Aim::Nothing));
        let before = s.project().clone();
        s.click(3, Point::new(5.0, 5.0));
        assert_eq!(*s.project(), before);
    }
}

#[test]
fn one_object_has_the_table_that_it_always_had() {
    let before = finished().table_text();
    let headings = cells(&before)[0].join(" ");
    assert!(!headings.contains("Object"), "{headings}");
}

/// Or the numbers of the second would look like those of the first.
#[test]
fn an_object_alone_with_points_has_its_name_in_the_table() {
    for (empty, name, other) in [(0, "Object B", "Object A"), (1, "Object A", "Object B")] {
        let mut s = two();
        s.restart_object(empty);
        for chosen in [0, 1] {
            s.choose_object(chosen);
            let headings = cells(&s.table_text())[0].join(", ");
            assert!(headings.contains(&format!("x ({name}) / m")), "{headings}");
            assert!(headings.matches(name).count() > 3, "{headings}");
            assert!(!headings.contains(other), "{headings}");
        }
    }
}

#[test]
fn both_objects_are_in_one_table_under_their_names() {
    let mut s = finished();
    s.add_object();
    s.use_tool(Some(Tool::Mark));
    for frame in [2, 5] {
        put(&mut s, frame, 200.0);
    }
    s.use_tool(None);
    let rows = cells(&s.table_text());
    assert_eq!(rows.len(), FRAMES + 1);
    let at = |name: &str| {
        let at = rows[0].iter().position(|heading| heading == name);
        at.unwrap_or_else(|| panic!("{name} in {:?}", rows[0]))
    };
    let (a, b) = (at("x (Object A) / m"), at("x (Object B) / m"));
    let number = |row: usize, column: usize| rows[row + 1][column].parse::<f64>().ok();
    for row in 0..FRAMES {
        assert_eq!(number(row, at("Frame")), Some(row as f64));
        assert_eq!(number(row, b).is_some(), [2, 5].contains(&row), "{row}");
    }
    let apart = number(5, b).unwrap() - number(5, a).unwrap();
    assert!((apart - 2.0).abs() < 1e-9, "{apart}");
    let by_hand = at("Placed by hand (Object B)");
    assert_eq!((&rows[3][by_hand][..], &rows[4][by_hand][..]), ("yes", ""));
    // It does not matter which is chosen.
    let table = s.table_text();
    s.choose_object(0);
    assert_eq!(s.table_text(), table);
}

/// What is wrong with a point of one object says nothing about the other at that moment.
#[test]
fn points_left_out_or_to_check_are_marked_for_their_own_object() {
    let mut project = lost().project().clone();
    let mut other = TrackedObject::new("Other");
    for frame in [0, 1, 19] {
        let mark = Mark::by_hand(frame as f64 / 60.0, place(frame), 12.0);
        other.marks.insert(frame, mark);
    }
    other.left_out.insert(1);
    project.objects.push(other);
    let s = Session::new(Opened {
        project,
        ..opened()
    });
    let rows = cells(&s.table_text());
    let column = |name: &str| -> Vec<&str> {
        let at = rows[0].iter().position(|heading| heading == name);
        let at = at.unwrap_or_else(|| panic!("{name} in {:?}", rows[0]));
        rows[1..].iter().map(|row| &row[at][..]).collect()
    };
    let out = column("Left out (Other)");
    assert_eq!((out[0], out[1], out[2]), ("", "yes", ""));
    assert!(!rows[0].contains(&"Left out (Object)".to_owned()));
    assert!(!column("x (Object) / m")[1].is_empty());
    for name in ["Check this place", "Check this place (Object)"] {
        let check = column(name);
        assert_eq!((check[0], check[19]), ("", "yes"), "{name}");
    }
    assert!(!rows[0].contains(&"Check this place (Other)".to_owned()));
}

/// No part of the text would be a formula, whatever a spreadsheet splits it at.
pub(super) fn runs_nothing(text: &str) {
    for piece in text.lines().flat_map(|line| line.split([',', ';'])) {
        let start = piece.trim_start_matches(|c: char| c == '"' || c.is_whitespace());
        let is_number = start.trim_end_matches('"').parse::<f64>().is_ok();
        let runs = start.starts_with(['=', '+', '-', '@']) && !is_number;
        assert!(!runs, "{piece} in {text}");
    }
}

/// Names come from the project, which may be from anybody.
#[test]
fn a_name_cannot_put_a_formula_in_the_table() {
    for name in [
        "=1+1", "a,=1+1", "a;=1+1;", "\"=1+1", "+1", "@SUM(A1)", "a\",=1",
    ] {
        let mut opened = opened();
        for name in [name, "Other"] {
            let mut object = TrackedObject::new(name);
            object.marks.insert(0, Mark::by_hand(0.0, place(0), 12.0));
            opened.project.objects.push(object);
        }
        let text = Session::new(opened).table_text();
        runs_nothing(&text);
        let wide = cells(&text).iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(wide[0], wide[1], "{name}");
    }
}

#[test]
fn a_file_with_very_many_objects_says_that_some_are_left_out() {
    let mut project = project();
    project.objects = vec![TrackedObject::new("Ball"); 2000];
    let mark = Mark::by_hand(0.0, place(0), 12.0);
    for object in &mut project.objects {
        object.marks.insert(0, mark);
    }
    let mut s = Session::new(Opened {
        project,
        ..opened()
    });
    assert!(s.objects().len() < 2000);
    assert!(s.warnings().iter().any(|w| w.contains("2000 objects")));
    s.add_object();
    assert_eq!(s.project().objects.len(), 2000);
}
