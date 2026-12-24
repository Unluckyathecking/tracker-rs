//! `opt-track film`: the clip with what was measured drawn on it.

use crate::output::{check_new, name, note, shown};
use crate::{export, open, report};
use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, ValueEnum};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use tracker_core::film::{Film, Kind};
use tracker_core::video::Stop;

#[derive(Args)]
pub struct Options {
    project: PathBuf,
    /// Where to write it. A name that ends in .mp4 makes a video and one in .gif a GIF.
    /// Without an ending it is a new folder of numbered pictures
    output: PathBuf,
    /// The clip, if it is not in the same folder as the project
    #[arg(long, value_name = "VIDEO")]
    clip: Option<PathBuf>,
    /// First frame to show, counting from 0. Usually the first one that was used
    #[arg(long, value_name = "FRAME")]
    start: Option<usize>,
    /// Last frame to show
    #[arg(long, value_name = "FRAME")]
    end: Option<usize>,
    /// Show every frame with 1, every second one with 2, and so on
    #[arg(long, value_name = "FRAMES")]
    step: Option<NonZeroUsize>,
    /// Make wider pictures smaller. A GIF is at most 640 pixels wide unless this is given
    #[arg(long, value_name = "PIXELS")]
    width: Option<NonZeroUsize>,
    /// What not to draw, such as trails,axes
    #[arg(long, value_name = "WHAT", value_delimiter = ',')]
    hide: Vec<Part>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Part {
    /// Rings around the objects
    Marks,
    /// Where they have been
    Trails,
    /// Which way x and y go
    Axes,
    /// Names and the time
    Labels,
}

pub fn run(options: &Options) -> Result<()> {
    let kind = kind(&options.output)?;
    check_new(&options.output)?;
    let project = export::open(&options.project)?;
    let beside = || project.video_beside(&options.project);
    let clip = options.clip.clone().or_else(beside).context(
        "The clip is not in the same folder as the project. Say where it is with --clip.",
    )?;
    let video = open(&clip)?;
    let mut film = Film::new(&video, &project, kind);
    film.range.start = options.start.unwrap_or(film.range.start);
    film.range.end = options.end.unwrap_or(film.range.end);
    film.range.step = options.step.unwrap_or(film.range.step);
    film.max_width = options.width.map_or(film.max_width, NonZeroUsize::get);
    let shown_part = |part: Part| !options.hide.contains(&part);
    film.show.marks = shown_part(Part::Marks);
    film.show.trails = shown_part(Part::Trails);
    film.show.axes = shown_part(Part::Axes);
    film.show.labels = shown_part(Part::Labels);
    let notes = film
        .write(&options.output, &Stop::default(), |_| {})
        .map_err(|why| anyhow!(shown(&why.to_string())))?;
    report::notes(&notes);
    note(&format!("Wrote {}", name(&options.output)));
    Ok(())
}

fn kind(output: &Path) -> Result<Kind> {
    let Some(ending) = output.extension() else {
        return Ok(Kind::Pictures);
    };
    let is = |kind: &Kind| {
        kind.ending()
            .is_some_and(|e| ending.eq_ignore_ascii_case(e))
    };
    match [Kind::Video, Kind::Gif].into_iter().find(is) {
        Some(kind) => Ok(kind),
        None => bail!(
            "The name has to end in .mp4 for a video or .gif for a GIF, or have no dot in it \
             for a folder of pictures."
        ),
    }
}
