//! A person with several graphs under one another.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, Shape, ThemePreference,
    TouchPhase, Vec2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST, tell};
use std::time::Instant;
use tempfile::tempdir;
use tracker_app::model::{Kind, Limits, Session, Way};
use tracker_core::fit::Model;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const MENU: &str = "What to draw";
const ADD: &str = "Add a graph below";
const REMOVE: &str = "Remove this graph";
const SAVE: &str = "Save or copy the graph";
const Y: (Kind, Way) = (Kind::Position, Way::Up);
const VY: (Kind, Way) = (Kind::Velocity, Way::Up);
const AY: (Kind, Way) = (Kind::Acceleration, Way::Up);
const NAMES: [&str; 3] = [
    "Position up, y (m)",
    "Velocity up, vy (m s⁻¹)",
    "Acceleration up, ay (m s⁻²)",
];

fn at(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    person
}

fn add(person: &mut Person<'_>) {
    person.click(MENU);
    person.click(ADD);
}

fn three(size: Vec2) -> Person<'static> {
    let mut person = at(size);
    add(&mut person);
    add(&mut person);
    assert_eq!(person.session().graphs(), [Y, VY, AY]);
    person
}

fn session<'a>(person: &'a mut Person<'_>) -> &'a mut Session {
    person.window.state_mut().desk.session_mut().unwrap()
}

/// The graphs in sight, from the top, by what they are called.
fn drawn(person: &Person<'_>) -> Vec<(String, Rect)> {
    let is_graph = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
        node.label()
            .is_some_and(|label| label.starts_with("Graph of"))
    };
    let all = person.window.query_all_by(is_graph);
    let all = all.map(|node| (node.accesskit_node().label().unwrap(), node.rect()));
    let mut all: Vec<_> = all.collect();
    all.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    all
}

fn wheel(person: &mut Person<'_>, at: Pos2) {
    person.window.event(Event::PointerMoved(at));
    person.window.step();
    person.window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 3.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    person.window.run_steps(8);
}

#[test]
fn there_is_one_graph_and_nothing_else_until_another_is_added() {
    for size in SIZES {
        let mut person = at(size);
        assert_eq!(drawn(&person).len(), 1);
        for name in ["Next graph", "Previous graph", REMOVE, NAMES[0]] {
            assert!(person.window.query_by_label(name).is_none(), "{name}");
        }
        person.click(MENU);
        person.find(ADD);
        assert!(person.window.query_by_label(REMOVE).is_none());
    }
}

/// At each size and in both looks, as many as can be read and no others.
#[test]
fn graphs_are_added_and_removed_with_the_mouse() {
    for (size, seen) in [(SMALLEST, 1), (LAPTOP_AT_200, 1), (LAPTOP, 3)] {
        for look in [ThemePreference::Light, ThemePreference::Dark] {
            let mut person = three(size);
            person.window.ctx.set_theme(look);
            person.look();
            let graphs = drawn(&person);
            assert_eq!(graphs.len(), seen, "at {size}");
            assert_eq!(
                person.window.query_by_label("Next graph").is_some(),
                seen < 3
            );
            for (_, rect) in &graphs {
                assert!(rect.height() >= 60.0, "{rect} at {size}");
                // The same times are above one another.
                let sides = (rect.left(), rect.right());
                assert_eq!(sides, (graphs[0].1.left(), graphs[0].1.right()));
            }
            person.click(MENU);
            assert!(
                person
                    .window
                    .get_by_label(ADD)
                    .accesskit_node()
                    .is_disabled()
            );
            person.click(REMOVE);
            assert_eq!(person.session().graphs(), [Y, VY]);
            person.press_with(Modifiers::COMMAND, Key::Z);
            assert_eq!(person.session().graphs(), [Y, VY, AY]);
            for _ in 0..2 {
                person.click(MENU);
                person.click(REMOVE);
            }
            assert_eq!(person.session().graphs(), [Y]);
            assert_eq!(drawn(&person).len(), 1);
        }
    }
}

/// Three remain readable when a curve and its numbers take their room too.
#[test]
fn a_laptop_shows_all_three_with_a_curve() {
    let mut person = three(LAPTOP);
    person.click(NAMES[0]);
    person.click("Parabola");
    let graphs = drawn(&person);
    assert_eq!(graphs.len(), 3);
    assert!(graphs.iter().all(|(_, rect)| rect.height() >= 85.0));
}

#[test]
fn the_keyboard_alone_adds_chooses_changes_and_removes() {
    for size in SIZES {
        let mut person = at(size);
        for _ in 0..2 {
            person.tab_to(MENU);
            person.press(Key::Enter);
            person.tab_to(ADD);
            person.press(Key::Enter);
        }
        assert_eq!(person.session().graphs(), [Y, VY, AY], "at {size}");
        if size == LAPTOP {
            person.tab_to(NAMES[1]);
        } else {
            person.tab_to("Previous graph");
        }
        person.press(Key::Enter);
        assert_eq!(person.session().chosen_graph(), 1, "at {size}");
        // The arrow keys go from point to point on any of them.
        let frame = person.session().frame();
        person.tab_to("Graph of");
        person.press(Key::ArrowLeft);
        assert_ne!(person.session().frame(), frame);

        // Something on the video has a name that starts the same.
        person.tab_to(MENU);
        person.tab_to("Direction");
        person.press(Key::Enter);
        person.tab_to("Across (x)");
        person.press(Key::Enter);
        let across = (Kind::Velocity, Way::Across);
        assert_eq!(person.session().graphs(), [Y, across, AY], "at {size}");
        person.tab_to(MENU);
        person.press(Key::Enter);
        person.tab_to(REMOVE);
        person.press(Key::Enter);
        assert_eq!(person.session().graphs(), [Y, AY], "at {size}");
    }
}

#[test]
fn small_windows_page_through_them() {
    for size in [SMALLEST, LAPTOP_AT_200] {
        let mut person = three(size);
        for (press, place) in [
            ("Previous graph", 1),
            ("Previous graph", 0),
            ("Next graph", 1),
        ] {
            person.click(press);
            assert_eq!(person.session().chosen_graph(), place);
            assert!(person.sees(&format!("{} of 3", place + 1)));
            let graphs = drawn(&person);
            assert_eq!(graphs.len(), 1);
            let name = format!("Graph of {}", NAMES[place]);
            assert!(graphs[0].0.starts_with(&name), "{graphs:?}");
        }
    }
}

#[test]
fn a_click_on_a_point_in_any_goes_to_its_frame_and_chooses_no_graph() {
    let mut person = three(LAPTOP);
    let count = person.session().graph().dots.len();
    for (place, (kind, way)) in [Y, VY, AY].into_iter().enumerate() {
        let dots = person.session().graph_of(kind, way).dots;
        let dot = dots[(place + 1) * count / 5];
        let first = dots[0].time;
        let last = dots[dots.len() - 1].time;
        let rect = drawn(&person)[place].1;
        // The points have a margin of 4 % on both sides.
        let part = (0.04 + (dot.time - first) / (last - first)) / 1.08;
        let to = rect.left_center() + vec2(part as f32 * rect.width(), 0.0);
        person.click_at(to);
        assert_eq!(person.session().frame(), dot.frame, "graph {place}");
        assert_eq!(person.session().chosen_graph(), 2);
    }
}

#[test]
fn zooming_one_gives_all_the_same_times() {
    for place in 0..3 {
        let mut person = three(LAPTOP);
        let steps = person.session().can_undo();
        let rect = drawn(&person)[place].1;
        wheel(&mut person, rect.center());
        let limits = ["y", "vy", "ay"].map(|name| person.session().limits_of(name));
        let x = limits[place].x.expect("the wheel zooms");
        assert!(limits.iter().all(|limits| limits.x == Some(x)));
        for (other, limits) in limits.iter().enumerate() {
            assert_eq!(limits.y.is_some(), other == place, "{other}");
        }
        // Nor does zooming choose another graph.
        assert_eq!(person.session().chosen_graph(), 2);
        // The keys are for the graph under the pointer, though it is not the chosen one.
        person.press_with(Modifiers::COMMAND, Key::ArrowUp);
        let after = ["y", "vy", "ay"].map(|name| person.session().limits_of(name));
        for other in 0..3 {
            assert_eq!(after[other].y != limits[other].y, other == place);
        }
        person.press_with(Modifiers::COMMAND, Key::Z);
        if person.session().can_undo() != steps {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        assert!(person.session().limits_of("y").is_none());
        assert_eq!(person.session().graphs(), [Y, VY, AY]);
    }
}

/// Each says it of its own values, and the buttons can be told apart.
#[test]
fn a_graph_beside_the_chosen_one_says_what_it_leaves_out() {
    let mut person = three(LAPTOP);
    let rect = drawn(&person)[0].1;
    wheel(&mut person, rect.center());
    person.find("Show all points");
    person.click("Show all points of y");
    assert!(person.session().limits_of("y").is_none());
}

fn use_tool(person: &mut Person<'_>, name: &str) {
    person.click("Tools");
    person.type_text(name);
    person.press(Key::Enter);
}

/// A drag on the chosen graph is for the tool, and one on another only goes along it.
#[test]
fn tools_work_on_the_chosen_graph() {
    for tool in ["gradient", "statistics"] {
        let mut person = three(LAPTOP);
        person.click(NAMES[1]);
        use_tool(&mut person, tool);
        assert_eq!(person.session().in_hand(), Some(tool));
        let start = match tool {
            "gradient" => "Start of the part to read",
            _ => "Start of the part to sum up",
        };
        let kept = |person: &Person<'_>| person.session().project().tools.get(tool).cloned();
        let drag = |person: &mut Person<'_>, place: usize| {
            let rect = drawn(person)
                .into_iter()
                .find(|(name, _)| name.starts_with(&format!("Graph of {}", NAMES[place])))
                .expect("it is in sight")
                .1;
            let at = |part: f32| rect.left_center() + vec2(part * rect.width(), 0.0);
            person.drag(at(0.3), at(0.6));
        };
        let before = (kept(&person), person.window.query_by_label(start).is_some());
        drag(&mut person, 0);
        let after = (kept(&person), person.window.query_by_label(start).is_some());
        assert_eq!(after, before, "{tool} took a drag on another graph");
        drag(&mut person, 1);
        let handle = person.window.query_by_label(start);
        let handle = handle.expect("the part has a handle").rect();
        let chosen = drawn(&person)
            .into_iter()
            .find(|(name, _)| name.starts_with(&format!("Graph of {}", NAMES[1])));
        assert!(chosen.unwrap().1.contains(handle.center()), "{tool}");
        assert_eq!(person.session().chosen_graph(), 1);
    }
}

/// Your own curve is of the chosen graph, and drawn on no other.
#[test]
fn your_own_curve_is_on_the_chosen_graph() {
    for size in SIZES {
        let mut person = three(size);
        session(&mut person).choose_graph(1);
        person.look();
        use_tool(&mut person, "own curve");
        person.tab_to("vy =");
        person.type_text("u - g*t");
        person.press(Key::Enter);
        person.wait("the fit", |p| !p.session().is_working("own_curve"));
        person.press(Key::Escape);
        let name = format!("Graph of {}", NAMES[1]);
        for (graph, rect) in drawn(&person) {
            let dashes = dashes(&person, rect);
            assert_eq!(dashes > 5, graph.starts_with(&name), "{graph}: {dashes}");
        }
        assert_eq!(person.session().chosen_graph(), 1);
    }
}

fn dashes(person: &Person<'_>, rect: Rect) -> usize {
    let shapes = person.window.output().shapes.iter();
    let is_dash = |shape: &Shape| match shape {
        Shape::LineSegment { points: [a, b], .. } => {
            rect.contains(*a) && rect.contains(*b) && a.distance(*b) < 12.0
        }
        _ => false,
    };
    shapes.filter(|shape| is_dash(&shape.shape)).count()
}

/// The curve of the position, and its slope on the velocity once that is chosen.
#[test]
fn a_curve_is_on_the_chosen_graph() {
    let mut person = three(LAPTOP);
    person.click(NAMES[0]);
    person.click("Parabola");
    let fit = person.session().object().fit.unwrap();
    assert_eq!(fit.model, Model::Parabola);
    let handle = |person: &Person<'_>| person.find("Start of the fitted part");
    let inside = |person: &Person<'_>, place: usize| {
        drawn(person)[place].1.expand(1.0).contains(handle(person))
    };
    assert!(inside(&person, 0));
    person.click(NAMES[1]);
    assert!(inside(&person, 1));
}

fn words(svg: &str) -> String {
    let lines = svg.lines().filter(|line| line.contains("</text>"));
    let inside = lines.filter_map(|line| line.split_once('>')?.1.strip_suffix("</text>"));
    inside.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_picture_has_the_chosen_graph_or_all_of_them() {
    let folder = tempdir().unwrap();
    for size in SIZES {
        let mut person = three(size);
        for (n, (line, count)) in [("SVG drawing…", 1), ("All graphs, SVG drawing…", 3)]
            .into_iter()
            .enumerate()
        {
            for from in [&[SAVE][..], &["Menu", "Save graph as picture"]] {
                for name in from {
                    person.click(name);
                }
                person.click(line);
                let question = person.question();
                let file = folder
                    .path()
                    .join(format!("{n}-{}-{}.svg", size.x, from.len()));
                person.answer(question, &file);
                person.wait("the picture", |_| file.is_file());
                let words = words(&std::fs::read_to_string(&file).unwrap());
                let found = NAMES.iter().filter(|name| words.contains(**name));
                assert_eq!(found.count(), count, "{words}");
                assert!(words.contains(NAMES[2]));
                assert_eq!(words.matches("Time (s)").count(), 1);
            }
        }
    }
    let mut person = at(LAPTOP);
    person.click(SAVE);
    assert!(person.window.query_by_label("Copy all graphs").is_none());
}

#[test]
fn a_project_opens_with_its_graphs_and_an_older_one_with_one() {
    let folder = tempdir().unwrap();
    let file = folder.path().join("three.motion");
    let mut person = three(LAPTOP);
    person.click(NAMES[1]);
    person.session().project().save(&file).unwrap();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project", |p| p.shows_video());
    assert_eq!(person.session().graphs(), [Y, VY, AY]);
    assert_eq!(person.session().chosen_graph(), 1);
    assert_eq!(drawn(&person).len(), 3);

    let mut project = Project::from_bytes(&std::fs::read(&file).unwrap()).unwrap();
    assert!(project.tools.remove("graphs").is_some());
    let old = folder.path().join("old.motion");
    project.save(&old).unwrap();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&old);
    person.wait("the project", |p| p.shows_video());
    assert_eq!(drawn(&person).len(), 1);
}

/// Thousands of points must not make the window slow. The limit is far above what it takes,
/// as the computers that run tests differ. What it took is told.
#[test]
fn three_graphs_of_thousands_of_points_are_drawn_quickly() {
    const POINTS: usize = 5000;
    let mut person = at(LAPTOP);
    let mut project = person.session().project().clone();
    let last = *project.objects[0].marks.values().last().unwrap();
    project.objects[0].to_check.clear();
    let marks = (0..POINTS).map(|n| {
        let mut mark = last;
        mark.time = n as f64 / 240.0;
        mark.pixel.x = 100.0 + (n as f64 / 60.0).sin() * 80.0;
        mark.pixel.y = 200.0 + (n as f64 / 90.0).cos() * 80.0;
        (n, mark)
    });
    project.objects[0].marks = marks.collect();
    project.clip.frames = POINTS;
    let now = session(&mut person);
    let mut clip = now.clip.clone();
    clip.times = (0..POINTS).map(|n| n as f64 / 240.0).collect();
    *now = Session::new(tracker_app::model::Opened {
        clip,
        project,
        file: None,
        recovered: None,
    });
    let mut took = Vec::new();
    for count in 1..=3 {
        if count > 1 {
            session(&mut person).add_graph().unwrap();
        }
        person.look();
        assert_eq!(drawn(&person).len(), count);
        assert!(person.session().graph().dots.len() > POINTS - 10);
        const TIMES: u32 = 40;
        let start = Instant::now();
        for _ in 0..TIMES {
            person.window.step();
            // As much as the graphics card is given to do.
            let output = person.window.output();
            let points = person.window.ctx.pixels_per_point();
            let shapes = output.shapes.clone();
            std::hint::black_box(person.window.ctx.tessellate(shapes, points));
        }
        took.push(start.elapsed() / TIMES);
    }
    tell(&format!(
        "DRAWING 1, 2 and 3 graphs of {POINTS} points: {took:?}"
    ));
    assert!(took[2].as_millis() < 250, "{took:?}");
}

/// The one that is left may be one that was beside the chosen one.
#[test]
fn the_last_graph_can_be_zoomed_with_keys_and_says_what_it_leaves_out() {
    for by_undo in [false, true] {
        let mut person = at(LAPTOP);
        add(&mut person);
        if by_undo {
            person.press_with(Modifiers::COMMAND, Key::Z);
        } else {
            person.click(MENU);
            person.click(REMOVE);
        }
        assert_eq!(person.session().graphs(), [Y]);
        let rect = drawn(&person)[0].1;
        person.window.event(Event::PointerMoved(rect.center()));
        person.look();
        person.press(Key::Plus);
        assert!(!person.session().limits().is_none(), "undo: {by_undo}");
        let limits = Limits {
            x: Some([0.2, 0.6]),
            y: None,
        };
        session(&mut person).set_limits("y", limits).unwrap();
        person.look();
        person.find("Show all points");
    }
}

/// The acceleration needs more points than the position does.
#[test]
fn all_graphs_can_be_saved_when_the_chosen_one_has_too_few_points() {
    let folder = tempdir().unwrap();
    let mut person = at(LAPTOP);
    let mut project = person.session().project().clone();
    let marks = std::mem::take(&mut project.objects[0].marks);
    project.objects[0].marks = marks.into_iter().take(2).collect();
    project.objects[0].to_check.clear();
    let now = session(&mut person);
    *now = Session::new(tracker_app::model::Opened {
        clip: now.clip.clone(),
        project,
        file: None,
        recovered: None,
    });
    person.look();
    add(&mut person);
    session(&mut person).show_here(AY.0, AY.1);
    person.look();
    assert!(!person.session().has_graph());
    person.click(SAVE);
    let alone = person.window.get_by_label("SVG drawing…");
    assert!(alone.accesskit_node().is_disabled());
    person.click("All graphs, SVG drawing…");
    let question = person.question();
    let file = folder.path().join("all.svg");
    person.answer(question, &file);
    person.wait("the picture", |_| file.is_file());
    let words = words(&std::fs::read_to_string(&file).unwrap());
    assert!(words.contains(NAMES[0]), "{words}");
}

/// Nobody has to look for a button again that they have just pressed.
#[test]
fn the_keyboard_stays_on_the_button_for_the_next_graph() {
    for size in [SMALLEST, LAPTOP_AT_200] {
        let mut person = three(size);
        session(&mut person).choose_graph(0);
        person.look();
        person.tab_to("Next graph");
        person.press(Key::Enter);
        person.press(Key::Enter);
        assert_eq!(person.session().chosen_graph(), 2, "at {size}");
        person.tab_to("Previous graph");
        person.press(Key::Enter);
        person.press(Key::Enter);
        assert_eq!(person.session().chosen_graph(), 0, "at {size}");
    }
    let mut person = three(LAPTOP);
    person.tab_to(NAMES[0]);
    person.press(Key::Enter);
    assert_eq!(person.session().chosen_graph(), 0);
    let name = person.window.get_by_label(NAMES[0]);
    assert!(name.accesskit_node().is_focused());
}
