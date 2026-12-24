//! What every file made from the project says: the unit that the user typed, and what makes
//! the results doubtful.

use super::still::at_rest;
use super::units::{METRE, moving};
use super::*;
use crate::model::{Format, Kind, Way};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use std::io::Cursor;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::export::{Graph, Origin, png, svg, xlsx};
use tracker_core::table::{Decimal, Table};

/// A throw with a parabola through it, as the exports get it.
fn thrown(typed: &str) -> (Analysis, Table, Graph) {
    let s = moving(Model::Parabola, typed);
    let analysis = s.project().analyse(s.object()).unwrap();
    let choice = s.object().fit.unwrap();
    let (graph, _) = Graph::of_fit(&analysis, choice, Decimal::Point).unwrap();
    let table = analysis.table();
    (analysis, table, graph)
}

/// The words of a drawing in the order they are drawn, each with a space around it.
fn printed(drawing: &str) -> String {
    let texts = drawing.split("<text").skip(1);
    let words = texts.filter_map(|text| text.split_once('>')?.1.split_once('<'));
    words.map(|(words, _)| format!(" {words} ")).collect()
}

fn sheet(file: &[u8], name: &str) -> Vec<Vec<Data>> {
    let mut book: Xlsx<_> = open_workbook_from_rs(Cursor::new(file.to_vec())).unwrap();
    let sheet = book.worksheet_range(name).unwrap();
    sheet.rows().map(<[Data]>::to_vec).collect()
}

fn number(cell: &Data) -> f64 {
    match cell {
        Data::Float(number) => *number,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_drawing_is_in_the_unit_that_was_typed() {
    for (typed, unit, _) in METRE {
        let (_, table, mut graph) = thrown(typed);
        let words = printed(&svg(&table, &graph, Decimal::Point).unwrap());
        for wanted in [
            format!("y / {unit} "),
            format!(") {unit} s⁻¹"),
            format!(") {unit} s⁻²"),
        ] {
            assert!(words.contains(&wanted), "{wanted:?} in {words}");
        }
        for (_, other, _) in METRE.iter().filter(|(_, other, _)| *other != unit) {
            assert!(!words.contains(&format!(" {other} ")), "{other} in {words}");
        }
        graph.best_fit = None;
        for (quantity, power) in [(Quantity::Vy, "⁻¹"), (Quantity::Ay, "⁻²")] {
            graph.y = quantity.column();
            let words = printed(&svg(&table, &graph, Decimal::Point).unwrap());
            assert!(words.contains(&format!(" {unit} s{power} ")), "{words}");
        }
    }
}

/// It is made from the drawing above, so it is enough that the unit gets there.
#[test]
fn a_picture_changes_with_the_unit() {
    let pictures = METRE.map(|(typed, ..)| {
        let (_, table, graph) = thrown(typed);
        png(&table, &graph, Decimal::Point, 1000).unwrap()
    });
    let [m, cm, mm] = &pictures;
    assert!(m != cm && cm != mm && mm != m);
}

#[test]
fn a_workbook_is_in_the_unit_that_was_typed() {
    let (in_metres, _, drawn) = thrown(METRE[0].0);
    let real = drawn.best_fit.unwrap().values[2].value.value();
    assert!((real + 9.81).abs() < 0.2, "{real}");
    for (typed, unit, one) in METRE {
        let (_, table, graph) = thrown(typed);
        let file = xlsx(&table, &Origin::default(), Some(&graph)).unwrap();

        let data = sheet(&file, "Data");
        let of = |heading: &str| {
            let found = data[0].iter().position(|cell| *cell == *heading);
            found.unwrap_or_else(|| panic!("{heading} in {:?}", data[0]))
        };
        let y = of(&format!("y / {unit}"));
        assert_eq!(data.len(), FRAMES + 1);
        // Clicks are off by pixels, whatever lengths are in.
        of("Own click error assumed / px");
        for (row, real) in data[1..].iter().zip(&in_metres.rows) {
            let (told, real) = (number(&row[y]), one * real.state.position.y.value);
            assert!((told - real).abs() < 1e-6 * one, "{told} {real} {unit}");
        }
        for power in ["⁻¹", "⁻²"] {
            let ending = format!("{unit} s{power}");
            let has = |cell: &Data| cell.to_string().contains(&ending);
            assert!(data[0].iter().any(has), "{ending} in {:?}", data[0]);
        }

        // Its last line about the curve is the acceleration.
        let page = sheet(&file, "Graph");
        let has_unit = |row: &&Vec<Data>| {
            let ending = format!("{unit} s⁻²");
            row.get(3).is_some_and(|cell| *cell == *ending)
        };
        let row = page.iter().find(has_unit).expect(unit);
        let told = number(&row[1]);
        assert!((told / (one * real) - 1.0).abs() < 1e-6, "{told} {unit}");
    }
}

/// The words of everything that can be saved or copied.
fn taken_out(s: &Session) -> Vec<String> {
    let bytes = |format| s.export(format).unwrap().bytes().unwrap();
    let text = |format| String::from_utf8(bytes(format)).unwrap();
    let book = bytes(Format::Xlsx);
    let page = |name| {
        let cells = sheet(&book, name).concat();
        let words: Vec<String> = cells.iter().map(ToString::to_string).collect();
        words.join(" ")
    };
    let drawing = printed(&text(Format::Svg));
    let words: Vec<&str> = drawing.split_whitespace().collect();
    // A picture is the same drawing.
    let [png, svg] = [Format::Png, Format::Svg].map(|format| s.export(format).unwrap());
    assert_eq!((png.table, png.graph), (svg.table, svg.graph));
    vec![
        text(Format::Csv),
        s.text_to_paste(),
        words.join(" "),
        page("About"),
        page("Graph"),
    ]
}

/// A file goes where the window is not there to say it.
#[test]
fn what_makes_the_results_doubtful_is_in_everything_taken_out() {
    let doubts = [Doubt::HardlyMoved, Doubt::Misses];
    for (mut s, model, doubt) in [
        (at_rest(), Model::Line, Some(Doubt::HardlyMoved)),
        (swinging(), Model::Line, Some(Doubt::Misses)),
        (finished(), Model::Parabola, None),
    ] {
        s.draw(Kind::Position, Way::Up);
        s.set_curve(Some(model));
        for kind in [Kind::Position, Kind::Velocity] {
            s.draw(kind, Way::Up);
            for text in taken_out(&s) {
                let told = |one: &Doubt| text.matches(&format!("Warning: {one}")).count();
                let expected = doubts.map(|one| usize::from(doubt == Some(one)));
                assert_eq!(doubts.each_ref().map(told), expected, "{kind:?}: {text}");
            }
        }
    }
    // Without a curve there is still the object to doubt.
    let warning = format!("Warning: {}", Doubt::HardlyMoved);
    let texts = taken_out(&at_rest());
    assert!(
        texts.iter().all(|text| text.contains(&warning)),
        "{texts:?}"
    );
}
