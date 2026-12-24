//! Opens videos and projects, and makes the sample clip.

use super::engine::Teller;
use crate::model::{Clip, News, Opened, is_project};
use std::path::{Path, PathBuf};
use std::{env, fs, process};
use tracker_core::demo;
use tracker_core::project::Project;
use tracker_core::video::{Video, VideoError};

/// The sample's file name. A project made from it can be opened after the clip
/// itself has been cleared away, because it can be made again.
const SAMPLE: &str = "sample throw.mp4";

pub fn file(path: &Path, tell: &Teller) {
    let opened = if is_project(path) {
        project(path)
    } else {
        video(path)
    };
    finish(opened, tell);
}

pub fn attach(project: Project, path: &Path, tell: &Teller) {
    finish(join(project, path, None), tell);
}

pub fn sample(tell: &Teller) {
    let made = sample_clip().map_err(|why| News::NotOpened(why.to_string()));
    finish(made.and_then(|path| video(&path)), tell);
}

type Found = Result<(Video, Opened), News>;

fn finish(found: Found, tell: &Teller) {
    match found {
        Ok((video, opened)) => {
            if tell.video(video) {
                tell.tell(News::Opened(Box::new(opened)));
            }
        }
        Err(news) => {
            tell.tell(news);
        }
    }
}

/// Make the sample clip, unless this program has already done so.
fn sample_clip() -> Result<PathBuf, VideoError> {
    // A folder of its own, so that two windows do not write the same file.
    let folder = env::temp_dir().join(format!("open-physics-tracker-{}", process::id()));
    let path = folder.join(SAMPLE);
    if !path.is_file() {
        fs::create_dir_all(&folder)?;
        demo::write(&path)?;
    }
    Ok(path)
}

fn open_video(path: &Path) -> Result<Video, News> {
    // So that a project saved elsewhere still finds its video.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    Video::open(&path).map_err(|why| News::NotOpened(why.to_string()))
}

fn video(path: &Path) -> Found {
    let video = open_video(path)?;
    let opened = Opened {
        clip: clip(&video),
        project: Project::new(&video),
        file: None,
    };
    Ok((video, opened))
}

fn project(path: &Path) -> Found {
    let project = Project::open(path).map_err(|why| News::NotOpened(why.to_string()))?;
    let clip = if project.video.is_file() {
        project.video.clone()
    } else {
        let sample = is_sample(&project.video).then(sample_clip);
        match sample {
            Some(Ok(sample)) => sample,
            _ => return Err(News::VideoMissing(Box::new(project))),
        }
    };
    join(project, &clip, Some(path.to_owned()))
}

fn join(mut project: Project, path: &Path, file: Option<PathBuf>) -> Found {
    let video = open_video(path)?;
    project.video.clone_from(&video.path);
    let opened = Opened {
        clip: clip(&video),
        project,
        file,
    };
    Ok((video, opened))
}

fn is_sample(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == SAMPLE)
}

fn clip(video: &Video) -> Clip {
    let name = video.path.file_name().unwrap_or_default();
    Clip {
        name: name.to_string_lossy().into_owned(),
        width: video.width,
        height: video.height,
        times: (0..video.frame_count()).map(|i| video.time(i)).collect(),
        sample: is_sample(&video.path),
    }
}
