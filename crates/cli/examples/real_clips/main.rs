//! Follows a click through published clips and fits the motion, to compare the
//! answer and its stated uncertainty with what is known about each clip.
//!
//! `real_clips <folder of clips> <new folder for results> <file of names>`
//!
//! `plan.rs` says where to click and who made the clips. Nothing in the tracker
//! or here is adjusted to suit them.

mod ask;
mod crop;
mod plan;

use anyhow::{Context, Result, ensure};
use plan::{Ruler, Trial};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracker_core::calibration::{Calibration, Mapping, Scale};
use tracker_core::fit::{Datum, Fit, fit};
use tracker_core::follow::{FollowError, Run, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, Mark};
use tracker_core::video::{Picture, Video};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let clips = PathBuf::from(args.next().context("Say where the clips are.")?);
    let out = PathBuf::from(args.next().context("Say where to put the results.")?);
    let names = std::fs::read_to_string(args.next().context("Say which trials to run.")?)?;
    std::fs::create_dir(&out)?;
    let mut stopped = 0;
    for trial in plan::trials(&clips)
        .iter()
        .filter(|t| names.lines().any(|n| n == t.name))
    {
        println!("\n## {}", trial.name);
        // One clip that cannot be followed must not hide the others.
        if let Err(why) = measure(trial, &clips, &out) {
            println!("STOPPED: {why:#}");
            stopped += 1;
        }
    }
    // Counting one as the program asking for help would hide a fault here.
    ensure!(stopped == 0, "{stopped} clips could not be tried");
    Ok(())
}

fn measure(trial: &Trial, clips: &Path, out: &Path) -> Result<()> {
    let video = Video::open(&clips.join(&trial.file))?;
    if trial.check_times {
        check_times(&video, &out.join(format!("{}-times.csv", trial.name)))?;
    }
    let target = Target {
        at: trial.click,
        radius: trial.radius,
    };
    match Run::start(&video, trial.frame, trial.last, target, 0) {
        Ok(run) => follow(trial, &video, run, out),
        Err(why @ FollowError::Nothing) => {
            println!("{why}");
            Ok(())
        }
        Err(why) => match ask::offered(&why) {
            None => Err(why.into()),
            Some(choices) => match ask::choose(trial, choices, out)? {
                Some(chosen) => measure(&chosen, clips, out),
                None => Ok(()),
            },
        },
    }
}

fn follow(trial: &Trial, video: &Video, mut run: Run, out: &Path) -> Result<()> {
    let begun = Instant::now();
    let mut steps = Vec::new();
    let mut seen = crop::Seen::new(&trial.name, out, trial.click);
    for step in run.by_ref() {
        let step = step?;
        seen.show(&step)?;
        // The picture has been used, and a long clip would fill the memory.
        steps.push((step.frame, video.time(step.frame), step.found));
    }
    let took = begun.elapsed().as_secs_f64();
    let marks: Vec<Mark> = steps.iter().filter_map(|s| s.2.ok()).collect();
    println!(
        "found {} of {} frames{}, clicked size {:.1} px at ({:.1}, {:.1}), {:.1} s, {:.0} frames a second",
        marks.len(),
        steps.len(),
        if run.gave_up() { " and gave up" } else { "" },
        marks[0].radius,
        marks[0].pixel.x,
        marks[0].pixel.y,
        took,
        steps.len() as f64 / took,
    );
    for (frame, _, found) in &steps {
        if let Err(why) = found {
            println!("  frame {frame}: {why}");
        }
    }
    let used: Vec<Mark> = marks
        .iter()
        // The clicked frame has no uncertainty of its own, which a fit cannot use.
        .filter(|m| !m.is_click() && m.time >= video.time(trial.fit_from) - 1e-9)
        .copied()
        .collect();
    let first = report(trial, video, &used)?;
    save(&steps, first.as_ref(), trial, video, out)
}

/// Print a fit for every scale line in the plan, and return the first one.
fn report(trial: &Trial, video: &Video, used: &[Mark]) -> Result<Option<Fit>> {
    let sizes: Vec<f64> = used.iter().map(|m| along(trial, m).1).collect();
    let mean = sizes.iter().sum::<f64>() / sizes.len().max(1) as f64;
    println!(
        "  {} points fitted, stated error of a point {mean:.3} px",
        used.len()
    );
    let mut first = None;
    for ruler in &trial.rulers {
        let calibration = calibration(trial, video, ruler);
        let mapping = calibration.mapping()?;
        let shared = 1.96 * calibration.scale_uncertainty();
        let halves = used.split_at(used.len() / 2);
        for (part, marks) in [
            ("all", used),
            ("1st half", halves.0),
            ("2nd half", halves.1),
        ] {
            match fit(trial.model, &data(trial, marks, &mapping)) {
                Ok(found) => {
                    println!("  {:14} {part:8} {}", ruler.name, words(&found, shared));
                    if first.is_none() {
                        first = Some(found);
                    }
                }
                Err(why) => println!("  {:14} {part:8} {why}", ruler.name),
            }
        }
    }
    if !trial.marks.is_empty() {
        match fit(trial.model, &by_marks(trial, used)) {
            Ok(found) => println!("  {:14} {:8} {}", "every mark", "all", words(&found, 0.0)),
            Err(why) => println!("  {:14} {:8} {why}", "every mark", "all"),
        }
        let edge: Vec<Point> = trial.marks.clone();
        let lens = Calibration::pixels(video.width, video.height).lens;
        println!(
            "  lens from the line of marks: {:?}",
            lens.from_straight_edge(&edge).map(|l| l.bulge)
        );
    }
    Ok(first)
}

fn words(found: &Fit, shared: f64) -> String {
    let mut text = String::new();
    for (value, name) in found.parameters.iter().zip(found.model.parameters()) {
        let _ = write!(
            text,
            "{} {:.5} ± {:.5}  ",
            name.0,
            value.value,
            1.96 * value.sigma
        );
    }
    let _ = write!(
        text,
        "rms {:.6}  scale ± {:.2} %",
        found.rms,
        100.0 * shared
    );
    text
}

fn calibration(trial: &Trial, video: &Video, ruler: &Ruler) -> Calibration {
    Calibration {
        scale: ruler.length.map(|length| Scale::Line {
            a: ruler.a,
            b: ruler.b,
            length,
        }),
        angle: trial.angle,
        ..Calibration::pixels(video.width, video.height)
    }
}

/// Position in pixels along the axis fitted, and its stated error.
fn along(trial: &Trial, mark: &Mark) -> (f64, f64) {
    match trial.axis {
        Axis::X => (mark.pixel.x, mark.cov.sigma_x()),
        Axis::Y => (mark.pixel.y, mark.cov.sigma_y()),
    }
}

fn data(trial: &Trial, marks: &[Mark], mapping: &Mapping) -> Vec<Datum> {
    marks
        .iter()
        .map(|m| {
            let place = mapping.to_world(m.pixel);
            let cov = mapping.covariance(m.pixel, m.cov);
            let (value, sigma) = match trial.axis {
                Axis::X => (place.x, cov.sigma_x()),
                Axis::Y => (place.y, cov.sigma_y()),
            };
            Datum {
                time: m.time,
                value,
                sigma,
            }
        })
        .collect()
}

/// Positions read off a row of evenly spaced marks beside the path, which no
/// bend in the lens can spoil.
fn by_marks(trial: &Trial, marks: &[Mark]) -> Vec<Datum> {
    let row = &trial.marks;
    marks
        .iter()
        .map(|m| {
            let (x, sigma) = along(trial, m);
            let after = row.partition_point(|r| r.x < x).clamp(1, row.len() - 1);
            let (a, b) = (row[after - 1].x, row[after].x);
            let scale = trial.spacing / (b - a);
            Datum {
                time: m.time,
                value: (after - 1) as f64 * trial.spacing + (x - a) * scale,
                sigma: sigma * scale,
            }
        })
        .collect()
}

type Found = (usize, f64, Result<Mark, tracker_core::track::Miss>);

fn save(
    steps: &[Found],
    fitted: Option<&Fit>,
    trial: &Trial,
    video: &Video,
    out: &Path,
) -> Result<()> {
    let mapping = calibration(trial, video, &trial.rulers[0]).mapping()?;
    let mut text = String::from("frame,time,x,y,sigma_x,sigma_y,radius,residual,missed\n");
    for (frame, time, found) in steps {
        match found {
            Ok(m) => {
                let place = mapping.to_world(m.pixel);
                let value = match trial.axis {
                    Axis::X => place.x,
                    Axis::Y => place.y,
                };
                let off = fitted.map_or(f64::NAN, |f| value - f.at(*time));
                let (x, y) = (m.pixel.x, m.pixel.y);
                let (sx, sy) = (m.cov.sigma_x(), m.cov.sigma_y());
                let r = m.radius;
                writeln!(
                    text,
                    "{frame},{time:.6},{x:.4},{y:.4},{sx:.5},{sy:.5},{r:.3},{off:.7},"
                )?;
            }
            Err(why) => writeln!(text, "{frame},{time:.6},,,,,,,{why:?}")?,
        }
    }
    std::fs::write(out.join(format!("{}.csv", trial.name)), text)?;
    Ok(())
}

/// The time of every picture as decoded, beside the time listed for its number.
fn check_times(video: &Video, to: &Path) -> Result<()> {
    let mut text = String::from("place,index,decoded,listed\n");
    for (place, frame) in video.frames(0, Picture::Yuv)?.enumerate() {
        let frame = frame?;
        let listed = video.time(frame.index);
        writeln!(
            text,
            "{place},{},{:.6},{listed:.6}",
            frame.index, frame.time
        )?;
    }
    std::fs::write(to, text)?;
    Ok(())
}
