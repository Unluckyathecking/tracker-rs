//! Opens videos and projects.

use super::in_use::InUse;
use super::sample::{self, Sample};
use super::unpacked::Unpacked;
use crate::model::{Clip, News, NoVideo, Opened, Report, Wanted, is_project};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use tracker_core::import::{self, Foreign, ImportError};
use tracker_core::project::{self, Project};
use tracker_core::video::{Stop, Video};

const STUCK: &str = "This file is still being read from the last time. If it is on a network or USB drive, check that drive, then try again.";

/// Something opened.
pub struct Found {
    pub video: Video,
    pub opened: Opened,
    /// The project as it is in its file.
    pub in_file: Option<Project>,
    /// What came of the file of another program that it is from.
    pub report: Option<Report>,
    /// Where the video is if it was inside such a file.
    pub unpacked: Option<Unpacked>,
}

/// The news is that it did not work.
pub type Opening = Result<Found, News>;

#[derive(Clone, Default)]
pub struct Opener {
    pub files: InUse,
    sample: Sample,
}

impl Opener {
    pub fn file(&self, path: &Path, stop: &Stop) -> Opening {
        // So that it means the same file from any folder.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        if is_project(&path) {
            self.project(path, stop)
        } else if import::is_foreign(&path) {
            self.foreign(&path, None, stop)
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
        if !import::is_foreign(&video) {
            return self.join(waiting, &video, stop);
        }
        // It may be the file that this project came from.
        let why = match self.take_out(&video, stop) {
            Ok((_, Some(unpacked))) => {
                let found = self.join(waiting, unpacked.video(), stop)?;
                return Ok(Found {
                    unpacked: Some(unpacked),
                    ..found
                });
            }
            Ok((foreign, None)) => import::no_video(&*foreign),
            Err(why) => why,
        };
        let why = Some(why);
        Err(News::VideoMissing(Box::new(NoVideo { why, ..waiting })))
    }

    /// Open a file of another program with the video that the user found for it.
    pub fn import(&self, file: &Path, video: &Path, stop: &Stop) -> Opening {
        let video = std::path::absolute(video).unwrap_or_else(|_| video.to_owned());
        self.foreign(file, Some(&video), stop)
    }

    /// Open a file of another program, with its own video if none is `given`.
    fn foreign(&self, file: &Path, given: Option<&Path>, stop: &Stop) -> Opening {
        let read = match given {
            Some(_) => self.read_foreign(file).map(|foreign| (foreign, None)),
            None => self.take_out(file, stop),
        };
        let (foreign, unpacked) = read.map_err(News::NotOpened)?;
        let ask = |why| {
            News::VideoWanted(Box::new(Wanted {
                file: file.to_owned(),
                which: import::no_video(&*foreign),
                why,
            }))
        };
        let inside = unpacked.as_ref().map(Unpacked::video);
        let Some(path) = given.or(inside) else {
            return Err(ask(None));
        };
        let video = self.video(path, stop).map_err(|why| match given {
            Some(_) => ask(Some(why)),
            None => News::NotOpened(format!("The video in this file cannot be opened. {why}")),
        })?;
        let imported = foreign.project(&video).map_err(|why| match why {
            ImportError::OtherVideo(why) if given.is_some() => ask(Some(why)),
            why => News::NotOpened(why.to_string()),
        })?;
        let report = Report::new(file, unpacked.is_some(), &imported);
        let opened = Opened {
            clip: self.clip(&video),
            project: imported.project,
            file: None,
            recovered: None,
        };
        Ok(Found {
            video,
            opened,
            in_file: None,
            report: Some(report),
            unpacked,
        })
    }

    /// Read a file of another program and take its video out, if there is one in it.
    fn take_out(
        &self,
        file: &Path,
        stop: &Stop,
    ) -> Result<(Box<dyn Foreign>, Option<Unpacked>), String> {
        let _using = self.files.once_free(file).ok_or(STUCK)?;
        let mut foreign = read_foreign(file)?;
        let unpacked = Unpacked::from(&mut *foreign, stop).map_err(|why| match why {
            // The file itself has been read by now.
            ImportError::Io(why) => format!(
                "There may not be enough room on this computer for the video in this file. ({why})"
            ),
            why => why.to_string(),
        })?;
        Ok((foreign, unpacked))
    }

    fn read_foreign(&self, file: &Path) -> Result<Box<dyn Foreign>, String> {
        let _using = self.files.once_free(file).ok_or(STUCK)?;
        read_foreign(file)
    }

    fn new_project(&self, path: &Path, stop: &Stop) -> Opening {
        let video = self.video(path, stop).map_err(News::NotOpened)?;
        let opened = Opened {
            clip: self.clip(&video),
            project: Project::new(project::Clip::of(&video)),
            file: None,
            recovered: None,
        };
        Ok(Found {
            video,
            opened,
            in_file: None,
            report: None,
            unpacked: None,
        })
    }

    fn project(&self, file: PathBuf, stop: &Stop) -> Opening {
        let project = {
            let using = self.files.once_free(&file);
            let _using = using.ok_or_else(|| News::NotOpened(STUCK.into()))?;
            Project::open(&file).map_err(|why| News::NotOpened(why.to_string()))?
        };
        let waiting = NoVideo {
            project,
            file: Some(file),
            recovered: None,
            why: None,
        };
        self.find(waiting, stop)
    }

    /// Open a project with its video, if that can be found without asking.
    pub fn find(&self, mut waiting: NoVideo, stop: &Stop) -> Opening {
        let file = waiting.file.as_ref();
        let beside = file.and_then(|file| waiting.project.video_beside(file));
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

    fn join(&self, waiting: NoVideo, path: &Path, stop: &Stop) -> Opening {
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
        let NoVideo {
            project,
            file,
            recovered,
            ..
        } = waiting;
        // What a crash left behind is in no file of the user's.
        let in_file = file.is_some().then(|| project.clone());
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
            file,
            recovered,
        };
        Ok(Found {
            video,
            opened,
            in_file,
            report: None,
            unpacked: None,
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

fn read_foreign(path: &Path) -> Result<Box<dyn Foreign>, String> {
    // Opening something like a pipe could wait for ever.
    if !path.is_file() {
        return Err("There is no such file any more.".into());
    }
    let file = File::open(path).map_err(ImportError::Io);
    let foreign = file.and_then(|file| import::open(BufReader::new(file)));
    foreign.map_err(|why| why.to_string())
}
