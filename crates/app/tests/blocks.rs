//! A person with a block that slides down a ramp.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Pos2, Shape};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tempfile::tempdir;
use tracker_core::geom::Point;
use tracker_core::synth::Slide;
use tracker_core::track::Block;
use tracker_core::video::{Codec, encode};

/// The outlines on show with four corners.
fn boxes(person: &Person<'_>) -> Vec<Vec<Pos2>> {
    fn open(shape: &Shape, all: &mut Vec<Vec<Pos2>>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| open(shape, all)),
            Shape::Path(path) if path.closed && path.points.len() == 4 => {
                all.push(path.points.clone());
            }
            _ => {}
        }
    }
    let mut all = Vec::new();
    for clipped in &person.window.output().shapes {
        open(&clipped.shape, &mut all);
    }
    all
}

/// One drag, as for anything else, and the outline shown fits the block.
#[test]
fn a_drag_shows_the_outline_of_the_block() {
    let folder = tempdir().unwrap();
    let clip = folder.path().join("block.mp4");
    let slide = Slide::new(1000);
    let pictures = (0..slide.pictures).map(|k| slide.picture(k));
    encode(&clip, 30.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&clip);
        person.wait("the clip to open", |p| p.shows_video());
        person.drag_on_video(Point::new(100.0, 380.0), Point::new(400.0, 380.0));
        person.type_text("1");
        person.press(Key::Enter);
        let from = slide.at(0.0) + slide.drag.0;
        person.drag_on_video(from, from + Point::new(slide.drag.1, 0.0));
        person.wait("tracking to end", |p| p.is_tracked());

        let object = person.session().object();
        assert_eq!(object.marks.len(), slide.pictures);
        let real = Block {
            middle: Point::default(),
            half: slide.half,
            angle: slide.slope,
        };
        let fits = |corners: &Vec<Pos2>, k: usize| {
            let real = real
                .corners(slide.at(k as f64))
                .map(|at| person.on_screen(at));
            corners
                .iter()
                .zip(real)
                .all(|(is, real)| is.distance(real) < 5.0)
        };
        let shown = boxes(&person);
        let is_shown = (0..slide.pictures).any(|k| shown.iter().any(|corners| fits(corners, k)));
        assert!(is_shown, "at {size}: {shown:?}");
    }
}
