//! Numbered pictures opened as a clip: which belong together, and what is wrong with them.

use super::head::{Head, Kind};
use super::run::Stop;
use super::stills::Stills;
use super::{PICTURE_RATE, Picture, Ratio, Times, Video, VideoError};
use crate::sequence::{Alike, Gap, MOST, Numbered, Sequence, natural_order};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Endings of the picture files that can be read.
pub const PICTURES: [&str; 6] = ["jpg", "jpeg", "png", "bmp", "tif", "tiff"];

/// Endings of others that people have, to say what to do with them.
const OTHERS: [&str; 5] = ["heic", "heif", "webp", "dng", "avif"];

/// How many names to tell.
const FEW: usize = 3;

/// How many runs of one folder are offered. Each has to be looked at.
const MOST_RUNS: usize = 50;

/// Numbers further apart than this do not count pictures, and their times would be too
/// long to work with.
const MOST_STEPS: u64 = 1_000_000_000;

/// Whether a name says that this is a picture in a file of its own.
pub fn is_picture(path: &Path) -> bool {
    has_ending(path, &PICTURES)
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| endings.iter().any(|one| ending.eq_ignore_ascii_case(one)))
}

/// Pictures that could be opened together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// In order of their numbers, unless there is a problem.
    pub files: Vec<PathBuf>,
    /// The names of the first and the last.
    pub ends: [String; 2],
    /// Why they cannot be opened, if they cannot.
    pub problem: Option<String>,
    /// What to know before opening them.
    pub notes: Vec<String>,
}

/// What can be opened after somebody chose pictures or a folder of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The run that the chosen pictures are part of, or every run in the folder.
    pub runs: Vec<Choice>,
    /// Only the pictures chosen, if they are not all of the run.
    pub chosen: Option<Choice>,
    /// What else there is to say about the folder.
    pub notes: Vec<String>,
}

impl Offer {
    /// See what these files belong to, or what is in this one folder.
    pub fn of(paths: &[PathBuf], stop: &Stop) -> Result<Self, VideoError> {
        // Or `a.png` would be another file than `./a.png` in the list of the folder.
        let absolute = |path: &PathBuf| std::path::absolute(path).unwrap_or_else(|_| path.clone());
        let paths: Vec<PathBuf> = paths.iter().map(absolute).collect();
        let to_stop = stop.clone();
        stop.unless_stopped(move || look(&paths, &to_stop))?
    }

    /// The only thing to do, if there is nothing to ask or to tell.
    pub fn is_plain(&self) -> Option<&Choice> {
        let [run] = &self.runs[..] else {
            return None;
        };
        let is_plain = self.chosen.is_none()
            && self.notes.is_empty()
            && run.notes.is_empty()
            && run.problem.is_none();
        is_plain.then_some(run)
    }
}

fn look(paths: &[PathBuf], stop: &Stop) -> Result<Offer, VideoError> {
    let [first, others @ ..] = paths else {
        return Err(refused("There are no pictures."));
    };
    if paths.iter().any(|path| path.is_dir()) {
        if !others.is_empty() {
            return Err(refused("Choose pictures or one folder, not both."));
        }
        return in_folder(first, stop);
    }
    if let Some(other) = paths.iter().find(|path| !is_picture(path)) {
        return Err(refused(&format!(
            "{} is not a picture that can be read. Choose only pictures, or open it by itself.",
            name(other)
        )));
    }
    let chosen: BTreeSet<&PathBuf> = paths.iter().collect();
    let folder = first.parent().unwrap_or(Path::new(""));
    if paths.iter().any(|path| path.parent() != first.parent()) {
        return Err(refused(
            "These pictures are in different folders. Put them into one folder first.",
        ));
    }
    let mut files = Folder::read(folder).unwrap_or_default().pictures;
    // A link, or a folder that may not be listed.
    files.extend(
        chosen
            .iter()
            .filter(|path| !files.contains(path))
            .map(|path| (*path).clone())
            .collect::<Vec<_>>(),
    );
    let names: Vec<String> = files.iter().map(|file| name(file)).collect();
    let place = files.iter().position(|file| file == first).unwrap_or(0);
    let run = Alike::new(&names).run_of(place);
    let run: Vec<PathBuf> = run.into_iter().map(|i| files[i].clone()).collect();
    let in_run = run.iter().filter(|file| chosen.contains(file)).count();
    let is_all = chosen.len() == run.len();
    let only = |stop| Choice::of(chosen.iter().map(|path| (*path).clone()).collect(), stop);
    let (runs, chosen) = match (in_run == chosen.len(), is_all) {
        (true, true) => (vec![Choice::of(run, stop)?], None),
        (true, false) => (vec![Choice::of(run, stop)?], Some(only(stop)?)),
        // They belong to no run, which their names will say.
        (false, _) => (vec![only(stop)?], None),
    };
    Ok(Offer {
        runs,
        chosen,
        notes: Vec::new(),
    })
}

fn in_folder(folder: &Path, stop: &Stop) -> Result<Offer, VideoError> {
    let Folder { pictures, unread } = Folder::read(folder)?;
    let unread = (unread > 0).then(|| {
        let pictures = counted(unread);
        format!("{pictures} in this folder cannot be read here, such as HEIC or WebP. Save them as JPEG or PNG first.")
    });
    if pictures.is_empty() {
        return Err(refused(&unread.unwrap_or_else(|| {
            "There are no pictures in this folder. JPEG, PNG, TIFF and BMP can be read.".into()
        })));
    }
    let names: Vec<String> = pictures.iter().map(|file| name(file)).collect();
    let runs = Alike::new(&names).runs(&names);
    let (runs, alone): (Vec<_>, Vec<_>) = runs.into_iter().partition(|run| run.len() > 1);
    let mut notes: Vec<String> = unread.into_iter().collect();
    // Pictures that are all by themselves can still be opened one at a time.
    let mut runs = if runs.is_empty() {
        alone
    } else {
        if !alone.is_empty() {
            let names: Vec<&str> = alone.iter().map(|run| names[run[0]].as_str()).collect();
            notes.push(format!("Not part of a run: {}.", few(&names)));
        }
        runs
    };
    if runs.len() > MOST_RUNS {
        let more = runs.len() - MOST_RUNS;
        notes.push(format!(
            "{more} more are not listed. Open one of their pictures instead."
        ));
        runs.truncate(MOST_RUNS);
    }
    let runs = runs.into_iter().map(|run| {
        let files = run.into_iter().map(|i| pictures[i].clone()).collect();
        Choice::of(files, stop)
    });
    Ok(Offer {
        runs: runs.collect::<Result<_, _>>()?,
        chosen: None,
        notes,
    })
}

#[derive(Default)]
struct Folder {
    pictures: Vec<PathBuf>,
    /// How many pictures of other kinds there are.
    unread: usize,
}

impl Folder {
    /// The pictures right inside a folder. Links are left alone, as they could lead
    /// anywhere, and so are hidden files, as macOS puts one beside each picture on a USB
    /// drive.
    fn read(folder: &Path) -> io::Result<Self> {
        let folder = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder
        };
        let mut found = Self::default();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
            if is_hidden || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let path = folder.join(entry.file_name());
            if is_picture(&path) {
                found.pictures.push(path);
            } else if has_ending(&path, &OTHERS) {
                found.unread += 1;
            }
        }
        Ok(found)
    }
}

/// The same pictures as a project has, from the folder that `like` is in. `like` is one of
/// them, or was, and may have been given another name together with the rest.
///
/// # Errors
/// In words, which pictures are missing.
pub fn find_pictures(numbered: &Numbered, like: &Path) -> Result<Vec<PathBuf>, VideoError> {
    let folder = like.parent().unwrap_or(Path::new(""));
    let files = Folder::read(folder)?.pictures;
    let names: Vec<String> = files.iter().map(|file| name(file)).collect();
    let found = numbered.find(&names, &name(like)).map_err(|missing| {
        refused(&format!(
            "Not all of its pictures are there. Missing: {}.",
            listed(&missing)
        ))
    })?;
    Ok(found.into_iter().map(|i| files[i].clone()).collect())
}

/// Pictures put in order, with what their files say.
struct Ordered {
    files: Vec<PathBuf>,
    sequence: Sequence,
    head: Head,
    /// What is wrong with those that cannot be read.
    unread: Vec<String>,
}

impl Ordered {
    fn of(mut files: Vec<PathBuf>, stop: &Stop) -> Result<Self, VideoError> {
        files.sort_by(|a, b| natural_order(&name(a), &name(b)));
        let names: Vec<String> = files.iter().map(|file| name(file)).collect();
        let sequence = Sequence::new(&names, PICTURE_RATE).map_err(refused_by)?;
        if sequence
            .steps()
            .last()
            .is_some_and(|steps| steps > MOST_STEPS)
        {
            return Err(refused(
                "The numbers in these names are too far apart to count pictures. Rename the pictures with one running number.",
            ));
        }
        if files.len() > MOST {
            return Err(refused(
                "There are more pictures than can be opened together.",
            ));
        }
        let mut heads: Vec<Option<Head>> = Vec::with_capacity(files.len());
        let mut unread = Vec::new();
        for (file, name) in files.iter().zip(&names) {
            stop.check()?;
            let head = File::open(file)
                .map_err(|why| why.to_string())
                .and_then(Head::read);
            // The first that can be read says what kind they are.
            let kind = heads.iter().flatten().next().map(|head| head.kind);
            heads.push(match head {
                Ok(head) if kind.is_some_and(|kind| kind != head.kind) => {
                    unread.push(format!(
                        "{name} (it is another kind of picture than the others)"
                    ));
                    None
                }
                Ok(head) => Some(head),
                Err(why) => {
                    unread.push(format!("{name} ({why})"));
                    None
                }
            });
        }
        let Some(head) = heads.iter().flatten().next().copied() else {
            let unread: Vec<&str> = unread.iter().map(String::as_str).collect();
            return Err(refused(&format!("Cannot be read: {}.", few(&unread))));
        };
        // Those that cannot be read are said by themselves.
        let sizes: Vec<_> = heads
            .iter()
            .map(|h| h.map_or(head.shown(), |h| h.shown()))
            .collect();
        sequence.common_size(&sizes).map_err(refused_by)?;
        let turned = |other: &Option<Head>| other.is_some_and(|other| other.turn != head.turn);
        if let Some(i) = heads.iter().position(turned) {
            return Err(refused(&format!(
                "The camera was held another way for {} than for {}. All must be the same way up.",
                names[i], names[0]
            )));
        }
        Ok(Self {
            files,
            sequence,
            head,
            unread,
        })
    }

    fn notes(&self) -> Vec<String> {
        let mut notes = self.sequence.notes();
        let numbers = self.sequence.steps().last().unwrap_or(0) + 1;
        if numbers > 2 * self.files.len() as u64 {
            notes.push(
                "More numbers are missing than there are pictures. Check that the numbers count pictures, and are not dates or times of day.".into(),
            );
        }
        if !self.unread.is_empty() {
            let unread: Vec<&str> = self.unread.iter().map(String::as_str).collect();
            let their = if unread.len() == 1 {
                "Its place stays"
            } else {
                "Their places stay"
            };
            notes.push(format!("Cannot be read: {}. {their} empty.", few(&unread)));
        }
        notes
    }
}

impl Choice {
    fn of(files: Vec<PathBuf>, stop: &Stop) -> Result<Self, VideoError> {
        let (files, problem, notes) = match Ordered::of(files.clone(), stop) {
            Ok(ordered) => {
                let notes = ordered.notes();
                (ordered.files, None, notes)
            }
            Err(VideoError::Pictures(why)) => {
                let mut files = files;
                files.sort_by(|a, b| natural_order(&name(a), &name(b)));
                (files, Some(why), Vec::new())
            }
            Err(why) => return Err(why),
        };
        let end = |file: Option<&PathBuf>| file.map(|file| name(file)).unwrap_or_default();
        Ok(Self {
            ends: [end(files.first()), end(files.last())],
            files,
            problem,
            notes,
        })
    }
}

impl Video {
    /// Open pictures whose names differ in one number as a clip, in the order of that
    /// number. One picture alone needs no number. Nobody knows when they were taken, so
    /// their times only count them, as [`PICTURE_RATE`] says.
    ///
    /// Pictures that cannot be read have a frame, but it is missing. See [`Offer`] for
    /// what to say about them before.
    pub fn open_pictures(files: &[PathBuf], stop: &Stop) -> Result<Self, VideoError> {
        let (files, to_stop) = (files.to_vec(), stop.clone());
        stop.unless_stopped(move || {
            let Ordered {
                files,
                sequence,
                head,
                ..
            } = Ordered::of(files, &to_stop)?;
            let steps = sequence.steps().map(|n| i64::try_from(n).unwrap_or(i64::MAX));
            let base = Ratio {
                top: 1,
                bottom: PICTURE_RATE as i64,
            };
            let times = Times::new(base, steps.collect())
                .ok_or_else(|| refused("There are no pictures."))?;
            let path = files[0].clone();
            let source = Stills {
                files: files.into(),
                head,
            };
            let video = Self::new(path, head.shown(), times, Arc::new(source));
            let video = video.with_numbers(sequence.numbered());
            // The heads may be all that is left of them.
            match video.frames(0, Picture::Yuv)?.next() {
                Some(first) => first.map(|_| video),
                None => Err(refused(match head.kind {
                    Kind::Tiff => "None of these pictures can be decoded. TIFF files come in many kinds. Save them as PNG first.",
                    _ => "None of these pictures can be decoded. They may be damaged. Save them as PNG first.",
                })),
            }
        })?
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn refused(why: &str) -> VideoError {
    VideoError::Pictures(why.into())
}

fn refused_by(why: crate::sequence::SequenceError) -> VideoError {
    VideoError::Pictures(why.to_string())
}

fn counted(pictures: usize) -> String {
    if pictures == 1 {
        "1 picture".into()
    } else {
        format!("{pictures} pictures")
    }
}

fn few(all: &[&str]) -> String {
    let shown = all[..all.len().min(FEW)].join(", ");
    match all.len().saturating_sub(FEW) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

fn listed(gaps: &[Gap]) -> String {
    let gaps: Vec<String> = gaps.iter().map(Gap::to_string).collect();
    few(&gaps.iter().map(String::as_str).collect::<Vec<_>>())
}
