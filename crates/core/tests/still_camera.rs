//! Projects written before the program could follow a camera give the numbers they gave then.
//!
//! The files in `data/before_moving_cameras` were written by version `1a048ab`, and so were
//! the numbers beside them.

use std::fmt::Write as _;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::fit::Model;
use tracker_core::geom::Measured;
use tracker_core::project::{Axis, FitChoice, Project};

const FOLDER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/before_moving_cameras"
);
const NAMES: [&str; 4] = ["followed", "rectangle", "ruler", "pixels"];

/// Every number of a project, each with all of its digits.
pub fn numbers(project: &Project) -> String {
    let mut told = String::new();
    for object in &project.objects {
        let analysis = project.analyse(object).unwrap();
        writeln!(told, "object {}", object.name).unwrap();
        of_analysis(&analysis, &mut told);
    }
    told
}

fn of_analysis(analysis: &Analysis, told: &mut String) {
    let mut line = |name: &str, frame: usize, m: Measured| {
        writeln!(told, "{name} {frame} {:e} {:e}", m.value, m.sigma).unwrap();
    };
    for row in &analysis.rows {
        line(
            "time",
            row.frame,
            Measured::new(row.state.time, row.video_time),
        );
        for quantity in Quantity::ALL {
            if let Some(value) = analysis.value(row, quantity) {
                line(quantity.symbol(), row.frame, value);
            }
        }
        let own = analysis.own_error(row).0;
        line("own", row.frame, Measured::new(own[0], own[3]));
    }
    for point in &analysis.left_out {
        line(
            "left",
            point.frame,
            Measured::new(point.place.x, point.place.y),
        );
    }
    line("scale", 0, Measured::new(analysis.scale_error, 0.0));
    for axis in [Axis::X, Axis::Y] {
        for model in [Model::Line, Model::Parabola] {
            let choice = FitChoice {
                axis,
                model,
                between: None,
            };
            let fit = analysis.fit(choice).unwrap();
            for (k, parameter) in fit.parameters.iter().enumerate() {
                line("curve", k, *parameter);
            }
        }
    }
    for note in &analysis.notes {
        writeln!(told, "note {note}").unwrap();
    }
    writeln!(told, "{}", analysis.about_uncertainties()).unwrap();
}

fn read(name: &str, ending: &str) -> String {
    let path = format!("{FOLDER}/{name}.{ending}");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{path}: {why}"));
    text.replace("\r\n", "\n")
}

/// How far a number may be off, as a part of it. The same program on another processor can end
/// in another last digit, as the libraries for mathematics take other instructions there, and
/// other systems have sines and roots of their own. On the machine that wrote the numbers,
/// `EXACT=1` asks for every digit.
fn allowed() -> f64 {
    if std::env::var_os("EXACT").is_some() {
        0.0
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        1e-12
    } else {
        1e-9
    }
}

fn is_same(now: &str, then: &str) -> bool {
    let allowed = allowed();
    let is_near = |(now, then): (&str, &str)| match (now.parse::<f64>(), then.parse::<f64>()) {
        (Ok(now), Ok(then)) => now == then || (now - then).abs() <= allowed * then.abs().max(1e-3),
        _ => now == then,
    };
    let is_alike = now.split(' ').count() == then.split(' ').count();
    now == then || (is_alike && now.split(' ').zip(then.split(' ')).all(is_near))
}

#[test]
fn old_projects_give_the_same_numbers() {
    for name in NAMES {
        let project = Project::from_bytes(read(name, "json").as_bytes()).unwrap();
        let (now, then) = (numbers(&project), read(name, "txt"));
        assert!(then.lines().count() > 100, "{name}");
        assert_eq!(now.lines().count(), then.lines().count(), "{name}");
        for (now, then) in now.lines().zip(then.lines()) {
            assert!(is_same(now, then), "{name}: {now} was {then}");
        }
    }
}

#[test]
fn old_projects_are_written_as_they_were() {
    for name in NAMES {
        let file = read(name, "json");
        let project = Project::from_bytes(file.as_bytes()).unwrap();
        let again = String::from_utf8(project.to_bytes().unwrap()).unwrap();
        assert_eq!(again, file.trim_end(), "{name}");
    }
}
