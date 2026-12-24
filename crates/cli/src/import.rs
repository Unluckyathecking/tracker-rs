//! `opt-track import`: a project from Tracker, saved as one of ours.
//!
//! Whatever its file says about where its video is stays unused, since that could be
//! an address or a place on someone else's computer. The video comes from the zip or
//! from the user.

use crate::output::{check_new, name, note, print, shown, write_new};
use crate::{open, report};
use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Args;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tracker_core::import::{self, Archive, ImportError, Imported, MAX_BYTES, Opened};
use tracker_core::project::quoted;

#[derive(Args)]
pub struct Options {
    /// The .trk or .trz file
    file: PathBuf,
    /// Where to save the new project. A video from a .trz is put beside it
    #[arg(long, value_name = "FILE")]
    project: PathBuf,
    /// The project's video, if the file does not hold it
    #[arg(long)]
    video: Option<PathBuf>,
}

pub fn run(options: &Options) -> Result<()> {
    check_new(&options.project)?;
    let (opened, archive) = read(&options.file)?;
    let imported = match (&options.video, archive) {
        (Some(video), _) => finish(&opened, video, options)?,
        (None, Some(mut archive)) if archive.video_name().is_some() => {
            let video = unpack(&mut archive, options)?;
            let imported = finish(&opened, &video, options);
            if imported.is_err() {
                // Made just now by this program, and of no use alone.
                let _ = fs::remove_file(&video);
            }
            let imported = imported?;
            note(&format!("Wrote {}", name(&video)));
            imported
        }
        _ => bail!(no_video(&opened)),
    };
    note(&format!("Saved {}", name(&options.project)));
    if imported.project.video_beside(&options.project).is_none() {
        note(
            "Note: Put a copy of the video in the same folder as the project, so that they can \
             be opened together.",
        );
    }
    report::notes(&imported.warnings);
    print(&told(&imported))
}

type Zipped = Archive<BufReader<File>>;

fn read(path: &Path) -> Result<(Opened, Option<Zipped>)> {
    let failed = || format!("Could not open {}", name(path));
    // Opening something like a pipe could wait for ever.
    ensure!(
        path.is_file(),
        "There is no file at {}. Check its name, and which folder it is in.",
        name(path)
    );
    let mut file = BufReader::new(File::open(path).with_context(failed)?);
    let mut start = Vec::new();
    file.by_ref()
        .take(4)
        .read_to_end(&mut start)
        .with_context(failed)?;
    file.seek(SeekFrom::Start(0)).with_context(failed)?;
    let wrong = |why: ImportError| anyhow!("{}: {}", name(path), shown(&why.to_string()));
    if import::is_zip(&start) {
        let mut archive = Archive::open(file).map_err(wrong)?;
        let bytes = archive.project().map_err(wrong)?;
        return Ok((import::read(&bytes).map_err(wrong)?, Some(archive)));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(failed)?;
    Ok((import::read(&bytes).map_err(wrong)?, None))
}

/// Put the video from a zip beside the new project, where nothing is yet.
fn unpack(archive: &mut Zipped, options: &Options) -> Result<PathBuf> {
    let video = archive.video_name().unwrap_or_default();
    let path = options.project.with_file_name(video);
    check_new(&path)?;
    let mut file = File::create_new(&path).with_context(|| {
        format!(
            "Could not write {}. Choose another folder for the project",
            name(&path)
        )
    })?;
    let copied = archive
        .copy_video(&mut file)
        .and_then(|()| Ok(file.sync_all()?));
    drop(file);
    if let Err(why) = copied {
        let _ = fs::remove_file(&path);
        bail!("{}: {}", name(&options.file), shown(&why.to_string()));
    }
    Ok(path)
}

fn finish(opened: &Opened, video: &Path, options: &Options) -> Result<Imported> {
    let imported = opened
        .project(&open(video)?)
        .map_err(|why| anyhow!("{}: {}", name(&options.file), shown(&why.to_string())))?;
    let bytes = imported.project.to_bytes();
    write_new(
        &options.project,
        &bytes.map_err(|why| anyhow!(shown(&why.to_string())))?,
    )?;
    Ok(imported)
}

fn no_video(opened: &Opened) -> String {
    let called = opened
        .video_name()
        .map(|video| format!(" It was called {}.", quoted(video)));
    format!(
        "This file does not have its video in it.{} Find the video, and add it to the command \
         with --video.",
        called.unwrap_or_default()
    )
}

fn told(imported: &Imported) -> String {
    let mut left_out = imported.left_out.clone();
    if imported.colours.iter().any(Option::is_some) {
        left_out.push("The colours, because our projects do not keep any.".into());
    }
    let list = |heading: &str, lines: &[String]| {
        let lines: String = lines.iter().map(|l| format!("  {}\n", shown(l))).collect();
        format!("{heading}:\n{lines}")
    };
    let mut told = list("Brought across", &imported.brought);
    if !left_out.is_empty() {
        told += &list("Not brought across", &left_out);
    }
    told
}
