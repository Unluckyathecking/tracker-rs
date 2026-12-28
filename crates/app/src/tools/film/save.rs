//! Where the video goes, and writing it so that it is either whole or not there.

use eframe::egui::Context;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;
use tempfile::TempPath;
use tracker_core::film::Film;
use tracker_core::notation;
use tracker_core::project::{flush, has_same};
use tracker_core::video::{Stop, Video};

const ENDING: &str = "mp4";

/// Ask where to save it, in the system's own dialog. What was chosen comes later, or
/// nothing.
#[cfg(not(test))]
pub fn ask(name: &str, ctx: &Context) -> Receiver<Option<PathBuf>> {
    // macOS needs dialogs to be made on this thread, but not waited for.
    let dialog = rfd::AsyncFileDialog::new()
        .set_title("Save the video")
        .add_filter("Video", &[ENDING])
        .set_file_name(name)
        .save_file();
    let (out, answer) = channel();
    let ctx = ctx.clone();
    // If it does not start, the other end hears that nothing will come.
    let _ = thread::Builder::new().spawn(move || {
        let file = waiting::block_on(dialog);
        // Another clip may have been opened meanwhile.
        let _ = out.send(file.map(|file| file.path().to_owned()));
        ctx.request_repaint();
    });
    answer
}

#[cfg(test)]
thread_local! {
    /// What the next dialog is answered with.
    pub static CHOICE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn ask(_name: &str, _ctx: &Context) -> Receiver<Option<PathBuf>> {
    let (out, answer) = channel();
    out.send(CHOICE.take()).unwrap();
    answer
}

/// Where the user wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    path: PathBuf,
    /// There was a file already, and the dialog has asked whether to replace it.
    replace: bool,
}

impl Target {
    /// Some dialogs leave out the ending if the user does. Then they have not asked about
    /// the file that has it.
    pub fn new(chosen: PathBuf) -> Result<Self, String> {
        let ending = chosen.extension();
        if ending.is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING)) {
            let replace = is_there(&chosen);
            let path = chosen;
            return Ok(Self { path, replace });
        }
        let mut name = OsString::from(chosen);
        name.push(".");
        name.push(ENDING);
        let target = Self {
            path: name.into(),
            replace: false,
        };
        match is_there(&target.path) {
            true => Err(target.taken()),
            false => Ok(target),
        }
    }

    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    fn taken(&self) -> String {
        let name = self.name();
        format!("Not saved: there is already a file called {name}. Choose another name.")
    }

    /// Write the video there. Until all of it is written it has another name, and that
    /// file goes away if anything fails. `drawn` counts the pictures. Once nobody wants
    /// it any more it stops, and what it returns means nothing.
    pub fn save(
        &self,
        film: &Film,
        video: &Video,
        is_wanted: &dyn Fn() -> bool,
        drawn: &AtomicUsize,
    ) -> Result<Vec<String>, String> {
        self.check(video, is_wanted)?;
        let failed = |why: io::Error| format!("Not saved: {why}");
        let part = self.part().map_err(failed)?;
        let stop = Stop::default();
        let notes = thread::scope(|scope| {
            let (notation, part, stop) = (notation::now(), &part, &stop);
            let write = move || {
                notation::within(notation, || {
                    film.write(video, part, stop, |n| drawn.store(n, Ordering::Relaxed))
                })
            };
            let writing = thread::Builder::new()
                .spawn_scoped(scope, write)
                .map_err(failed)?;
            while !writing.is_finished() {
                if !is_wanted() {
                    stop.stop();
                }
                thread::sleep(Duration::from_millis(10));
            }
            match writing.join() {
                Ok(written) => written.map_err(|why| format!("Not saved: {why}")),
                Err(_) => Err("Not saved: something went wrong inside the program.".into()),
            }
        })?;
        // So that it is all there even if the power goes.
        let file = OpenOptions::new().write(true).open(&part);
        file.and_then(|file| flush(&file)).map_err(failed)?;
        if !is_wanted() {
            return Err("Stopped.".into());
        }
        // Much may have happened to the folder since the start.
        self.check(video, is_wanted)?;
        self.put(part)?;
        Ok(notes)
    }

    /// Whether it may go there.
    fn check(&self, video: &Video, is_wanted: &dyn Fn() -> bool) -> Result<(), String> {
        let Ok(found) = fs::symlink_metadata(&self.path) else {
            return Ok(());
        };
        let itself =
            "Not saved: that is the clip itself, which is never replaced. Choose another name.";
        // One file can go by several names.
        let real = |path: &Path| path.canonicalize().ok();
        if real(&self.path).is_some_and(|to| real(&video.path) == Some(to)) {
            return Err(itself.into());
        }
        if !self.replace || found.is_dir() {
            return Err(self.taken());
        }
        if found.is_file() && found.permissions().readonly() {
            let name = self.name();
            return Err(format!(
                "Not saved: {name} is marked read-only. Choose another name."
            ));
        }
        // A clip that came inside another file is not where the user has it. A project
        // needs the copy beside it.
        match has_same(&video.path, &self.path, is_wanted) {
            Ok(false) => Ok(()),
            Ok(true) => Err(itself.into()),
            Err(why) => Err(format!("Not saved: {why}")),
        }
    }

    /// An empty file beside it, which is removed when this is dropped.
    fn part(&self) -> io::Result<TempPath> {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        let mut builder = tempfile::Builder::new();
        builder.prefix("tracker-").suffix(".part");
        #[cfg(unix)]
        {
            // As for any new file. The system takes away what the user does not allow.
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o666));
        }
        Ok(builder.tempfile_in(folder)?.into_temp_path())
    }

    /// Give the finished file its name.
    fn put(&self, part: TempPath) -> Result<(), String> {
        let failed = |why: io::Error| format!("Not saved: {why}");
        if self.replace {
            return part.persist(&self.path).map_err(|why| failed(why.error));
        }
        let Err(why) = part.persist_noclobber(&self.path) else {
            return Ok(());
        };
        if why.error.kind() == ErrorKind::AlreadyExists {
            return Err(self.taken());
        }
        // Some drives, such as memory sticks, cannot do that in one go. An empty file can
        // hold the name, as it is only made if there is none.
        match File::create_new(&self.path) {
            Ok(_) => {}
            Err(why) if why.kind() == ErrorKind::AlreadyExists => return Err(self.taken()),
            Err(why) => return Err(failed(why)),
        }
        why.path.persist(&self.path).map_err(|why| {
            // It is still the empty one.
            let _ = fs::remove_file(&self.path);
            failed(why.error)
        })
    }
}

/// A link counts, wherever it leads.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

#[cfg(not(test))]
mod waiting {
    //! Waiting for a dialog, which is all that is needed of an async runtime.

    use std::pin::pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake};
    use std::thread::{self, Thread};

    struct Unpark(Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    pub fn block_on<T>(future: impl Future<Output = T>) -> T {
        let mut future = pin!(future);
        let waker = Arc::new(Unpark(thread::current())).into();
        let mut context = Context::from_waker(&waker);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return value,
                Poll::Pending => thread::park(),
            }
        }
    }
}
