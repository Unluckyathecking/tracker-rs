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
use tracker_core::video::{Offer, Stop, Video, is_picture};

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
        } else if is_picture(&path) || is_folder(&path, stop)? {
            self.look_at(&[path], stop)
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
        if waiting.project.pictures.is_some() {
            // The folder that they are in does as well as one of them.
            let one = match is_folder(&video, stop)? {
                true => {
                    let inside = video.join("any");
                    waiting.project.first_beside(&inside).unwrap_or_default()
                }
                false => video,
            };
            return self.join_pictures(waiting, one, stop);
        }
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
        Err(News::VideoMissing(Box::new(NoVideo {
            why,
            some_at: None,
            ..waiting
        })))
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
        Ok(self.new_clip(video))
    }

    fn new_clip(&self, video: Video) -> Found {
        let opened = Opened {
            clip: self.clip(&video),
            project: Project::of(&video),
            file: None,
            recovered: None,
        };
        Found {
            video,
            opened,
            in_file: None,
            report: None,
            unpacked: None,
        }
    }

    /// See what these pictures or this folder belong to. If there is nothing to choose
    /// and nothing to tell, open them.
    pub fn look_at(&self, paths: &[PathBuf], stop: &Stop) -> Opening {
        let offer = Offer::of(paths, stop).map_err(|why| News::NotOpened(why.to_string()))?;
        match offer.is_plain() {
            Some(run) => self.new_pictures(&run.files, stop),
            None => Err(News::Offered(Box::new(offer))),
        }
    }

    pub fn new_pictures(&self, files: &[PathBuf], stop: &Stop) -> Opening {
        let video = self.pictures(files, stop).map_err(News::NotOpened)?;
        Ok(self.new_clip(video))
    }

    fn pictures(&self, files: &[PathBuf], stop: &Stop) -> Result<Video, String> {
        let first = files.first().ok_or("There are no pictures.")?;
        let _using = self.files.once_free(first).ok_or(STUCK)?;
        Video::open_pictures(files, stop).map_err(|why| why.to_string())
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
            some_at: None,
        };
        self.find(waiting, stop)
    }

    /// Open a project with its video, if that can be found without asking.
    pub fn find(&self, mut waiting: NoVideo, stop: &Stop) -> Opening {
        let file = waiting.file.as_ref();
        if waiting.project.pictures.is_some() {
            let Some(file) = file else {
                return Err(News::VideoMissing(Box::new(waiting)));
            };
            let first = waiting.project.first_beside(file).unwrap_or_default();
            return self.join_pictures(waiting, first, stop);
        }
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
        self.join_clip(waiting, self.video(path, stop))
    }

    /// The same with its pictures, or why they were not found.
    fn join_pictures(&self, waiting: NoVideo, one: PathBuf, stop: &Stop) -> Opening {
        match waiting.project.pictures_like(&one) {
            Ok(files) => self.join_clip(waiting, self.pictures(&files, stop)),
            Err(why) => {
                let some = waiting.project.some_pictures_like(&one);
                Err(News::VideoMissing(Box::new(NoVideo {
                    why: Some(why.to_string()),
                    some_at: some.is_ok().then_some(one),
                    ..waiting
                })))
            }
        }
    }

    /// Open a project without the pictures that are gone, as the user has said.
    pub fn attach_some(&self, waiting: NoVideo, stop: &Stop) -> Opening {
        let one = waiting.some_at.clone().unwrap_or_default();
        let files = waiting.project.some_pictures_like(&one);
        let files = files.map_err(|why| why.to_string());
        self.join_clip(waiting, files.and_then(|files| self.pictures(&files, stop)))
    }

    fn join_clip(&self, waiting: NoVideo, video: Result<Video, String>) -> Opening {
        let video = video.and_then(|video| {
            let same = waiting.project.clip.check(&video);
            same.map(|()| video).map_err(|why| why.to_string())
        });
        let video = match video {
            Ok(video) => video,
            Err(why) => {
                let why = Some(why);
                return Err(News::VideoMissing(Box::new(NoVideo {
                    why,
                    some_at: None,
                    ..waiting
                })));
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

/// Asked away from the thread that waits, as a drive may not answer.
fn is_folder(path: &Path, stop: &Stop) -> Result<bool, News> {
    let path = path.to_owned();
    let found = stop.unless_stopped(move || path.is_dir());
    found.map_err(|why| News::NotOpened(why.to_string()))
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
