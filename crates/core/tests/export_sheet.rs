//! The table as the window shows it, against the file that is saved from it.

mod common;

use tracker_core::export::{Sheet, csv};
use tracker_core::table::{Column, Coverage, Decimal, Table, Value};

fn saved(table: &Table) -> Vec<Vec<String>> {
    let text = csv(table, Decimal::Point);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let rows = reader.records().map(|row| row.unwrap());
    rows.map(|row| row.iter().map(Into::into).collect())
        .collect()
}

fn thrown() -> Table {
    let coverage = Coverage {
        full: "This says what it leaves out.".into(),
        ..Coverage::default()
    };
    let table = common::throw().with_coverage(coverage);
    table.with_to_check(0, true).unwrap()
}

#[test]
fn every_cell_heading_and_note_is_that_of_the_file() {
    let table = thrown();
    let (sheet, file) = (Sheet::new(&table), saved(&table));
    let headings: Vec<&str> = sheet.columns().iter().map(|c| &c.heading[..]).collect();
    let (notes, own) = file[0].split_last().unwrap();
    assert_eq!(
        (notes.as_str(), headings),
        ("Notes", own.iter().map(|h| &h[..]).collect())
    );
    assert_eq!(sheet.rows(), file.len() - 1);
    for (row, line) in file[1..].iter().enumerate() {
        let cells: Vec<String> = sheet.columns().iter().map(|c| c.full(row)).collect();
        // The file has apostrophes that stop a spreadsheet from running text.
        let line: Vec<String> = line.iter().map(|cell| cell.replace('\'', "")).collect();
        assert_eq!(cells, line[..line.len() - 1], "row {row}");
    }
    let notes = file[1..].iter().map(|line| line.last().unwrap());
    let notes: Vec<&String> = notes.filter(|note| !note.is_empty()).collect();
    assert_eq!(sheet.notes().iter().collect::<Vec<_>>(), notes);
    assert!(notes.len() >= 2, "{notes:?}");
}

#[test]
fn an_uncertainty_is_from_the_column_of_its_value() {
    let sheet = Sheet::new(&thrown());
    let height = sheet.columns().iter().position(|c| c.heading == "y / m");
    let height = height.unwrap();
    let [value, half] = [height, height + 1].map(|k| &sheet.columns()[k]);
    assert_eq!(half.heading, "± y / m");
    assert_eq!(value.of, half.of);
    assert!(half.is_uncertainty && !value.is_uncertainty);
    assert_eq!(sheet.columns().last().unwrap().of, None);
}

/// The value stops at the place where its uncertainty does, and nothing else changes.
#[test]
fn numbers_are_shown_up_to_their_last_useful_digit() {
    let cases = [
        (1.234567, Some(0.0123), "1.235", "0.012"),
        (-0.5, Some(0.01), "−0.500", "0.010"),
        (0.0001, Some(0.02), "0.000", "0.020"),
        (3.0, Some(1.5e-5), "3.000000", "1.5 × 10⁻⁵"),
        (1.0 / 60.0, None, "0.0166667", ""),
        (12.0, None, "12", ""),
        (123_456.0, Some(2_300.0), "123500", "2300"),
    ];
    for (number, half, shown, beside) in cases {
        let values = [Value::new(number, half), Value::new(1.0, Some(1.0))];
        let sheet = Sheet::new(&Table::new(vec![Column::numbers("A", "a", "m", values)]).unwrap());
        let cells = [0, 1].map(|k| sheet.columns()[k].shown(0));
        assert_eq!(cells, [shown, beside]);
        let full: f64 = sheet.columns()[0].full(0).parse().unwrap();
        assert_eq!(full, number);
    }
}
