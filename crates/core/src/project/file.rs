//! Saving a project and opening it again.

use super::write::write_whole;
use super::{Project, check, room};
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(target_arch = "wasm32"))]
use crate::sequence::Numbered;
use crate::video::{VideoError, find_pictures, find_some_pictures};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Raise this for every new field and every new choice within one, even an optional
/// one, once a version has been released. An older program would otherwise open the
/// file, and lose what it does not know when it saves. What a tool keeps in its own
/// part is the exception, as [`Project::set_part`] does not let that happen.
const VERSION: u32 = 1;

/// Room for about half a million marks. Anything larger is something else.
const MAX_BYTES: usize = 128 << 20;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("Could not read or write the project. {0}")]
    Io(#[from] std::io::Error),
    #[error("This is not a project file, or it is damaged. {0}")]
    Damaged(String),
    #[error("This project was made by a newer version of the program.")]
    Newer,
    #[error("This file is too large to be a project.")]
    TooLarge,
    #[error("This project cannot be saved. {0}")]
    Unsound(String),
    #[error(
        "This is not the video the project was made with. The project needs {wanted}, but this is {found}."
    )]
    OtherVideo { wanted: String, found: String },
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Serialize)]
struct Saved<'a> {
    version: u32,
    #[serde(flatten)]
    project: &'a Project,
}

impl Project {
    /// The contents of a project file. Whatever this writes can be read again.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProjectError> {
        check::check(self).map_err(ProjectError::Unsound)?;
        let saved = Saved {
            version: VERSION,
            project: self,
        };
        let bytes =
            serde_json::to_vec(&saved).map_err(|why| ProjectError::Unsound(why.to_string()))?;
        if bytes.len() > MAX_BYTES {
            return Err(ProjectError::Unsound("It is too large.".into()));
        }
        Ok(bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProjectError> {
        if bytes.len() > MAX_BYTES {
            return Err(ProjectError::TooLarge);
        }
        // The reason can quote the file.
        let damaged = |why: serde_json::Error| {
            let why = why.to_string();
            // Where in the file that was helps nobody.
            let limits = [room::TOO_MUCH, check::TOO_MANY];
            let limit = limits.into_iter().find(|limit| why.starts_with(limit));
            ProjectError::Damaged(check::cleaned(limit.unwrap_or(&why)))
        };
        // Later versions may differ anywhere else, so look at this alone first.
        let Header { version } = serde_json::from_slice(bytes).map_err(damaged)?;
        if version > VERSION {
            return Err(ProjectError::Newer);
        }
        let project = serde_json::from_slice(bytes).map_err(damaged)?;
        check::check(&project).map_err(ProjectError::Damaged)?;
        Ok(project)
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        Ok(write_whole(path, &self.to_bytes()?)?)
    }

    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        Self::from_bytes(&bytes)
    }

    /// The video, if it is beside the project. If not, ask the user.
    ///
    /// Projects are passed around, and looking at a path chosen by someone else can
    /// contact another machine. So this never leaves the project's own folder, and
    /// does not follow a link out of it.
    pub fn video_beside(&self, project: &Path) -> Option<PathBuf> {
        let path = beside(project, &self.clip.name)?;
        // Looks at the link itself, where `is_file` would go where it leads.
        let real = fs::symlink_metadata(&path).is_ok_and(|found| found.is_file());
        real.then_some(path)
    }

    /// As [`video_beside`](Self::video_beside), for a project whose clip is pictures: all of
    /// them, in order.
    ///
    /// # Errors
    /// Which are missing, in words.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pictures_beside(&self, project: &Path) -> Result<Vec<PathBuf>, VideoError> {
        self.pictures_like(&self.first_beside(project).unwrap_or_default())
    }

    /// Where the first of the pictures would be if it is beside the project. `None` if its
    /// name would lead elsewhere.
    pub fn first_beside(&self, project: &Path) -> Option<PathBuf> {
        beside(project, &self.clip.name)
    }

    /// The pictures of this project from the folder where this one is, which may all have
    /// been given another name.
    ///
    /// # Errors
    /// Which are missing, in words.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pictures_like(&self, one: &Path) -> Result<Vec<PathBuf>, VideoError> {
        find_pictures(self.numbered()?, one)
    }

    /// As [`pictures_like`](Self::pictures_like), if some are gone. In their places are
    /// files that do not exist, whose frames will be missing.
    ///
    /// # Errors
    /// If not one of them is there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn some_pictures_like(&self, one: &Path) -> Result<Vec<PathBuf>, VideoError> {
        find_some_pictures(self.numbered()?, one)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn numbered(&self) -> Result<&Numbered, VideoError> {
        self.pictures.as_ref().ok_or_else(|| {
            VideoError::Pictures("This project was made with a video, not with pictures.".into())
        })
    }
}

/// Settled from the text alone, before touching any file.
fn beside(project: &Path, name: &str) -> Option<PathBuf> {
    Some(project.with_file_name(plain_name(name)?))
}

/// The last part of a path written on any system, if it can only be a file name.
/// Joining anything more to a folder could lead out of it.
pub(crate) fn plain_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    // A colon there marks a drive or a hidden part of another file.
    let special = cfg!(windows) && (name.contains(':') || is_device(name));
    (!matches!(name, "" | "." | "..") && !special).then_some(name)
}

/// Windows counts the raised digits too.
const PORTS: [char; 13] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
];

/// Names that Windows gives to devices, whatever folder and ending they have.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|port| {
        stem.strip_prefix(port)
            .is_some_and(|n| n.chars().count() == 1 && n.contains(PORTS))
    });
    numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one place that would be looked at, worked out without looking.
    fn looked_at(video: &str, project: &str) -> Option<PathBuf> {
        beside(Path::new(project), video)
    }

    #[test]
    fn device_names_are_known_in_any_dress() {
        for name in [
            "NUL",
            "nul",
            "CON",
            "con.mp4",
            "Aux.tar.gz",
            "PRN",
            "COM1.mp4",
            "com9",
            "COM0",
            "LPT1",
            "lpt9.mov",
            "COM¹",
            "LPT³.mp4",
            "CONIN$",
            "conout$",
            "NUL .mp4",
            "nul  ",
        ] {
            assert!(is_device(name), "{name}");
        }
        for name in [
            "null.mp4",
            "console.mp4",
            "com.mp4",
            "COM10.mp4",
            "COMA",
            "lpt.mp4",
            "a.con",
            "my nul.mp4",
            "IMG_0001.mp4",
            "",
            ".mp4",
        ] {
            assert!(!is_device(name), "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_device_is_never_taken_for_a_video() {
        for video in ["NUL", r"C:\films\com1.mp4", "con", "/films/LPT1.mov"] {
            assert_eq!(looked_at(video, r"C:\work\p.json"), None, "{video}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_project_cannot_send_windows_to_another_machine() {
        let project = r"C:\work\p.json";
        for video in [
            r"\\far.example\share\a.mp4",
            r"//far.example/share/a.mp4",
            r"\/far.example/share\a.mp4",
            r"\\?\UNC\far.example\share\a.mp4",
            r"\\.\UNC\far.example\share\a.mp4",
            r"\??\UNC\far.example\share\a.mp4",
            r"\\?\C:\//far.example/share/a.mp4",
            r"\\?\C:\films\a.mp4",
            r"\\?\GLOBALROOT\Device\Mup\far.example\share\a.mp4",
            r"\films\a.mp4",
            r"C:films\a.mp4",
            r"films\a.mp4",
            r"/films/a.mp4",
            r"C:\films\a.mp4",
            r"Z:\class\a.mp4",
            "C:/films/a.mp4",
        ] {
            let beside = Some(PathBuf::from(r"C:\work\a.mp4"));
            assert_eq!(looked_at(video, project), beside, "{video}");
        }
        for video in [
            r"C:\films\x:a.mp4",
            r"\\far.example\share",
            "a.mp4:",
            r"C:\",
            "C:",
            "C:a.mp4",
            "..",
            "",
        ] {
            if let Some(place) = looked_at(video, project) {
                assert!(place.starts_with(r"C:\work"), "{video} gives {place:?}");
                assert!(
                    !place.to_string_lossy()[2..].contains(':'),
                    "{video} gives {place:?}"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_video_is_only_looked_for_beside_the_project() {
        for video in [
            "a.mp4",
            "../a.mp4",
            "/films/a.mp4",
            // Looking here can make a computer mount a folder from another one.
            "/net/far.example/a.mp4",
            r"C:\films\a.mp4",
            r"\\far.example\share\a.mp4",
        ] {
            let beside = Some(PathBuf::from("/work/a.mp4"));
            assert_eq!(looked_at(video, "/work/p.json"), beside, "{video}");
        }
        for video in ["", ".", "..", "/", "/films/..", "films/"] {
            assert_eq!(looked_at(video, "/work/p.json"), None, "{video}");
        }
    }
}
