//! Opens videos and projects.

use super::in_use::InUse;
use super::sample::{self, Sample};
use super::share::is_together;
use super::tell::Teller;
use super::unpacked::{self, Place};
use crate::model::{Clip, News, NoVideo, Opened, is_project};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracker_core::project::{self, Project};
use tracker_core::video::{Stop, Video};

const STUCK: &str = "This file is still being read from the last time. If it is on a network or USB drive, check that drive, then try again.";

/// Something opened.
pub struct Found {
    pub video: Video,
    pub opened: Opened,
    /// The project as it is in its file.
    pub in_file: Option<Project>,
    /// Where the video is, if it came in one file with the project.
    pub place: Option<Arc<Place>>,
}

/// The news is that it did not work.
pub type Opening = Result<Found, News>;

#[derive(Clone, Default)]
pub struct Opener {
    pub files: InUse,
    sample: Sample,
}

impl Opener {
    pub fn file(&self, path: &Path, stop: &Stop, tell: &Teller) -> Opening {
        // So that it means the same file from any folder.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        if let Ok(all) = unpacked::folder() {
            unpacked::sweep(&all);
        }
        if is_project(&path) {
            self.project(path, stop, tell)
        } else {
            self.new_project(&path, stop)
        }
    }

    pub fn sample(&self, stop: &Stop) -> Opening {
        let path = self.sample.clip(stop);
        let path = path.map_err(|why| News::NotOpened(why.to_string()))?;
        self.new_project(&path, stop)
    }

    /// Open a project with the video that the user found for it. If that is the
    /// wrong one, the project goes on waiting.
    pub fn attach(&self, waiting: NoVideo, video: &Path, stop: &Stop) -> Opening {
        let video = std::path::absolute(video).unwrap_or_else(|_| video.to_owned());
        self.join(waiting, &video, stop)
    }

    fn new_project(&self, path: &Path, stop: &Stop) -> Opening {
        let video = self.video(path, stop).map_err(News::NotOpened)?;
        let opened = Opened {
            clip: self.clip(&video),
            project: Project::new(project::Clip::of(&video)),
            file: None,
        };
        Ok(Found {
            video,
            opened,
            in_file: None,
            place: None,
        })
    }

    fn project(&self, file: PathBuf, stop: &Stop, tell: &Teller) -> Opening {
        let project = {
            let using = self.files.once_free(&file);
            let _using = using.ok_or_else(|| News::NotOpened(STUCK.into()))?;
            if is_together(&file) {
                return self.together(file, stop, tell);
            }
            Project::open(&file).map_err(|why| News::NotOpened(why.to_string()))?
        };
        let mut waiting = NoVideo {
            project,
            file,
            why: None,
        };
        let beside = waiting.project.video_beside(&waiting.file);
        let video = match beside {
            Some(video) => video,
            None if waiting.project.clip.name == sample::NAME => match self.sample.clip(stop) {
                Ok(video) => video,
                Err(why) => {
                    waiting.why = Some(why.to_string());
                    return Err(News::VideoMissing(Box::new(waiting)));
                }
            },
            None => return Err(News::VideoMissing(Box::new(waiting))),
        };
        self.join(waiting, &video, stop)
    }

    pub(super) fn join(&self, waiting: NoVideo, path: &Path, stop: &Stop) -> Opening {
        let video = self.video(path, stop).and_then(|video| {
            let same = waiting.project.clip.check(&video);
            same.map(|()| video).map_err(|why| why.to_string())
        });
        let video = match video {
            Ok(video) => video,
            Err(why) => {
                let why = Some(why);
                return Err(News::VideoMissing(Box::new(NoVideo { why, ..waiting })));
            }
        };
        let NoVideo { project, file, .. } = waiting;
        let in_file = Some(project.clone());
        // It may have been renamed. The new name is where to look next time.
        let name = project::Clip::of(&video).name;
        let opened = Opened {
            clip: self.clip(&video),
            project: Project {
                clip: project::Clip {
                    name,
                    ..project.clip
                },
                ..project
            },
            file: Some(file),
        };
        Ok(Found {
            video,
            opened,
            in_file,
            place: None,
        })
    }

    fn video(&self, path: &Path, stop: &Stop) -> Result<Video, String> {
        let _using = self.files.once_free(path).ok_or(STUCK)?;
        Video::open_until(path, stop).map_err(|why| why.to_string())
    }

    fn clip(&self, video: &Video) -> Clip {
        let name = video.path.file_name().unwrap_or_default();
        Clip {
            name: name.to_string_lossy().into_owned(),
            width: video.width,
            height: video.height,
            times: (0..video.frame_count()).map(|i| video.time(i)).collect(),
            sample: self.sample.is(&video.path),
        }
    }
}
