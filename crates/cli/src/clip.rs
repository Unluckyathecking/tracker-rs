//! Opening what a command is given: a video, or numbered pictures.

use crate::output::{name, note, shown};
use anyhow::{Result, anyhow, bail, ensure};
use std::path::{Path, PathBuf};
use tracker_core::video::{Choice, Offer, Stop, Video, VideoError, is_picture};

pub fn open(path: &Path) -> Result<Video> {
    Video::open(path).map_err(in_words)
}

fn in_words(why: VideoError) -> anyhow::Error {
    let next = match why {
        VideoError::NoFile(_) => "\nCheck its name, and which folder it is in.",
        VideoError::Unreadable(_) => "\nCheck that it plays, or save it again as an MP4.",
        _ => "",
    };
    // It can hold the path, or what ffmpeg said about it.
    anyhow!("{}{next}", shown(&why.to_string()))
}

/// What is wrong with the command, if it names several files that are not all pictures.
pub fn not_together(paths: &[PathBuf]) -> Option<String> {
    const FEW: usize = 3;
    let others = paths.iter().filter(|path| !is_picture(path));
    let others: Vec<String> = others.take(FEW).map(|path| name(path)).collect();
    if paths.len() < 2 || others.is_empty() {
        return None;
    }
    Some(format!(
        "Only numbered pictures can be given together. Not a picture that can be read: {}",
        others.join(", ")
    ))
}

/// Open a video, the run of pictures that one picture is part of, the pictures given, or
/// those in a folder. Says which pictures it took, and what is wrong with them.
pub fn open_any(paths: &[PathBuf]) -> Result<Video> {
    let [first, others @ ..] = paths else {
        bail!("Name a video, or numbered pictures.");
    };
    if others.is_empty() && !is_picture(first) && !first.is_dir() {
        return open(first);
    }
    if let Some(missing) = paths.iter().find(|path| !path.exists()) {
        return Err(in_words(VideoError::NoFile(
            missing.to_string_lossy().into_owned(),
        )));
    }
    let stop = Stop::default();
    let Offer {
        mut runs,
        chosen,
        notes,
    } = Offer::of(paths, &stop).map_err(in_words)?;
    for said in &notes {
        note(&format!("Note: {said}"));
    }
    ensure!(
        runs.len() == 1 || first.is_dir(),
        "{} could be part of several runs of pictures. Name every picture of the one that you \
         want, or put them into a folder of their own:\n{}",
        name(first),
        list(&runs)
    );
    ensure!(
        runs.len() == 1,
        "There are several runs of pictures in this folder. Give the first picture of the one \
         that you want:\n{}",
        list(&runs)
    );
    // Several that were named are meant as they are. One stands for all of its run.
    let taken = match chosen {
        Some(chosen) if !others.is_empty() => chosen,
        _ => runs.remove(0),
    };
    if let Some(why) = &taken.problem {
        bail!("{}: {}", shown(&told(&taken)), shown(why));
    }
    if taken.files.len() > 1 {
        note(&format!("Using {}.", told(&taken)));
    }
    for said in &taken.notes {
        note(&format!("Note: {said}"));
    }
    Video::open_pictures(&taken.files, &stop).map_err(in_words)
}

fn list(runs: &[Choice]) -> String {
    let runs = runs.iter().map(|run| format!("  {}", shown(&told(run))));
    runs.collect::<Vec<_>>().join("\n")
}

fn told(run: &Choice) -> String {
    let [first, last] = &run.ends;
    match run.files.len() {
        1 => first.clone(),
        n => format!("{n} pictures, {first} to {last}"),
    }
}
