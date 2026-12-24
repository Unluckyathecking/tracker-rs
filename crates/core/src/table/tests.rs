use super::*;

fn value(value: f64, half: f64) -> Value {
    Value::new(value, Some(half)).unwrap()
}

fn exact(value: f64) -> Value {
    Value::new(value, None).unwrap()
}

fn sample() -> Table {
    Table::new(vec![
        Column::numbers(
            "Time",
            "t",
            "s",
            [0.0, 0.1, 0.2, 0.3].map(|t| Value::new(t, None)),
        ),
        Column::numbers(
            "Height",
            "y",
            "m",
            [
                Some(value(2.0, 0.1)),
                None,
                Some(value(-1.0, 0.1)),
                Some(value(2.0, 0.2)),
            ],
        ),
        Column::text("Note", ["pear", "", "Apple", "fig"]),
    ])
    .unwrap()
}

#[test]
fn published_constants_are_written_as_published() {
    // CODATA 2022 values and standard uncertainties, NIST SP 961 (2024).
    let cases = [
        (6.67430e-11, 0.00015e-11, "(6.67430 ± 0.00015) × 10⁻¹¹"),
        (
            9.1093837139e-31,
            0.0000000028e-31,
            "(9.1093837139 ± 0.0000000028) × 10⁻³¹",
        ),
        (
            10973731.568157,
            0.000012,
            "(1.0973731568157 ± 0.0000000000012) × 10⁷",
        ),
        (1836.152673426, 0.000000032, "1836.152673426 ± 0.000000032"),
    ];
    for (v, u, text) in cases {
        assert_eq!(value(v, u).rounded(Decimal::Point), text);
    }
}

#[test]
fn uncertainty_keeps_two_figures_and_the_value_stops_with_it() {
    let cases = [
        (9.8066, 0.0234, "9.807 ± 0.023"),
        (1.0, 0.0996, "1.00 ± 0.10"),
        (1.0, 0.995, "1.0 ± 1.0"),
        (56_789.0, 1234.0, "56800 ± 1200"),
        (-0.0004, 0.5, "0.00 ± 0.50"),
        (-3.25159, 0.011, "-3.252 ± 0.011"),
        (0.0, 0.00012, "(0.0 ± 1.2) × 10⁻⁴"),
        (999_999.97, 1.5, "(1.0000000 ± 0.0000015) × 10⁶"),
        (2.6e-7, 1.0e-6, "(0.3 ± 1.0) × 10⁻⁶"),
    ];
    for (v, u, text) in cases {
        assert_eq!(value(v, u).rounded(Decimal::Point), text, "{v} {u}");
    }
    assert_eq!(
        value(9.8066, 0.0234).rounded(Decimal::Comma),
        "9,807 ± 0,023"
    );
}

#[test]
fn numbers_without_an_uncertainty_stay_short() {
    let cases = [
        (0.5, "0.5"),
        (1.0 / 3.0, "0.333333"),
        (12_345_678.0, "12345678"),
        (1.25e-7, "1.25 × 10⁻⁷"),
        (0.1 + 0.2, "0.3"),
        (-0.0, "0"),
    ];
    for (v, text) in cases {
        assert_eq!(exact(v).rounded(Decimal::Point), text);
    }
}

#[test]
fn full_precision_reads_back_exactly() {
    for v in [
        0.1 + 0.2,
        -1.0 / 3.0,
        1e-300,
        6.02214076e23,
        0.0,
        f64::MIN_POSITIVE,
        -7.0,
    ] {
        assert_eq!(Decimal::Point.full(v).parse::<f64>(), Ok(v));
    }
    assert_eq!(Decimal::Comma.full(-1.5e-7), "-1,5E-7");
}

#[test]
fn extreme_sizes_can_be_written() {
    for v in [5e-324, 1e-300, 1e300, f64::MAX] {
        let text = value(v, v / 10.0).rounded(Decimal::Point);
        assert!(!text.contains("inf") && !text.contains("NaN"), "{text}");
    }
    let finer_than_can_be_held = value(1e300, 1e-300).rounded(Decimal::Point);
    assert_eq!(finer_than_can_be_held, "1 × 10³⁰⁰");
}

#[test]
fn values_that_are_not_numbers_are_missing() {
    assert_eq!(Value::new(f64::NAN, Some(1.0)), None);
    assert_eq!(Value::new(f64::INFINITY, None), None);
    for half in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(value(1.0, half).half(), None);
    }
    let m = Value::measured(crate::geom::Measured::new(2.0, 0.5)).unwrap();
    assert_eq!(m, value(2.0, 0.98));
}

#[test]
fn units_are_printed_with_powers() {
    let cases = [
        ("m", "m"),
        ("m/s", "m s⁻¹"),
        ("m/s^2", "m s⁻²"),
        ("kg m^2/s^2", "kg m² s⁻²"),
        ("1/s", "s⁻¹"),
        ("J/kg/K", "J kg⁻¹ K⁻¹"),
        ("m s⁻¹", "m s⁻¹"),
        ("", ""),
        // Not understood, so not touched.
        ("m/s²", "m/s²"),
        ("m/(s kg)", "m/(s kg)"),
        ("m/s kg", "m/s kg"),
        ("m^x", "m^x"),
        ("m/", "m/"),
    ];
    for (typed, text) in cases {
        assert_eq!(unit_text(typed), text);
    }
}

#[test]
fn headings_divide_the_symbol_by_the_unit() {
    let table = sample();
    let headings: Vec<String> = table.columns().iter().map(Column::heading).collect();
    assert_eq!(headings, ["t / s", "y / m", "Note"]);
    let spread: Vec<_> = table
        .columns()
        .iter()
        .map(Column::uncertainty_heading)
        .collect();
    assert_eq!(spread, [None, Some("± y / m (95 %)".into()), None]);
    assert_eq!(with_unit("v", "m/s²"), "v / (m/s²)");
    assert_eq!(with_unit("n", ""), "n");
}

#[test]
fn columns_are_chosen_and_put_in_order() {
    let table = sample().with_left_out(2, true).unwrap();
    let chosen = table.choose(&[2, 0]).unwrap();
    let names: Vec<_> = chosen.columns().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Note", "Time"]);
    assert!(chosen.is_left_out(2) && !chosen.is_left_out(1));
    assert_eq!(table.choose(&[]), Err(TableError::NoColumns));
    assert_eq!(table.choose(&[3]), Err(TableError::NoSuchColumn(3)));
}

#[test]
fn sorting_keeps_rows_together_and_missing_values_last() {
    let table = sample().with_left_out(2, true).unwrap();
    let order = |column, direction| table.order_by(column, direction).unwrap();
    assert_eq!(order(1, Direction::Up), [2, 0, 3, 1]);
    assert_eq!(order(1, Direction::Down), [0, 3, 2, 1]);
    assert_eq!(order(2, Direction::Up), [2, 3, 0, 1]);
    assert_eq!(order(2, Direction::Down), [0, 3, 2, 1]);

    let sorted = table.sorted_by(1, Direction::Up).unwrap();
    assert!(sorted.is_left_out(0) && !sorted.is_left_out(2));
    assert_eq!(sorted.columns()[0].value(0), Some(exact(0.2)));
    assert_eq!(
        sorted.columns()[2].cells,
        Cells::Text(["Apple", "pear", "fig", ""].map(Into::into).to_vec())
    );
}

#[test]
fn rows_are_picked_with_their_marks() {
    let table = sample().with_left_out(2, true).unwrap();
    let table = table.with_to_check(0, true).unwrap();
    let picked = table.pick(&[2, 0]).unwrap();
    assert_eq!(picked.rows(), 2);
    assert!(picked.is_left_out(0) && !picked.is_left_out(1));
    assert!(picked.is_to_check(1) && !picked.is_to_check(0));
    let first = |table: &Table, row| table.columns()[0].value(row);
    assert_eq!(first(&picked, 0), first(&table, 2));
    assert_eq!(first(&picked, 1), first(&table, 0));
    assert_eq!(table.pick(&[0, 4]), Err(TableError::NoSuchRow(4)));
}

#[test]
fn leaving_a_row_out_keeps_it_in_the_table() {
    let table = sample().with_left_out(0, true).unwrap();
    assert_eq!((table.rows(), table.any_left_out()), (4, true));
    assert_eq!(table.columns()[1].value(0), Some(value(2.0, 0.1)));
    assert!(
        !table
            .clone()
            .with_left_out(0, false)
            .unwrap()
            .any_left_out()
    );
    assert_eq!(table.with_left_out(4, true), Err(TableError::NoSuchRow(4)));
}

#[test]
fn columns_must_be_the_same_length() {
    let long = Column::text("Note", ["a", "b"]);
    let short = Column::numbers("Time", "t", "s", [None]);
    let error = Table::new(vec![long, short]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "The column \"Time\" is not as long as the first one: 1 against 2 rows."
    );
    assert_eq!(Table::new(vec![]), Err(TableError::NoColumns));
}

/// The same digits as with ±, and a unit for each number.
#[test]
fn an_uncertainty_that_is_only_a_lower_limit_is_put_in_words() {
    let point = Decimal::Point;
    for (v, u, unit, text) in [
        (1.4061, 0.0123, "s", "1.406 s, uncertainty at least 0.012 s"),
        (-9.81, 0.23, "", "-9.81, uncertainty at least 0.23"),
        (
            6.67430e-11,
            0.00015e-11,
            "m",
            "6.67430 × 10⁻¹¹ m, uncertainty at least 0.00015 × 10⁻¹¹ m",
        ),
    ] {
        let limit = value(v, u).at_least();
        assert_eq!(limit.with_unit(point, unit), text);
        assert!(!limit.rounded(point).contains('±'));
        assert_eq!(limit.last_place(), value(v, u).last_place());
    }
    let limit = value(1.4061, 0.0123).at_least();
    // Only the numbers change with the decimal sign.
    assert_eq!(
        limit.with_unit(Decimal::Comma, "a.u."),
        "1,406 a.u., uncertainty at least 0,012 a.u."
    );
    assert_eq!(
        value(1.4061, 0.0123).with_unit(point, "s"),
        "1.406 ± 0.012 s"
    );
    // Nothing is known here, so there is no limit either.
    let unknown = exact(2.5).at_least();
    assert!(!unknown.is_at_least());
    assert_eq!(unknown.with_unit(point, "s"), "2.5 s");
}

#[test]
fn a_column_with_a_lower_limit_is_not_headed_as_an_interval() {
    let column = |values: [Value; 2]| Column::numbers("Period", "T", "s", values.map(Some));
    let heading = |values| column(values).uncertainty_heading().unwrap();
    let (known, limit) = (value(1.4, 0.1), value(1.5, 0.1).at_least());
    assert_eq!(heading([known, known]), "± T / s (95 %)");
    assert_eq!(heading([known, limit]), "uncertainty at least, T / s");
}

#[test]
fn a_row_to_check_keeps_its_mark_when_columns_and_rows_move() {
    let table = sample().with_to_check(2, true).unwrap();
    assert!(table.is_to_check(2) && !sample().any_to_check());
    let sorted = table.sorted_by(1, Direction::Up).unwrap();
    let chosen = sorted.choose(&[2]).unwrap();
    let marked: Vec<usize> = (0..4).filter(|&row| chosen.is_to_check(row)).collect();
    assert_eq!(marked, [0]);
    // A row that is not used needs no checking.
    assert!(!chosen.with_left_out(0, true).unwrap().any_to_check());
    let missing = sample().with_to_check(4, true);
    assert_eq!(missing, Err(TableError::NoSuchRow(4)));
}
