//! In the smallest window there still has to be a graph to read and a picture to click.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod clips;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Rect};
use egui_kittest::kittest::{AccessKitNode, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{Person, SMALLEST};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

/// Every button with one of these names that is on show.
fn buttons(person: &Person<'_>, names: &[&str]) -> Vec<(String, Rect)> {
    let of = |name: &&str| {
        let found = person.window.query_all_by_label(name);
        found
            .map(|b| ((*name).to_owned(), b.rect()))
            .collect::<Vec<_>>()
    };
    names.iter().flat_map(of).collect()
}

/// How much of the graph is in sight, with the times under it. It has a least height, and
/// goes on under the buttons where there is less room.
fn seen(person: &Person<'_>) -> f32 {
    let is_graph = |node: &AccessKitNode<'_>| {
        let label = node.label();
        label.is_some_and(|label| label.starts_with("Graph of"))
    };
    let graph = person.window.get_by(is_graph).rect();
    person.window.get_by_label("Parabola").rect().top() - graph.top()
}

fn assert_apart(all: &[(String, Rect)]) {
    for (i, (name, rect)) in all.iter().enumerate() {
        for (other, there) in &all[i + 1..] {
            let shared = rect.intersect(*there);
            assert!(
                !shared.is_positive(),
                "{name} {rect:?} and {other} {there:?}"
            );
        }
    }
}

#[test]
fn a_ball_that_was_lost_leaves_a_graph_to_read() {
    let folder = std::env::temp_dir().join(format!("tracker-small-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let video = clips::hidden(&folder);
    let mut person = Person::at(SMALLEST);
    person.drop_file(&video);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(demo::ROD.0, demo::ROD.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to stop", |p| p.is_tracked());
    person.session().trouble().expect("the post hides it");
    let mut heights = vec![("stopped", seen(&person))];
    person.click("Finish here");
    heights.push(("finished", seen(&person)));
    person.click("Next place to check");
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    heights.push(("a place on show", seen(&person)));
    person.click("Parabola");
    heights.push(("a curve", seen(&person)));
    person::tell(&format!("GRAPH {heights:?} at {SMALLEST}"));
    drop(person);
    // Windows refuses until the clip is let go, soon after the window has closed.
    let start = Instant::now();
    while let Err(why) = std::fs::remove_dir_all(&folder) {
        assert!(start.elapsed() < Duration::from_secs(20), "{why}");
        sleep(Duration::from_millis(50));
    }
    for (what, height) in &heights {
        assert!(*height >= 40.0, "{what}: {heights:?}");
    }
}

#[test]
fn no_button_covers_another_once_there_is_a_graph() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    let height = seen(&person);
    person::tell(&format!("GRAPH {height} of the sample at {SMALLEST}"));
    let mend = ["It went wrong here", "Move point", "Delete point"];
    let curves = ["Straight line", "Parabola", "More", "More detail"];
    let all = buttons(
        &person,
        &[&mend[..], &curves, &["Add another object"]].concat(),
    );
    assert_eq!(all.len(), 8, "{all:?}");
    assert_apart(&all);
    // Neither is broken in two, and all are in one line.
    let rects: Vec<Rect> = all[3..6].iter().map(|(_, rect)| *rect).collect();
    assert!(rects.iter().all(|r| r.height() < 30.0), "{rects:?}");
    assert!(rects.iter().all(|r| r.top() == rects[0].top()), "{rects:?}");
    // The buttons say what can be done. Words that would run into them are left out.
    assert!(!person.sees("Here is your graph."));
}

#[test]
fn no_step_is_covered_by_the_buttons_beside_them() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    let steps = [
        "Step: Video, done",
        "Step: Length, done",
        "Step: Object, done",
        "Step: Graph, now",
    ];
    let all = buttons(
        &person,
        &[&steps[..], &["Tools", "Undo", "Redo", "Menu"]].concat(),
    );
    assert_eq!(all.len(), 8, "{all:?}");
    assert_apart(&all);
    let window = person.window.ctx.content_rect();
    assert!(all.iter().all(|(_, rect)| window.contains_rect(*rect)));
}

/// The words were beside the box, one or two to a line, and took a third of the window.
#[test]
fn the_question_for_the_length_leaves_the_video_large() {
    let mut person = Person::at(SMALLEST);
    open_sample(&mut person);
    let height = |person: &Person<'_>| {
        let ends = [0.0, 480.0].map(|y| person.on_screen(Point::new(0.0, y)).y);
        ends[1] - ends[0]
    };
    let before = height(&person);
    person.drag_on_video(RULE.0, RULE.1);
    let asked = height(&person);
    person::tell(&format!("VIDEO {before}, then {asked} with the question"));
    assert!(person.sees("How long is it really?"));
    person.type_text("1");
    person.find("Set length");
    assert!(asked > 0.8 * before, "{asked} of {before}");
}
