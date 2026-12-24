use super::*;
use crate::model::{Export, Format, Kind, Way};
use tracker_core::table::{Column, Value};

fn made(s: &Session, format: Format) -> Export {
    s.export(format).unwrap()
}

fn svg(s: &Session) -> String {
    String::from_utf8(made(s, Format::Svg).bytes().unwrap()).unwrap()
}

/// What the drawing calls itself.
fn title(svg: &str) -> &str {
    let (_, from) = svg.split_once("<title>").unwrap();
    from.split_once("</title>").unwrap().0
}

#[test]
fn each_format_is_what_its_ending_says() {
    let s = finished();
    for format in Format::ALL {
        let bytes = made(&s, format).bytes().unwrap();
        let start: &[u8] = match format {
            Format::Csv => "\u{feff}Frame,".as_bytes(),
            Format::Xlsx => b"PK\x03\x04",
            Format::Png => b"\x89PNG\r\n\x1a\n",
            Format::Svg => b"<svg ",
        };
        assert!(bytes.starts_with(start), "{format:?}");
    }
}

/// The throw has a gravity of 9.81 m/s² and starts at 5 m/s.
#[test]
fn a_saved_graph_is_the_one_on_show() {
    let mut s = finished();
    s.draw(Kind::Position, Way::Up);
    s.set_curve(Some(Model::Parabola));
    let position = svg(&s);
    assert_eq!(title(&position), "y / m against t / s");
    assert!(position.contains("a = (−9.8"), "{position}");

    s.draw(Kind::Velocity, Way::Up);
    let velocity = svg(&s);
    assert_eq!(title(&velocity), "vy / m s⁻¹ against t / s");
    // The equation and its values are of the position.
    assert!(velocity.contains("from the curve fitted to the positions"));
    assert!(!velocity.contains("a = "), "{velocity}");
    let graph = made(&s, Format::Svg).graph.unwrap();
    for (t, v) in graph.best_fit.unwrap().curve {
        assert!((v - (5.0 - 9.81 * t)).abs() < 0.05, "{v} at {t}");
    }

    // A curve along one axis says nothing about the whole speed.
    s.draw(Kind::Velocity, Way::Overall);
    let speed = made(&s, Format::Svg);
    assert_eq!(speed.graph.unwrap().best_fit, None);
    let left_over = |s: &Session| {
        let table = s.table();
        let mut names = table.columns().iter().map(|c| c.name.clone());
        names.any(|name| name == Analysis::LEFT_OVER)
    };
    assert!(!left_over(&s));
    s.draw(Kind::Position, Way::Up);
    assert!(left_over(&s));
}

#[test]
fn a_file_has_what_the_curve_and_the_tools_add() {
    let mut s = finished();
    s.draw(Kind::Position, Way::Up);
    s.set_curve(Some(Model::Parabola));
    let rows = s.analysis().rows.len();
    let length = Value::new(1.5, Some(0.25));
    s.set_tool_columns(vec![Column::numbers(
        "Tape 1",
        "Tape 1",
        "m",
        vec![length; rows],
    )]);
    let export = made(&s, Format::Csv);
    let names: Vec<&str> = export
        .table
        .columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert!(names.contains(&Analysis::LEFT_OVER), "{names:?}");
    assert_eq!(names.last(), Some(&"Tape 1"));
    assert_eq!(export.table, s.table());
    // The graph still finds its own columns.
    assert_eq!(title(&svg(&s)), "y / m against t / s");
}

#[test]
fn a_file_says_how_it_was_made_and_what_to_be_wary_of() {
    let mut s = lost();
    let about = |s: &Session| made(s, Format::Xlsx).origin;
    let origin = about(&s);
    assert_eq!(origin.video, "clip.mp4");
    assert_eq!(origin.scale, "A line 100.0 pixels long was set as 1 m");
    assert_eq!(origin.frame_rate, "60 frames a second");
    let told = |origin: &tracker_core::export::Origin, words: &str| {
        origin.notes.iter().any(|note| note.contains(words))
    };
    // The window leaves this out while a strip above the video says it.
    assert!(told(&origin, LOST), "{:?}", origin.notes);

    s.set_filmed_at(Some(240.0));
    let filmed = about(&s).frame_rate;
    assert_eq!(filmed, "Filmed at 240 frames a second, played back at 60");
}

#[test]
fn a_curve_that_does_not_fit_is_told_and_the_points_are_saved() {
    let mut s = session();
    set_length(&mut s, "1");
    follow(&mut s, 0, 3);
    s.follow_ended();
    s.caught_up();
    s.draw(Kind::Position, Way::Up);
    s.set_curve(Some(Model::DampedSine));
    let Some((_, Err(why))) = s.fit() else {
        panic!("three points are too few");
    };
    let export = made(&s, Format::Xlsx);
    assert!(export.origin.notes.contains(why), "{:?}", export.origin);
    assert_eq!(export.graph.as_ref().unwrap().best_fit, None);
    assert!(export.bytes().is_ok());
}

#[test]
fn there_is_nothing_to_take_out_until_tracking_has_ended() {
    let mut s = session();
    set_length(&mut s, "1");
    assert!(!s.can_export());
    s.show(0);
    s.track(0, circle(place(0)));
    let run = started(&mut s);
    s.follow_step(&step(0, Ok(tracked(0, 0, run))));
    assert!(!s.can_export());
    s.follow_ended();
    assert!(s.can_export() && !s.has_graph());
    // A table with one row is a table, but there is nothing to draw.
    assert!(made(&s, Format::Csv).bytes().is_ok());
    assert!(made(&s, Format::Xlsx).bytes().is_ok());
    assert!(made(&s, Format::Png).bytes().is_err());
}
