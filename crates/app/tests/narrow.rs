//! In a narrow window, nothing around the graph may stick out of it.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Shape, vec2};
use egui_kittest::kittest::Queryable;
use person::sample::graph_the_sample;
use person::{Person, SMALLEST};
use tracker_app::model::Kind;

/// The reading above the graph changes its width from frame to frame.
#[test]
fn all_of_the_graph_and_its_buttons_are_in_the_window() {
    for height in [SMALLEST.y, 600.0] {
        let mut person = Person::at(vec2(SMALLEST.x, height));
        graph_the_sample(&mut person);
        for width in (480..=640).step_by(16) {
            let size = vec2(width as f32, height);
            person.window.set_size(size);
            for frame in [9, 31, 50] {
                let desk = &mut person.window.state_mut().desk;
                desk.session_mut().unwrap().show(frame);
                person.look();
                let edge = size.x;
                for shape in &person.window.output().shapes {
                    let right = match &shape.shape {
                        Shape::Circle(dot) => dot.center.x + dot.radius,
                        Shape::Text(text) => text.visual_bounding_rect().right(),
                        _ => continue,
                    };
                    // Neither side is so for something without a place, which is not drawn.
                    let is_out = right > edge;
                    assert!(!is_out, "{right} at {size}, frame {frame}");
                }
                // What is wholly outside is not even drawn.
                for name in ["Line", "Parabola", "More"] {
                    for button in person.window.query_all_by_label(name) {
                        let right = button.rect().right();
                        assert!(right <= edge, "{name}: {right} at {size}");
                    }
                }
            }
        }
    }
}

#[test]
fn whatever_is_drawn_leaves_room_for_the_buttons_beside_it() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    for kind in Kind::ALL {
        for way in kind.ways() {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().draw(kind, *way);
            person.look();
            // It panics if any of them is cut off.
            for name in [
                "What to draw",
                "Direction",
                "Add another object",
                "Save or copy the graph",
            ] {
                person.find(name);
            }
        }
    }
}
