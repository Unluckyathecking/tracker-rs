//! One file that holds a project and its video: writes it, and opens those that come
//! from other people.

use super::open::{Found, Opener, Opening};
use super::saving::{LastSeen, not_written};
use super::tell::{Message, Teller, Wake};
use super::unpacked::{self, Place};
use crate::model::{News, NoVideo, Version};
use std::cell::Cell;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use tracker_core::project::{Bundle, BundleError, Project, ProjectError, is_bundle, save_bundle};
use tracker_core::video::Stop;

/// Room to leave on a disk, as a full one makes trouble for every program.
const SPARE: u64 = 100_000_000;

/// Whether a project file has its video in it.
pub fn is_together(file: &Path) -> bool {
    is_bundle(file).unwrap_or(false)
}

/// The project in a file of either kind.
pub fn project_in(file: &Path) -> Result<Project, ProjectError> {
    if !is_bundle(file)? {
        return Project::open(file);
    }
    match Bundle::open(file) {
        Ok(bundle) => Ok(bundle.project().clone()),
        Err(BundleError::Project(why)) => Err(why),
        Err(BundleError::Io(why)) => Err(why.into()),
        Err(why) => Err(ProjectError::Damaged(why.to_string())),
    }
}

/// Whether the video has to be saved with the project. One that was unpacked is
/// nowhere else, and a file that holds a video is never replaced by one without.
pub fn goes_along(video: &Path, is_unpacked: bool, to: &Path) -> bool {
    (is_unpacked && video.is_file()) || is_together(to)
}

/// Copies videos into files, on the thread that writes them.
#[derive(Clone)]
pub struct Copier {
    out: Sender<Message>,
    wake: Wake,
    /// Give up on the one being copied.
    stop: Arc<AtomicBool>,
    /// Copy no more, as the program is ending.
    stop_all: Arc<AtomicBool>,
}

impl Copier {
    pub fn new(out: Sender<Message>, wake: Wake) -> Self {
        Self {
            out,
            wake,
            stop: Arc::default(),
            stop_all: Arc::default(),
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn stop_all(&self) {
        self.stop_all.store(true, Ordering::SeqCst);
    }

    pub fn share(&self, project: &Project, video: &Path, to: PathBuf, seen: &LastSeen) -> News {
        match self.copy(project, video, &to, &|| true) {
            Ok(()) => {
                // The user may have chosen the project's own file.
                seen.set(to.clone(), project.clone());
                let size = fs::metadata(&to).map_or(0, |found| found.len());
                News::Shared { to, size }
            }
            Err(news) => news,
        }
    }

    /// Save as an ordinary project is saved, with the same care for what something
    /// else has saved there.
    pub fn save(
        &self,
        project: &Project,
        video: &Path,
        to: PathBuf,
        version: Version,
        replace: bool,
        seen: &LastSeen,
    ) -> News {
        if !replace && let Err(news) = seen.check(&to, version) {
            return news;
        }
        // Copying takes long enough for something else to save there meanwhile.
        let has_changed = Cell::new(false);
        let may_replace = || {
            has_changed.set(!replace && matches!(seen.is_unchanged(&to), Ok(false)));
            !has_changed.get()
        };
        match self.copy(project, video, &to, &may_replace) {
            Ok(()) => {
                seen.set(to.clone(), project.clone());
                News::Saved { to, version }
            }
            Err(_) if has_changed.get() => News::ChangedElsewhere { to, version },
            Err(news) => news,
        }
    }

    /// `may_replace` is asked once everything has been written.
    fn copy(
        &self,
        project: &Project,
        video: &Path,
        to: &Path,
        may_replace: &dyn Fn() -> bool,
    ) -> Result<(), News> {
        self.stop.store(false, Ordering::SeqCst);
        // Without a video this ends below, with the reason.
        let size = fs::metadata(video).map_or(0, |found| found.len());
        // The old file stays until the new one is whole.
        check_room(size, fs4::available_space(to.with_file_name("."))).map_err(News::Failed)?;
        let percent = Percent::new(size);
        let copied = save_bundle(project, video, to, &|done| {
            percent.tell(done, |percent| {
                // The window may have closed.
                let _ = self.out.send(Message::always(News::Copying(percent)));
                (self.wake)();
            });
            let goes_on = [&self.stop, &self.stop_all]
                .iter()
                .all(|stop| !stop.load(Ordering::SeqCst));
            goes_on && (done < size || may_replace())
        });
        copied.map_err(|why| failed(why, to))
    }
}

fn failed(why: BundleError, to: &Path) -> News {
    match why {
        BundleError::Stopped => News::CopyStopped(to.to_owned()),
        BundleError::Io(why) => not_written(&why),
        why @ BundleError::NoVideo(_) => News::Failed(format!(
            "{why} To keep your work, save the project under a new name."
        )),
        why => News::Failed(why.to_string()),
    }
}

/// `free` is what the disk says, and some do not know.
fn check_room(size: u64, free: io::Result<u64>) -> Result<(), String> {
    let missing = size
        .saturating_add(SPARE)
        .saturating_sub(free.unwrap_or(u64::MAX));
    if missing == 0 {
        return Ok(());
    }
    let missing = missing.div_ceil(1_000_000);
    Err(format!(
        "The disk is too full. Make {missing} MB of room on it, then try again."
    ))
}

/// Tells how far a copy is, but not the same thing twice.
struct Percent {
    size: u64,
    told: Cell<Option<u8>>,
}

impl Percent {
    fn new(size: u64) -> Self {
        let told = Cell::new(None);
        Self { size, told }
    }

    fn tell(&self, done: u64, tell: impl FnOnce(u8)) {
        let percent = (done.saturating_mul(100) / self.size.max(1)).min(100) as u8;
        if self.told.replace(Some(percent)) != Some(percent) {
            tell(percent);
        }
    }
}

impl Opener {
    /// Open a project with the video that is in the same file. The video is put where
    /// this program chooses, whatever the file says.
    pub(super) fn together(&self, file: PathBuf, stop: &Stop, tell: &Teller) -> Opening {
        let all = unpacked::folder().map_err(no_place);
        let unpacked = all.and_then(|all| unpack(&file, &all, tell));
        let (place, project) = unpacked.map_err(News::NotOpened)?;
        let name = project.clip.name.clone();
        let waiting = NoVideo {
            project,
            file,
            why: None,
        };
        let found = self.join(waiting, &video_in(&place), stop);
        let Found {
            video,
            mut opened,
            in_file,
            ..
        } = found.map_err(|news| match news {
            // There is no other video to look for.
            News::VideoMissing(waiting) => News::NotOpened(waiting.why.unwrap_or_default()),
            news => news,
        })?;
        opened.clip.name.clone_from(&name);
        opened.project.clip.name = name;
        Ok(Found {
            video,
            opened,
            in_file,
            place: Some(Arc::new(place)),
        })
    }
}

fn video_in(place: &Place) -> PathBuf {
    place.folder().join("video")
}

fn no_place(why: io::Error) -> String {
    format!("There is no place to put the video in this file. ({why})")
}

/// Put the video in a new folder within `all`. It goes if this does not end well.
fn unpack(file: &Path, all: &Path, tell: &Teller) -> Result<(Place, Project), String> {
    let refused = |why: BundleError| why.to_string();
    let mut bundle = Bundle::open(file).map_err(refused)?;
    let size = bundle.video_size().map_err(refused)?;
    let place = Place::new(all).map_err(no_place)?;
    check_room(size, fs4::available_space(place.folder()))?;
    let to = File::options()
        .write(true)
        .create_new(true)
        .open(video_in(&place))
        .map_err(no_place)?;
    let percent = Percent::new(size);
    let copied = bundle.copy_video(to, &|done| {
        percent.tell(done, |percent| {
            tell.tell(News::Unpacking(percent));
        });
        tell.is_current()
    });
    copied.map_err(refused)?;
    Ok((place, bundle.project().clone()))
}

#[cfg(test)]
mod tests {
    use super::super::tell::Turn;
    use super::*;
    use crate::model::testing::project;
    use std::sync::OnceLock;
    use std::sync::mpsc::{Receiver, channel};
    use tempfile::TempDir;

    const VERSION: Version = Version {
        clip: 1,
        revision: 1,
    };

    /// A folder with a video of some size, and a copier that does something whenever
    /// it tells how far it is.
    struct Bench {
        copier: Copier,
        folder: TempDir,
        _told: Receiver<Message>,
    }

    fn bench(act: impl Fn(&Copier, &Path) + Send + Sync + 'static) -> Bench {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("video"), vec![7; 2 << 20]).unwrap();
        let itself = Arc::new(OnceLock::<Copier>::new());
        let (out, told) = channel();
        let (known, path) = (itself.clone(), folder.path().to_owned());
        let wake: Wake = Arc::new(move || act(known.get().unwrap(), &path));
        let copier = Copier::new(out, wake);
        assert!(itself.set(copier.clone()).is_ok());
        Bench {
            copier,
            folder,
            _told: told,
        }
    }

    impl Bench {
        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn share(&self) -> News {
            let (video, to) = (self.path("video"), self.path("x.motion"));
            self.copier
                .share(&project(), &video, to, &LastSeen::default())
        }

        fn count(&self) -> usize {
            fs::read_dir(self.folder.path()).unwrap().count()
        }
    }

    #[test]
    fn a_copy_that_is_stopped_leaves_nothing_and_the_next_one_is_made() {
        let once = AtomicBool::new(true);
        let bench = bench(move |copier, _| {
            if once.swap(false, Ordering::SeqCst) {
                copier.stop();
            }
        });
        assert!(matches!(bench.share(), News::CopyStopped(_)));
        assert_eq!(bench.count(), 1);
        assert!(matches!(bench.share(), News::Shared { size, .. } if size > 2 << 20));
        assert!(is_together(&bench.path("x.motion")));
        // Once the program ends there is no next one.
        bench.copier.stop_all();
        for _ in 0..2 {
            assert!(matches!(bench.share(), News::CopyStopped(_)));
        }
        assert_eq!(bench.count(), 2);
    }

    #[test]
    fn a_video_given_up_on_while_it_is_unpacked_leaves_nothing() {
        let bench = bench(|_, _| {});
        bench.share();
        let (file, all) = (bench.path("x.motion"), bench.path("opened"));
        let count = || fs::read_dir(&all).unwrap().count();
        let (out, _told) = channel();
        let turn = Turn::default();
        let (later, found) = (turn.clone(), all.clone());
        // Give up at the first sign of how far it is, when the folder is there.
        let give_up: Wake = Arc::new(move || {
            assert_eq!(fs::read_dir(&found).unwrap().count(), 2);
            later.next();
        });
        let tell = Teller::new(turn.next(), out.clone(), give_up);
        let why = unpack(&file, &all, &tell).unwrap_err();
        assert!(why.contains("stopped"), "{why}");
        assert_eq!(count(), 0);

        let tell = Teller::new(turn.next(), out, Arc::new(|| {}));
        let (place, _) = unpack(&file, &all, &tell).unwrap();
        assert!(fs::read(video_in(&place)).unwrap() == [7; 2 << 20]);
        drop(place);
        assert_eq!(count(), 0);
    }

    #[test]
    fn what_something_else_saves_during_a_copy_is_kept() {
        let mut theirs = project();
        theirs.filmed_at = Some(240.0);
        let saved = theirs.clone();
        let bench = bench(move |_, folder| saved.save(&folder.join("x.motion")).unwrap());
        let (video, to) = (bench.path("video"), bench.path("x.motion"));
        let seen = LastSeen::default();
        let save = |replace| {
            fs::remove_file(&to).ok();
            bench
                .copier
                .save(&project(), &video, to.clone(), VERSION, replace, &seen)
        };
        let news = save(false);
        assert!(matches!(news, News::ChangedElsewhere { .. }), "{news:?}");
        assert_eq!(Project::open(&to).unwrap(), theirs);
        assert!(matches!(save(true), News::Saved { .. }));
        assert_eq!(project_in(&to).unwrap(), project());
    }

    #[test]
    fn a_video_that_was_unpacked_or_is_there_already_is_saved_too() {
        let bench = bench(|_, _| {});
        let (video, new) = (bench.path("video"), bench.path("new.motion"));
        assert!(goes_along(&video, true, &new));
        assert!(!goes_along(&video, false, &new));
        // Without it, the project can still be saved somewhere else.
        assert!(!goes_along(&bench.path("gone"), true, &new));
        bench.share();
        for is_unpacked in [true, false] {
            assert!(goes_along(&video, is_unpacked, &bench.path("x.motion")));
        }
        let to = bench.path("x.motion");
        fs::remove_file(&video).unwrap();
        let news = bench
            .copier
            .save(&project(), &video, to, VERSION, true, &LastSeen::default());
        assert!(
            matches!(&news, News::Failed(why) if why.contains("new name")),
            "{news:?}"
        );
        assert!(is_together(&bench.path("x.motion")));
    }

    #[test]
    fn a_disk_without_room_is_refused_and_one_that_cannot_tell_is_not() {
        let why = check_room(50_000_000, Ok(30_000_000)).unwrap_err();
        assert!(why.contains("120 MB"), "{why}");
        assert!(check_room(u64::MAX, Ok(5)).is_err());
        assert!(check_room(50_000_000, Ok(150_000_000)).is_ok());
        assert!(check_room(50_000_000, Err(io::ErrorKind::Unsupported.into())).is_ok());
    }

    #[test]
    fn progress_is_told_once_for_every_step() {
        let told = Cell::new(0);
        for size in [0, 1000] {
            told.set(0);
            let percent = Percent::new(size);
            for done in 0..=1000 {
                percent.tell(done, |_| told.set(told.get() + 1));
            }
            assert!((1..=101).contains(&told.get()), "{}", told.get());
        }
        assert_eq!(told.get(), 101);
    }
}
