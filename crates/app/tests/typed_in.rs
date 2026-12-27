//! A person can see which box is being typed in.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Rect, Shape, ThemePreference};
use egui_kittest::kittest::Queryable;
use person::sample::open_sample;
use person::{LAPTOP, Person, SMALLEST};
use tracker_app::native::RULE;

/// How bright it is, from 0 to 1, as contrast is worked out from it.
fn light(colour: Color32) -> f64 {
    let part = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(colour.r()) + 0.7152 * part(colour.g()) + 0.0722 * part(colour.b())
}

fn contrast(a: Color32, b: Color32) -> f64 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn is_ringed(person: &Person<'_>, field: Rect) -> bool {
    let shapes = person.window.output().shapes.iter();
    let boxes = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Rect(shape) if shape.rect.expand(2.0).contains_rect(field) => Some(shape),
        _ => None,
    });
    let near: Vec<_> = boxes
        .filter(|shape| field.expand(4.0).contains_rect(shape.rect))
        .collect();
    let fill = near.iter().map(|shape| shape.fill);
    let fill = fill.filter(|fill| fill.a() == 255).last();
    let fill = fill.expect("the box has a colour");
    near.iter()
        .any(|shape| shape.stroke.width >= 2.0 && contrast(shape.stroke.color, fill) >= 3.0)
}

#[test]
fn the_box_that_is_typed_in_has_a_ring() {
    for size in [SMALLEST, LAPTOP] {
        for theme in [ThemePreference::Light, ThemePreference::Dark] {
            let mut person = Person::at(size);
            person.window.ctx.set_theme(theme);
            open_sample(&mut person);
            person.drag_on_video(RULE.0, RULE.1);
            for name in ["Length", "Find a tool"] {
                if name == "Find a tool" {
                    person.click("Tools");
                }
                let field = person.window.get_by_label(name).rect();
                assert!(is_ringed(&person, field), "{name}, {theme:?} at {size}");
            }
        }
    }
}
