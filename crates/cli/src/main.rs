//! `tracker`: motion from video without a window.

mod parse;

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracker_core::analysis::{Analysis, unit, worded};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::follow::{Run, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project, write_whole};
use tracker_core::video::Video;

/// Measure how something moves in a video.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Say how big, long and fast a video is
    Info { video: PathBuf },
    /// Follow an object and work out its motion
    Track(Box<Track>),
    /// Work out the motion again from a saved project
    Export {
        project: PathBuf,
        /// Where to write the table. Without it the table is printed
        #[arg(long)]
        csv: Option<PathBuf>,
    },
    /// Write a sample clip of a thrown ball to try things on
    Demo { video: PathBuf },
}

#[derive(Args)]
struct Track {
    video: PathBuf,
    /// Where the object is in the first frame used, in pixels from the top left
    #[arg(long, value_name = "X,Y", value_parser = parse::point)]
    at: Point,
    /// Radius of the object in pixels, if finding it automatically goes wrong
    #[arg(long)]
    radius: Option<f64>,
    /// First frame to use, counting from 0
    #[arg(long, default_value_t = 0)]
    start: usize,
    /// Last frame to use
    #[arg(long, default_value_t = usize::MAX, hide_default_value = true)]
    end: usize,
    /// Two points a known distance apart, such as 33,410,33,150=1.0m
    #[arg(long, value_name = "X1,Y1,X2,Y2=LENGTH", value_parser = parse::scale)]
    scale: Option<(Scale, String)>,
    /// Where the axes cross, in pixels. Usually the bottom left corner
    #[arg(long, value_name = "X,Y", value_parser = parse::point)]
    origin: Option<Point>,
    /// Anticlockwise tilt of the x axis in degrees
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    angle: f64,
    /// Frames a second when filmed, for a clip that plays in slow motion
    #[arg(long, value_name = "RATE")]
    filmed_at: Option<f64>,
    /// How many points each speed and acceleration is worked out from
    #[arg(long, value_name = "POINTS", default_value_t = tracker_core::kinematics::DEFAULT_WINDOW)]
    smooth: usize,
    /// Fit a curve to x or y: line, parabola, sine, damped-sine or exponential
    #[arg(long, value_name = "AXIS=CURVE", value_parser = parse::fit)]
    fit: Option<FitChoice>,
    /// Where to write the table
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Where to save the project, to open in the app later
    #[arg(long)]
    project: Option<PathBuf>,
    /// Say how long each stage took
    #[arg(long)]
    timings: bool,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Info { video } => info(&video),
        Command::Track(options) => track(&options),
        Command::Export { project, csv } => export(&project, csv.as_deref()),
        Command::Demo { video } => write_demo(&video),
    }
}

fn info(path: &Path) -> Result<()> {
    let video = Video::open(path)?;
    let last = video.frame_count() - 1;
    println!(
        "{} x {} pixels, {} frames, {:.3} s, {:.3} frames a second",
        video.width,
        video.height,
        video.frame_count(),
        video.time(last),
        video.rate()
    );
    Ok(())
}

fn track(options: &Track) -> Result<()> {
    ensure!(
        options
            .filmed_at
            .is_none_or(|rate| rate.is_finite() && rate > 0.0),
        "--filmed-at must be more than zero"
    );
    let began = Instant::now();
    let video = Video::open(&options.video)?;
    ensure!(
        options.start < video.frame_count(),
        "--start is past the last frame, which is {}",
        video.frame_count() - 1
    );
    let mut project = set_up(&video, options);
    // Find mistakes in the scale before spending time on tracking.
    project.calibration.mapping()?;
    let opened = Instant::now();
    follow(&video, &mut project, options)?;
    let tracked = Instant::now();
    let analysis = project.analyse()?;
    let analysed = Instant::now();

    println!("{} positions.", analysis.rows.len());
    print_notes(&project, &analysis);
    if let Some(path) = &options.csv {
        write_table(path, &analysis)?;
    }
    if let Some(path) = &options.project {
        project.save(path)?;
        println!("Saved {}", path.display());
    }
    if options.timings {
        println!(
            "Opening {:.1} ms, decoding and tracking {:.1} ms, speeds and accelerations {:.3} ms",
            1e3 * (opened - began).as_secs_f64(),
            1e3 * (tracked - opened).as_secs_f64(),
            1e3 * (analysed - tracked).as_secs_f64()
        );
    }
    Ok(())
}

fn set_up(video: &Video, options: &Track) -> Project {
    let mut project = Project::new(video);
    // So that a project saved elsewhere still finds its video.
    project.video = std::path::absolute(&video.path).unwrap_or_else(|_| video.path.clone());
    project.filmed_at = options.filmed_at;
    project.window = options.smooth;
    project.fit = options.fit;
    let calibration = &mut project.calibration;
    calibration.angle = options.angle.to_radians();
    if let Some(origin) = options.origin {
        calibration.origin = origin;
    }
    if let Some((scale, unit)) = &options.scale {
        calibration.scale = Some(*scale);
        calibration.unit.clone_from(unit);
    }
    project
}

fn follow(video: &Video, project: &mut Project, options: &Track) -> Result<()> {
    let target = Target {
        at: options.at,
        radius: options.radius,
    };
    let (mut run, first) = Run::start(video, options.start, options.end, target)?;
    project.marks.insert(options.start, first);
    println!(
        "Following an object of radius {:.1} px at {:.1}, {:.1}",
        first.radius, first.pixel.x, first.pixel.y
    );
    let mut last_miss = None;
    for step in run.by_ref() {
        let step = step?;
        match step.found {
            Ok(mark) => {
                project.marks.insert(step.frame, mark);
            }
            Err(why) => last_miss = Some((step.frame, why)),
        }
    }
    if let (true, Some((frame, why))) = (run.gave_up(), last_miss) {
        println!("Stopped at frame {frame}. {why}");
    }
    Ok(())
}

fn print_notes(project: &Project, analysis: &Analysis) {
    for note in &analysis.notes {
        println!("Note: {note}");
    }
    let Some(choice) = project.fit else { return };
    let axis = match choice.axis {
        Axis::X => "x",
        Axis::Y => "y",
    };
    match analysis.fit(choice) {
        Ok(fit) => {
            println!("{axis} = {}", choice.model.equation());
            for ((name, length, time), value) in
                choice.model.parameters().iter().zip(&fit.parameters)
            {
                println!(
                    "  {name} = {} {}",
                    worded(*value),
                    unit(&analysis.unit, *length, *time)
                );
            }
        }
        Err(why) => println!("No fit. {why}"),
    }
}

fn export(path: &Path, csv: Option<&Path>) -> Result<()> {
    let project = Project::open(path)?;
    let analysis = project.analyse()?;
    match csv {
        Some(csv) => {
            print_notes(&project, &analysis);
            write_table(csv, &analysis)
        }
        None => {
            print!("{}", analysis.csv());
            Ok(())
        }
    }
}

fn write_table(path: &Path, analysis: &Analysis) -> Result<()> {
    write_whole(path, analysis.csv().as_bytes())
        .with_context(|| format!("Could not write {}", path.display()))?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn write_demo(path: &Path) -> Result<()> {
    ensure!(!path.exists(), "{} already exists", path.display());
    demo::write(path)?;
    let (ball, rod) = (demo::pixel(0.0), demo::ROD);
    println!("Wrote {}. The white rod is 1 m long. Try:", path.display());
    println!(
        "  tracker track \"{}\" --at {:.0},{:.0} --scale {},{},{},{}=1m --fit y=parabola",
        path.display(),
        ball.x,
        ball.y,
        rod.0.x,
        rod.0.y,
        rod.1.x,
        rod.1.y
    );
    Ok(())
}
