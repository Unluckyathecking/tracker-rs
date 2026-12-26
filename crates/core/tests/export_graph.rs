//! Graphs, read back with a separate XML reader and PNG reader.

mod common;

use roxmltree::{Document, Node};
use std::collections::HashSet;
use tracker_core::export::{BestFit, FONT_LICENCE, Graph, GraphError, png, svg};
use tracker_core::fit::{Datum, Model, fit};
use tracker_core::table::{Column, Decimal, Table, Value};

/// Height against time with a parabola through the rows in use.
fn throw_graph(table: &Table) -> Graph {
    let (time, height) = (&table.columns()[0], &table.columns()[1]);
    let data: Vec<Datum> = (0..table.rows())
        .filter(|&row| !table.is_left_out(row))
        .filter_map(|row| {
            let y = height.value(row)?;
            Some(Datum {
                time: time.value(row)?.value(),
                value: y.value(),
                sigma: y.half()? / 1.96,
            })
        })
        .collect();
    let found = fit(Model::Parabola, &data).unwrap();
    Graph {
        title: "A ball thrown upwards".into(),
        x: 0,
        y: 1,
        best_fit: Some(BestFit::new(&found, table, 0, 1, None, Decimal::Point).unwrap()),
    }
}

fn number(node: Node, name: &str) -> f64 {
    node.attribute(name).unwrap().parse().unwrap()
}

fn texts<'a>(drawing: &'a Document) -> Vec<Node<'a, 'a>> {
    let nodes = drawing.descendants();
    nodes.filter(|n| n.has_tag_name("text")).collect()
}

/// Label and place of the numbers along the bottom, then up the side.
fn scales(drawing: &Document) -> [Vec<(f64, f64)>; 2] {
    let read = |anchor: &str, axis: &str| {
        let nodes = texts(drawing).into_iter();
        nodes
            .filter(|n| n.attribute("text-anchor") == Some(anchor))
            .filter_map(|n| {
                let label = n.text()?.replace('−', "-").replace(',', ".");
                Some((label.parse().ok()?, number(n, axis)))
            })
            .collect()
    };
    [read("middle", "x"), read("end", "y")]
}

/// Read a value off an axis as a person would, from its two outer numbers.
fn read_off(scale: &[(f64, f64)], place: f64) -> f64 {
    let ((a, at_a), (b, at_b)) = (scale[0], scale[scale.len() - 1]);
    a + (b - a) * (place - at_a) / (at_b - at_a)
}

#[test]
fn points_can_be_read_off_the_axes() {
    let table = common::throw();
    let text = svg(&table, &throw_graph(&table), Decimal::Point).unwrap();
    let drawing = Document::parse(&text).unwrap();
    let [along, mut up] = scales(&drawing);
    // Number labels sit a little below the height they stand for.
    let grid = |axis: char| {
        let paths = drawing.descendants().filter_map(|n| n.attribute("d"));
        let paths = paths.filter(move |d| d.contains(axis) && !d.contains('l'));
        let start = |d: &str| d[1..].split([' ', 'V', 'H']).nth(1)?.parse::<f64>().ok();
        paths.filter_map(start).collect::<Vec<f64>>()
    };
    let lines = grid('H');
    for (_, place) in &mut up {
        let nearest = |a: &&f64, b: &&f64| (*a - *place).abs().total_cmp(&(*b - *place).abs());
        *place = *lines.iter().min_by(nearest).unwrap();
    }
    // The first circle is the sample in the key.
    let circles = drawing.descendants().filter(|n| n.has_tag_name("circle"));
    let found: Vec<(f64, f64)> = circles
        .skip(1)
        .map(|c| {
            (
                read_off(&along, number(c, "cx")),
                read_off(&up, number(c, "cy")),
            )
        })
        .collect();
    let expected: Vec<(f64, f64)> = (0..table.rows())
        .filter(|&row| !table.is_left_out(row))
        .filter_map(|row| {
            let [x, y] = [0, 1].map(|c| table.columns()[c].value(row).map(Value::value));
            Some((x?, y?))
        })
        .collect();
    assert_eq!(found.len(), expected.len());
    for (a, b) in found.iter().zip(&expected) {
        assert!(
            (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 3e-3,
            "{a:?} {b:?}"
        );
    }
}

#[test]
fn a_graph_says_what_it_shows() {
    let table = common::throw();
    let text = svg(&table, &throw_graph(&table), Decimal::Comma).unwrap();
    let drawing = Document::parse(&text).unwrap();
    let words: Vec<String> = texts(&drawing)
        .iter()
        .filter_map(|n| n.text().map(Into::into))
        .collect();
    for expected in [
        "A ball thrown upwards",
        "t / s",
        "y / m",
        "Measured",
        "Left out (1)",
        "Best fit: y = y₀ + v₀ t + a t² / 2",
        "Error bars and ± allow for small errors in placing the object and your marks.",
        "0,2",
    ] {
        assert!(
            words.iter().any(|w| w == expected),
            "{expected} in {words:?}"
        );
    }
    let gravity = words.iter().find(|w| w.starts_with("a = ")).unwrap();
    assert!(
        gravity.starts_with("a = (−9,") && gravity.ends_with(") m s⁻²"),
        "{gravity}"
    );
}

#[test]
fn everything_stays_inside_the_drawing_and_no_label_repeats() {
    let sizes = [1e-12, 3e-5, 1.0, 640.0, 2.5e7];
    for (size, start) in sizes.into_iter().zip([0.0, 1.0, -7.0, 1e6, -1e9]) {
        let values = |k: f64| {
            (0..40)
                .map(move |i| Value::new(start + size * (k * f64::from(i)).sin(), Some(0.2 * size)))
        };
        let table = Table::new(vec![
            Column::numbers("Across", "x", "px", values(0.7)),
            Column::numbers("Up", "y", "px", values(1.3)),
        ]);
        let graph = Graph {
            y: 1,
            ..Graph::default()
        };
        let text = svg(&table.unwrap(), &graph, Decimal::Point).unwrap();
        let drawing = Document::parse(&text).unwrap();
        let root = drawing.root_element();
        let (width, height) = (number(root, "width"), number(root, "height"));
        for circle in drawing.descendants().filter(|n| n.has_tag_name("circle")) {
            let (x, y) = (number(circle, "cx"), number(circle, "cy"));
            assert!(x > 0.0 && x < width && y > 0.0 && y < height);
        }
        for scale in scales(&drawing) {
            let different: HashSet<String> = scale.iter().map(|s| s.0.to_string()).collect();
            assert!(
                scale.len() >= 2 && different.len() == scale.len(),
                "{size} {scale:?}"
            );
        }
    }
}

#[test]
fn a_picture_is_the_chosen_size_on_a_white_background() {
    let table = common::throw();
    let graph = throw_graph(&table);
    // At 1001 the height is not a whole number of pixels.
    for width in [400, 1001, 1600] {
        let file = png(&table, &graph, Decimal::Point, width).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.color_type), (width, png::ColorType::Rgba));
        let pixels: Vec<&[u8]> = pixels[..info.buffer_size()].chunks(4).collect();
        assert!(pixels.iter().all(|p| p[3] == 255), "see-through");
        let white = pixels.iter().filter(|p| p[..3] == [255; 3]).count();
        assert!(white * 10 > pixels.len() * 7, "mostly white paper");
        let dark = pixels
            .iter()
            .filter(|p| p[..3].iter().all(|&c| c < 100))
            .count();
        assert!(
            dark * 1000 > pixels.len() * 5,
            "text and points are missing"
        );
    }
}

#[test]
fn a_character_the_font_lacks_is_reported() {
    let table = common::throw();
    let titled = |title: &str| Graph {
        title: title.into(),
        ..throw_graph(&table)
    };
    let draw = |title: &str| png(&table, &titled(title), Decimal::Point, 400);
    assert_eq!(draw("落体 test"), Err(GraphError::NoSuchLetter('落')));
    assert!(draw("Größe Ω Δy ⁻¹ ₀ скорость < & \"").is_ok());
    assert!(
        svg(&table, &titled("落体"), Decimal::Point)
            .unwrap()
            .contains("落体")
    );
}

#[test]
fn what_cannot_be_drawn_is_explained() {
    let table = common::throw();
    let draw = |graph: &Graph| svg(&table, graph, Decimal::Point).map(|_| ());
    let of = |x, y| Graph {
        x,
        y,
        ..Graph::default()
    };
    assert_eq!(draw(&of(0, 3)), Err(GraphError::NotNumbers("Note".into())));
    assert!(matches!(draw(&of(0, 9)), Err(GraphError::Table(_))));
    let broken = Graph {
        best_fit: Some(BestFit {
            curve: vec![(0.0, f64::NAN)],
            ..BestFit::default()
        }),
        ..of(0, 1)
    };
    assert_eq!(draw(&broken), Err(GraphError::BrokenLine));
    let size = png(&table, &of(0, 1), Decimal::Point, 10).unwrap_err();
    assert_eq!(
        size.to_string(),
        "A picture can be from 200 to 6000 pixels wide."
    );

    let lonely = |x, y| {
        let column = |v| Column::numbers("x", "x", "m", [Value::new(v, None)]);
        let table = Table::new(vec![column(x), column(y)]).unwrap();
        svg(&table, &of(0, 1), Decimal::Point).map(|_| ())
    };
    assert_eq!(lonely(f64::NAN, 1.0), Err(GraphError::NoPoints));
    assert_eq!(lonely(1.0, 1e300), Err(GraphError::ImpossibleSize));
    assert_eq!(lonely(1.0, 2.0), Ok(()));
}

#[test]
fn a_title_too_long_for_a_picture_is_explained() {
    let table = common::throw();
    let titled = |title: String| Graph {
        title,
        ..throw_graph(&table)
    };
    let long = titled("speed ".repeat(5_000));
    for width in [200, 6000] {
        let error = png(&table, &long, Decimal::Point, width).unwrap_err();
        assert!(error.to_string().contains("Shorten the title"), "{error}");
    }
    assert!(svg(&table, &long, Decimal::Point).is_ok());
    let wordy = titled("Height of a ball thrown upwards in the hall ".repeat(5));
    assert!(png(&table, &wordy, Decimal::Point, 200).is_ok());
}

#[test]
fn the_licence_of_the_font_is_at_hand() {
    for owner in ["by Bitstream, Inc.", "by Tavmjong Bah."] {
        assert!(FONT_LICENCE.contains(owner));
    }
}
