//! The unit that the user types is the unit in every file made from the project.

use super::units::{METRE, moving};
use super::*;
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
pub(super) fn printed(drawing: &str) -> String {
    let texts = drawing.split("<text").skip(1);
    let words = texts.filter_map(|text| text.split_once('>')?.1.split_once('<'));
    words.map(|(words, _)| format!(" {words} ")).collect()
}

pub(super) fn sheet(file: &[u8], name: &str) -> Vec<Vec<Data>> {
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

/// Only the picture knows which of them it tells anyway.
#[test]
fn a_part_of_a_picture_keeps_every_remark() {
    let session = finished();
    let notes = session.analysis().notes.iter().cloned();
    let remarks: Vec<_> = notes.map(Remark::warning).collect();
    assert!(!remarks.is_empty());
    let ends = [0, FRAMES - 1];
    let part = session.part_of_picture(ends, [], &remarks).unwrap();
    let texts: Vec<String> = remarks.into_iter().map(|remark| remark.text).collect();
    assert_eq!(part.warnings, texts);
}
