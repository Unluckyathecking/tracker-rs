//! `opt-track`: motion from video without a window.

mod clip;
mod export;
mod import;
mod output;
mod parse;
mod picture_file;
mod report;
mod table_file;
mod track;

use anyhow::{Result, anyhow, ensure};
use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};
use clip::{open, open_any};
use output::{check_new, name, note, pasted, print, shown};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tracker_core::{NAME, demo};

const AFTER_HELP: &str = "\
Results are printed on standard output. Notes and errors go to standard error.
The exit code is 0 if everything worked, 1 if something went wrong, and 2 if the \
command itself has a mistake in it.";

/// What to do about pictures that nobody has given times.
const TIMES: &str = "Pictures do not say when they were taken. Give the time from one to the \
     next in seconds, such as --every 0.05, or how many a second, such as --filmed-at 20.";

/// Endings of files that hold a whole video, in a form that `demo` can write.
const VIDEOS: [&str; 4] = ["mp4", "mov", "mkv", "avi"];

#[derive(Parser)]
#[command(name = "opt-track", version, after_help = AFTER_HELP)]
#[command(about = format!("{NAME}: measure how something moves in a video"))]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Say how big, long and fast a video is, or numbered pictures
    Info {
        /// A video, or numbered pictures: one of them, several, or their folder
        #[arg(required = true)]
        video: Vec<PathBuf>,
    },
    /// Follow an object and work out its motion
    Track(Box<track::Options>),
    /// Work out the motion again from a saved project
    Export(export::Options),
    /// Open a project from Tracker, a .trk or .trz file, and save it as one of ours
    Import(import::Options),
    /// Make a sample clip of a thrown ball to try things on
    Demo {
        /// Where to write it, such as throw.mp4
        video: PathBuf,
    },
}

fn main() -> ExitCode {
    let done = match arguments().command {
        Command::Info { video } => info(&video),
        Command::Track(options) => track::run(&options),
        Command::Export(options) => export::run(&options),
        Command::Import(options) => import::run(&options),
        Command::Demo { video } => write_demo(&video),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            note(&format!("error: {why:#}"));
            ExitCode::FAILURE
        }
    }
}

fn arguments() -> Cli {
    if let Ok(cli) = Cli::try_parse() {
        let given = match &cli.command {
            Command::Info { video } => &video[..],
            Command::Track(options) => &options.video[..],
            _ => &[],
        };
        if let Some(why) = clip::not_together(given) {
            Cli::command().error(ErrorKind::TooManyValues, why).exit();
        }
        return cli;
    }
    // What clap says repeats what was typed, and `*` types the name of every file. So
    // let it find the same mistake in arguments that are safe to show.
    let safe = std::env::args_os().map(|text| shown(&text.to_string_lossy()));
    let why = Cli::try_parse_from(safe).err().unwrap_or_else(|| {
        let why = "Something you typed has a character in it that cannot be used.";
        Cli::command().error(ErrorKind::InvalidValue, why)
    });
    why.exit()
}

fn info(paths: &[PathBuf]) -> Result<()> {
    let video = open_any(paths)?;
    let (width, height, frames) = (video.width, video.height, video.frame_count());
    if video.numbered().is_some() {
        let pictures = if frames == 1 { "picture" } else { "pictures" };
        print(&format!("{width} x {height} pixels, {frames} {pictures}\n"))?;
        if frames == 1 {
            return Ok(());
        }
        note(TIMES);
        return Ok(());
    }
    print(&format!(
        "{width} x {height} pixels, {frames} frames, {:.3} s, {:.3} frames a second\n",
        video.time(frames - 1),
        video.rate()
    ))
}

fn write_demo(path: &Path) -> Result<()> {
    check_new(path)?;
    // With other endings ffmpeg may write several files, under names not checked above.
    let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
    ensure!(
        VIDEOS.iter().any(|video| ending == *video),
        "The name has to end in .{}, such as throw.mp4.",
        VIDEOS.join(", .")
    );
    demo::write(path).map_err(|why| anyhow!(shown(&why.to_string())))?;
    let (ball, (a, b)) = (demo::pixel(0.0), demo::ROD);
    note(&format!(
        "Wrote {}. The white rod is 1 m long. Try:\n  \
         opt-track track {} --at {:.0},{:.0} --scale {},{},{},{}=1m --fit y=parabola",
        name(path),
        pasted(path, "VIDEO"),
        ball.x,
        ball.y,
        a.x,
        a.y,
        b.x,
        b.y
    ));
    Ok(())
}
