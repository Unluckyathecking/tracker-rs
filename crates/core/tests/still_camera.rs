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

/// How far a value and its ± may be off, as a part of them. On the machine that wrote the
/// numbers, `EXACT=1` asks for every digit.
///
/// The same program ends in other last digits with another library for mathematics. That of
/// Ubuntu 26.04 for newer processors does so. Values hardly notice, but the ± comes from
/// rounds of fitting that stop when they are near enough, and there a last digit grows. With
/// that library, the ± of one curve was off by 3 parts in 10^8, and all else by less.
fn allowed() -> [f64; 2] {
    if std::env::var_os("EXACT").is_some() {
        [0.0, 0.0]
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        [1e-12, 1e-6]
    } else {
        [1e-9, 1e-6]
    }
}

fn is_same(now: &str, then: &str) -> bool {
    // A name, a number that counts, the value and its ±.
    let parts = |line: &str| -> Option<(String, [f64; 2])> {
        let mut parts = line.rsplitn(3, ' ');
        let (error, value) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        Some((parts.next()?.into(), [value, error]))
    };
    let (Some((name, now_is)), Some((other, then_was))) = (parts(now), parts(then)) else {
        return now == then;
    };
    let is_near = |k: usize| {
        let off = (now_is[k] - then_was[k]).abs();
        now_is[k] == then_was[k] || off <= allowed()[k] * then_was[k].abs().max(1e-3)
    };
    now == then || (name == other && is_near(0) && is_near(1))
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
