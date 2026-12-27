//! A tool of its own for the graph, made with nothing but what every tool has.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Pos2, Shape, Stroke, Ui};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::sync::Arc;
use tracker_app::model::{Aim, Kind, Session, Step, Way};
use tracker_app::native::Native;
use tracker_app::tools::{GraphCanvas, GraphLine, Plugin};
use tracker_app::ui::Window;

const END: &str = "End of the rise";
const WIDTH: f32 = 2.5;

/// How much higher one point of the graph is than another.
#[derive(Default)]
struct Rise {
    ends: Option<(usize, usize)>,
}

impl Plugin for Rise {
    fn key(&self) -> &'static str {
        "rise"
    }

    fn name(&self) -> &'static str {
        "Rise"
    }

    fn about(&self) -> &'static str {
        "See how much higher one point of the graph is than another."
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        let can = session.step() == Step::Graph && session.kind() == Kind::Position;
        (!can).then(|| "Draw the position first.".into())
    }

    fn takes_graph(&self) -> bool {
        true
    }

    fn drag_graph(&mut self, _: &mut Session, from: usize, to: usize) {
        self.ends = Some((from, to));
    }

    fn paint_graph(&mut self, canvas: &GraphCanvas<'_>, _: &mut Session) {
        let Some((from, to)) = self.ends else {
            return;
        };
        let dots = canvas.graph.dots.iter();
        let ends = dots.filter(|dot| [from, to].contains(&dot.frame));
        let ends: Vec<Pos2> = ends
            .map(|dot| canvas.to_screen(dot.time, dot.value))
            .collect();
        let stroke = Stroke::new(WIDTH, canvas.colour());
        canvas.painter().add(Shape::line(ends, stroke));
        if let Some(to) = canvas.handle(END, "Drag to another point.", to) {
            self.ends = Some((from, to));
        }
    }

    fn readings(&mut self, ui: &mut Ui, session: &mut Session) {
        let graph = session.graph();
        let value = |frame| graph.dots.iter().find(|dot| dot.frame == frame);
        let ends = self.ends.and_then(|(a, b)| value(a).zip(value(b)));
        ui.label(match ends {
            Some((a, b)) => format!("Rise: {:.3} {}", b.value - a.value, graph.unit),
            None => "Drag from one point to another.".into(),
        });
    }
}

fn only_this() -> Vec<Box<dyn Plugin>> {
    vec![Box::<Rise>::default()]
}

fn along(person: &Person<'_>, part: f32) -> Pos2 {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    let graph = graph.rect();
    graph.left_center().lerp(graph.right_center(), part)
}

fn draw(person: &mut Person<'_>, kind: Kind) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, Way::Up);
    person.look();
}

/// What it says, which must be all inside the window.
fn reading(person: &Person<'_>) -> String {
    let is_it = |text: String| text.starts_with("Rise: ");
    let is_label = |role| role == eframe::egui::Role::Label;
    let node = person
        .window
        .get_by(|node| is_label(node.role()) && node.value().is_some_and(is_it));
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(node.rect()), "{:?}", node.rect());
    node.accesskit_node().value().unwrap()
}

/// The ends of the line that it draws.
fn line(person: &Person<'_>) -> Option<[Pos2; 2]> {
    let shapes = &person.window.output().shapes;
    shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Path(path) if path.stroke.width == WIDTH => path.points[..].try_into().ok(),
        Shape::LineSegment { points, stroke } if stroke.width == WIDTH => Some(*points),
        _ => None,
    })
}

#[test]
fn a_tool_can_have_the_graph_with_one_line_in_the_list() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let engine = Box::new(Native::new(Arc::new(|| {})));
        let window = Window::with_tools(engine, only_this);
        let mut person = Person::at_window(0.25, size, window);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position);
        person.click("Parabola");
        assert!(!person.session().graph().curve.is_empty());
        person.click("Tools");
        person.click("Rise");
        // The curve and its numbers are put away.
        assert!(person.window.query_by_label("Parabola").is_none());
        let fitted = "Start of the fitted part";
        assert!(person.window.query_by_label(fitted).is_none());
        assert!(person.sees("Drag from one point to another."));
        assert_eq!(line(&person), None);

        // It hears a drag, and draws where the points are.
        let (from, to) = (along(&person, 0.3), along(&person, 0.6));
        person.drag(from, to);
        let first = reading(&person);
        let [start, end] = line(&person).expect("a line on the graph");
        assert!((start.x - from.x).abs() < 6.0, "{start} from {from}");
        assert!((end.x - to.x).abs() < 6.0, "{end} from {to}");

        // Its handle moves by the pointer and by the keyboard.
        let handle = person.find(END);
        let far = along(&person, 0.8);
        person.drag(handle, far);
        let second = reading(&person);
        assert_ne!(second, first);
        person.tab_to(END);
        person.press(Key::ArrowLeft);
        assert_ne!(reading(&person), second);
        person.press(Key::ArrowRight);
        assert_eq!(reading(&person), second);

        // While it cannot be used, the curve has the graph.
        draw(&mut person, Kind::Velocity);
        assert!(!person.sees("Rise: "));
        assert_eq!(line(&person), None);
        person.find("Parabola");
        draw(&mut person, Kind::Position);
        assert_eq!(reading(&person), second);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(line(&person), None);
        person.find("Parabola");
    }
}

/// What somebody expects: a height that stays the same, this much above the highest point.
struct Guess(f64);

impl Plugin for Guess {
    fn key(&self) -> &'static str {
        "guess"
    }

    fn name(&self) -> &'static str {
        "Guess"
    }

    fn about(&self) -> &'static str {
        "Draw what you expect."
    }

    fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        let dots = session.graph().dots;
        let highest = dots.iter().map(|dot| dot.value).fold(f64::MIN, f64::max);
        let point = |dot: &tracker_app::model::Dot| [dot.time, highest + self.0];
        vec![GraphLine {
            name: "My guess".into(),
            points: dots.iter().map(point).collect(),
        }]
    }
}

/// The height on the screen of each dash of a level line.
fn dashes(person: &Person<'_>) -> Vec<f32> {
    let shapes = person.window.output().shapes.iter();
    let segments = shapes.filter_map(|shape| match &shape.shape {
        Shape::LineSegment { points, stroke } if stroke.width == 1.8 => Some(*points),
        _ => None,
    });
    let level = segments.filter(|[a, b]| a.y == b.y && (a.x - b.x).abs() <= 7.01);
    level.map(|[a, _]| a.y).collect()
}

fn writes(person: &Person<'_>, words: &str) -> bool {
    let mut shapes = person.window.output().shapes.iter();
    shapes.any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == words))
}

/// The tool is never taken in hand here, and the curve keeps its place beside the line.
#[test]
fn a_tool_adds_a_dashed_line_with_its_name_to_the_graph() {
    let near = || -> Vec<Box<dyn Plugin>> { vec![Box::new(Guess(0.1))] };
    // Out of sight, or the points would be a flat line.
    let far = || -> Vec<Box<dyn Plugin>> { vec![Box::new(Guess(1000.0))] };
    for size in [SMALLEST, LAPTOP] {
        for (tools, is_seen) in [(near as fn() -> _, true), (far, false)] {
            let engine = Box::new(Native::new(Arc::new(|| {})));
            let window = Window::with_tools(engine, tools);
            let mut person = Person::at_window(0.25, size, window);
            graph_the_sample(&mut person);
            draw(&mut person, Kind::Position);
            person.click("Parabola");
            assert!(!person.session().graph().curve.is_empty());
            assert_eq!(writes(&person, "My guess"), is_seen, "{size}");
            assert_eq!(dashes(&person).len() > 10, is_seen, "{size}");
        }
    }
}
