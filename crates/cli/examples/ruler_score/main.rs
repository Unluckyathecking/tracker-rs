//! g from each drop, with the scale from the two ends of a ruler and from all its marks.
//!
//! `ruler_score <folder of clips> <file for the table>`
//!
//! The clips and the places of the ball in them are by Oziane Lima de Andrade and Jackson
//! Martins de Souza, CC BY 4.0, <https://zenodo.org/records/23146349>.

use anyhow::{Context, Result};
use std::fmt::Write as _;
use std::path::PathBuf;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::video::Video;

/// Metres between neighbouring marks.
const SPACING: f64 = 0.1;
const RADIUS: f64 = 20.0;
const PLACES: &str = include_str!("places.csv");
const SETS: [&str; 2] = [include_str!("own.csv"), include_str!("authors.csv")];

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let clips = args.next().context("Say where the clips are.")?;
    let table = args.next().context("Say where to put the table.")?;
    let mut text = String::from("clip\tmarks from\tcount\tscale\tg\t95 %\tsaid\n");
    let mut names: Vec<&str> = PLACES
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split(',').next())
        .collect();
    names.dedup();
    for name in names {
        let end = if name.contains("slr") { "mov" } else { "mp4" };
        let video = Video::open(&clips.join(format!("{name}.{end}")))?;
        let project = placed(name, &video)?;
        for set in SETS {
            for rule in rules(name, set) {
                let marks = points(set, name, rule)?;
                try_marks(&mut text, name, rule, &project, &marks)?;
            }
        }
    }
    std::fs::write(table, text)?;
    Ok(())
}

/// The rulers of a clip in one set of marks.
fn rules<'a>(name: &str, set: &'a str) -> Vec<&'a str> {
    let own = set.lines().filter(|l| l.starts_with(name));
    let mut rules: Vec<&str> = own.filter_map(|l| l.split(',').nth(1)).collect();
    rules.dedup();
    rules
}

/// Lines of clip, rule or frame, x and y.
fn points(text: &str, name: &str, rule: &str) -> Result<Vec<Point>> {
    let mut found = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split(',').collect();
        if parts[0] == name && parts[1] == rule {
            found.push(Point::new(parts[2].parse()?, parts[3].parse()?));
        }
    }
    Ok(found)
}

fn placed(name: &str, video: &Video) -> Result<Project> {
    let mut project = Project::new(Clip::of(video));
    project.objects = vec![TrackedObject::new("Ball")];
    for line in PLACES.lines() {
        let parts: Vec<&str> = line.split(',').collect();
        if parts[0] == name {
            let frame: usize = parts[1].parse()?;
            let at = Point::new(parts[2].parse()?, parts[3].parse()?);
            project.put(0, frame, Mark::by_hand(video.time(frame), at, RADIUS));
        }
    }
    Ok(project)
}

fn try_marks(
    text: &mut String,
    name: &str,
    rule: &str,
    project: &Project,
    marks: &[Point],
) -> Result<()> {
    let n = marks.len();
    let mut marked = project.clone();
    match project.calibration.with_marks(marks, SPACING) {
        Err(why) => {
            writeln!(text, "{name}\t{rule}\t{n}\tmarks\t\t\tREFUSED {why}")?;
            // The plain line does not need the marks between.
            let ends = [marks[0], marks[n - 1]];
            let length = SPACING * (n - 1) as f64;
            marked.calibration = project.calibration.with_marks(&ends, length)?.calibration;
        }
        Ok(set) => {
            marked.calibration = set.calibration;
            let note = set.note.map(String::from);
            writeln!(
                text,
                "{name}\t{rule}\t{n}\tmarks\t{}",
                answer(name, &marked, note)
            )?;
            marked.calibration.marks_between.clear();
        }
    }
    writeln!(
        text,
        "{name}\t{rule}\t{n}\tends\t{}",
        answer(name, &marked, None)
    )?;
    Ok(())
}

/// g, half of its 95 % interval, and everything the program says.
fn answer(name: &str, project: &Project, note: Option<String>) -> String {
    let analysis = match project.analyse(&project.objects[0]) {
        Ok(analysis) => analysis,
        Err(why) => return format!("\t\tREFUSED {why}"),
    };
    let said: Vec<String> = note
        .into_iter()
        .chain(analysis.notes.iter().cloned())
        .collect();
    // The camera lay on its side, so there the ball falls along the picture.
    let axis = if name.contains("slr") {
        Axis::X
    } else {
        Axis::Y
    };
    let choice = FitChoice {
        axis,
        model: Model::Parabola,
        between: None,
    };
    match analysis.fit(choice) {
        Ok(fit) => {
            let a = fit.parameters[2];
            format!(
                "{:.5}\t{:.5}\t{}",
                a.value,
                1.96 * a.sigma,
                said.join(" | ")
            )
        }
        Err(why) => format!("\t\tREFUSED {why} | {}", said.join(" | ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball falling at 9.8 m/s2 past an even ruler, 200 pixels to the mark.
    #[test]
    fn a_made_up_drop_gives_the_right_g() {
        for (name, down) in [("slr", false), ("phone", true)] {
            let turn = |along: f64| {
                if down {
                    Point::new(500.0, along)
                } else {
                    Point::new(along, 500.0)
                }
            };
            let mut project = Project::new(Clip {
                name: String::new(),
                width: 1920,
                height: 1920,
                frames: 100,
                rate: 25.0,
            });
            project.objects = vec![TrackedObject::new("Ball")];
            for frame in 0..9 {
                let time = frame as f64 / 25.0;
                let at = turn(100.0 + 2000.0 * 0.5 * 9.8 * time * time);
                project.put(0, frame, Mark::by_hand(time, at, RADIUS));
            }
            let marks: Vec<Point> = (0..8).map(|k| turn(200.0 + 200.0 * f64::from(k))).collect();
            let mut text = String::new();
            try_marks(&mut text, name, "tape", &project, &marks).unwrap();
            let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
            assert_eq!(rows.len(), 2);
            for row in rows {
                let (g, half): (f64, f64) = (row[4].parse().unwrap(), row[5].parse().unwrap());
                assert!((g.abs() - 9.8).abs() < 0.02 && half > 0.0, "{row:?}");
            }
        }
    }

    #[test]
    fn every_clip_has_its_places_and_marks() {
        let clips = |text: &str| {
            let names = text.lines().filter(|l| !l.starts_with('#'));
            let mut names: Vec<String> =
                names.map(|l| l.split(',').next().unwrap().into()).collect();
            names.dedup();
            names
        };
        assert_eq!(clips(PLACES).len(), 12);
        for name in clips(PLACES) {
            assert!(points(SETS[0], &name, "tape").unwrap().len() == 8);
            assert!(points(SETS[0], &name, "panel").unwrap().len() == 9);
            assert!(points(SETS[1], &name, "authors").unwrap().len() == 9);
        }
    }
}
