//! What a graph says about a fit, against motion that is known.

use tracker_core::export::{BestFit, Graph, GraphError, svg};
use tracker_core::fit::{Datum, Fit, Model, fit};
use tracker_core::geom::Measured;
use tracker_core::table::{Column, Decimal, Table, Value};

/// Positions every tenth of a second from `start`.
fn table(start: f64, up: Column) -> Table {
    let times = (0..up.len()).map(|i| Value::new(start + i as f64 / 10.0, None));
    Table::new(vec![Column::numbers("Time", "t", "s", times), up]).unwrap()
}

fn column(name: &str, symbol: &str, unit: &str) -> Column {
    Column::numbers(name, symbol, unit, (0..20).map(|_| Value::new(1.0, None)))
}

fn found(model: Model, start: f64, parameters: &[f64]) -> Fit {
    let parameters = parameters
        .iter()
        .map(|&value| Measured { value, sigma: 0.01 });
    Fit {
        model,
        start,
        parameters: parameters.collect(),
        rms: 0.0,
        offsets: Vec::new(),
        doubts: Vec::new(),
    }
}

/// A ball thrown up at 4.9 m/s from a height of 1.2 m.
fn height(t: f64) -> f64 {
    1.2 + 4.9 * t - 9.81 * t * t / 2.0
}

#[test]
fn the_equation_holds_for_the_times_on_the_graph() {
    let heights = (0..12).map(|i| Value::new(height(f64::from(i) / 10.0), Some(0.02)));
    let whole = table(0.0, Column::numbers("Height", "y", "m", heights));
    let table = whole.with_left_out(0, true).unwrap();
    let data: Vec<Datum> = (1..12)
        .map(|i| f64::from(i) / 10.0)
        .map(|time| Datum {
            time,
            value: height(time),
            sigma: 0.01,
        })
        .collect();
    let found = fit(Model::Parabola, &data).unwrap();
    let best = BestFit::new(&found, &table, 0, 1, None, Decimal::Point).unwrap();
    assert_eq!(
        best.equation,
        "y = y0 + v0 (t - 0.1 s) + a (t - 0.1 s)^2 / 2"
    );

    // Its speed at 0.1 s, not at zero.
    let [y0, v0, a] = [0, 1, 2].map(|i| best.values[i].value.value());
    assert!((v0 - (4.9 - 0.981)).abs() < 1e-6, "{v0}");
    for t in [0.0, 0.1, 0.65, 1.1] {
        let since = t - 0.1;
        let y = y0 + v0 * since + a * since * since / 2.0;
        assert!((y - height(t)).abs() < 1e-6, "{t}: {y}");
    }
    assert_eq!(best.curve[0].0, 0.1);
    assert_eq!(best.curve.last().unwrap().0, 1.1);
    let on_line = |&(t, y): &(f64, f64)| (y - height(t)).abs() < 1e-6;
    assert!(best.curve.iter().all(on_line));

    let graph = Graph {
        y: 1,
        best_fit: Some(BestFit::new(&found, &table, 0, 1, None, Decimal::Comma).unwrap()),
        ..Graph::default()
    };
    let drawing = svg(&table, &graph, Decimal::Comma).unwrap();
    assert!(drawing.contains("y = y₀ + v₀ (t − 0,1 s) + a (t − 0,1 s)² / 2"));
    // Exact points leave no uncertainty worth printing.
    let speed = drawing.split_once("v₀ = ").unwrap().1;
    assert!(
        speed.trim_start_matches('(').starts_with("3,919"),
        "{speed}"
    );
}

#[test]
fn every_curve_counts_from_its_first_point() {
    let cases = [
        (Model::Line, 1.0 / 30.0, "y0 + v (t - 0.033333 s)"),
        (
            Model::Parabola,
            -0.5,
            "y0 + v0 (t + 0.5 s) + a (t + 0.5 s)^2 / 2",
        ),
        (Model::Sine, 12.0, "c + A sin(2 pi (t - 12 s) / T + p)"),
        (
            Model::DampedSine,
            0.1 + 0.2,
            "c + A exp(-(t - 0.3 s) / tau) sin(2 pi (t - 0.3 s) / T + p)",
        ),
        (Model::Exponential, 250.0, "c + A exp(-k (t - 250 s))"),
        (Model::DampedSine, 0.0, Model::DampedSine.equation()),
        (Model::Line, 1e-12, "y0 + v t"),
    ];
    for (model, start, expected) in cases {
        let table = table(start, column("Position", "y", "m"));
        let found = found(
            model,
            start,
            &[0.5, 2.0, 0.3, 0.7, 1.5][..model.parameters().len()],
        );
        let best = BestFit::new(&found, &table, 0, 1, None, Decimal::Point).unwrap();
        assert_eq!(best.equation, format!("y = {expected}"));
        assert!(best.curve.iter().all(|&(t, y)| y == found.at(t)));
    }
}

/// Far from zero, or over a very short time, the shift keeps enough digits.
#[test]
fn the_shift_is_exact_enough_for_the_length_of_the_graph() {
    for (start, step) in [
        (1.7e9 + 1.0 / 3.0, 0.1),
        (1.0 / 3e7, 1e-9),
        (1e4 / 3.0, 500.0),
    ] {
        let times = (0..20).map(|i| Value::new(start + step * f64::from(i), None));
        let table = Table::new(vec![
            Column::numbers("Time", "t", "s", times),
            column("Position", "y", "m"),
        ]);
        let found = found(Model::Line, start, &[0.0, 1.0]);
        let best = BestFit::new(&found, &table.unwrap(), 0, 1, None, Decimal::Point).unwrap();
        let shift = best.equation.split_once("t - ").unwrap().1;
        let shift: f64 = shift.strip_suffix(" s)").unwrap().parse().unwrap();
        assert!(
            (shift - start).abs() < 1e-6 * 19.0 * step,
            "{}",
            best.equation
        );
    }
}

#[test]
fn units_follow_from_the_columns() {
    let units = |model: Model, up: Column, time: &str| {
        let times = (0..20).map(|i| Value::new(f64::from(i), None));
        let table = Table::new(vec![Column::numbers("Time", "t", time, times), up]).unwrap();
        let found = found(model, 0.0, &vec![1.0; model.parameters().len()]);
        let best = BestFit::new(&found, &table, 0, 1, None, Decimal::Point).unwrap();
        let units: Vec<String> = best.values.into_iter().map(|v| v.unit).collect();
        (best.equation, units.join(", "))
    };
    let (equation, found) = units(Model::Parabola, column("Height", "y", "m"), "s");
    assert_eq!(found, "m, m s⁻¹, m s⁻²");
    assert_eq!(equation, "y = y0 + v0 t + a t^2 / 2");
    // Here `v` is already the slope of the line.
    let (equation, found) = units(Model::Line, column("Velocity", "v", "m/s"), "s");
    assert_eq!(found, "m/s, m s⁻²");
    assert_eq!(equation, "Velocity = x0 + v t");

    let y = |unit| column("y", "y", unit);
    assert_eq!(
        units(Model::DampedSine, y("cm"), "ms").1,
        "cm, cm, rad, ms, ms"
    );
    assert_eq!(units(Model::Exponential, y("V"), "s").1, "V, V, s⁻¹");
    assert_eq!(units(Model::Line, y(""), "s").1, ", s⁻¹");
    assert_eq!(units(Model::Line, y("m s"), "s").1, "m s, m");
    assert_eq!(units(Model::Line, y("N·m"), "s").1, "N·m, (N·m) s⁻¹");
}

#[test]
fn the_line_follows_every_swing() {
    let times = (0..600).map(|i| Value::new(f64::from(i) / 10.0, None));
    let heights = (0..600).map(|_| Value::new(0.0, None));
    let table = Table::new(vec![
        Column::numbers("Time", "t", "s", times),
        Column::numbers("Position", "y", "m", heights),
    ]);
    let found = found(Model::Sine, 0.0, &[0.0, 1.0, 0.0, 0.9]);
    let best = BestFit::new(&found, &table.unwrap(), 0, 1, None, Decimal::Point).unwrap();
    let widest = best.curve.windows(2).map(|p| p[1].0 - p[0].0);
    assert!(widest.fold(0.0, f64::max) <= 0.9 / 30.0);
}

#[test]
fn a_fit_that_cannot_be_shown_is_an_error() {
    let table = table(0.0, column("Position", "y", "m"));
    let broken = found(Model::Line, 0.0, &[1.0, f64::NAN]);
    let error = BestFit::new(&broken, &table, 0, 1, None, Decimal::Point).unwrap_err();
    assert_eq!(error, GraphError::BrokenLine);
    let good = found(Model::Line, 0.0, &[1.0, 2.0]);
    let empty = (0..20).fold(table, |t, row| t.with_left_out(row, true).unwrap());
    let error = BestFit::new(&good, &empty, 0, 1, None, Decimal::Point).unwrap_err();
    assert_eq!(error, GraphError::NoPoints);
}
