//! Saving the open clip, its table and its graph, and what may not have been saved.

use super::{Desk, Job, LATER, Request, Saving, TOO_LATE, Version, name};
use crate::model::{Placed, TableToSave};
use std::path::PathBuf;
use tracker_core::export::{FORMATS, Format, PICTURES, Picture, PictureFormat};
use tracker_core::project::Project;

impl Desk {
    /// The work that would be lost now, and which state of it this is. Going back during
    /// a save to what was saved before counts, as the file is about to hold the other.
    pub fn unsaved_work(&self) -> Option<(Version, &Project)> {
        let session = self.open.as_ref()?;
        let version = session.version(self.opened);
        let last = self.last_save.as_ref().filter(|_| self.is_saving_work());
        let is_replaced = last.is_some_and(|save| save.version != version);
        (session.is_unsaved() || is_replaced).then(|| (version, session.project()))
    }

    /// Whether work is on its way to a file, and not only a table.
    pub fn is_saving_work(&self) -> bool {
        let last = self.last_save.as_ref();
        !self.writing.is_empty() && last.is_some_and(|save| save.failed.is_none())
    }

    /// What was to be saved before its clip was left, and may not have been.
    pub fn unsure(&self) -> impl Iterator<Item = (Version, &Project)> {
        self.unsure
            .iter()
            .map(|save| (save.version, &*save.project))
    }

    pub(super) fn has_unsaved_work(&self) -> bool {
        self.unsaved_work().is_some()
    }

    /// Whether the work is on its way to its file just as it is now.
    pub(super) fn is_being_saved(&self) -> bool {
        let now = self.open.as_ref().map(|s| s.version(self.opened));
        let last = self.last_save.as_ref().filter(|save| save.failed.is_none());
        !self.writing.is_empty() && now.is_some() && now == last.map(|save| save.version)
    }

    /// Save where it was saved before, or ask where. Not while another clip is being
    /// opened, as answers about this one would come too late.
    pub fn save(&mut self) {
        if self.busy.is_none() {
            self.save_now();
        }
    }

    pub(super) fn save_now(&mut self) {
        match self.open.as_ref().map(|s| s.file.clone()) {
            Some(Some(file)) => self.start_saving(file, false),
            Some(None) => self.ask_where(Request::AskWhereToSave),
            None => {}
        }
    }

    /// Save where the user chose, and has agreed to replace what is there.
    pub fn save_to(&mut self, to: PathBuf) {
        self.start_saving(to, true);
    }

    /// Keep what something else saved, and save this beside it.
    pub fn save_copy(&mut self) {
        if self.changed.take().is_some() {
            self.ask_where(Request::AskWhereToSaveCopy);
        }
    }

    fn ask_where(&mut self, request: Request) {
        self.asks_where = true;
        self.request(request);
    }

    pub fn replace_changed(&mut self) {
        if let Some(to) = self.changed.take() {
            self.start_saving(to, true);
        }
    }

    fn start_saving(&mut self, to: PathBuf, replace: bool) {
        self.asks_where = false;
        self.refused = None;
        if let Some(session) = &self.open {
            let version = session.version(self.opened);
            let project = Box::new(session.project().clone());
            self.jobs.push(Job::Save {
                project: project.clone(),
                to,
                version,
                replace,
            });
            self.last_save = Some(Saving {
                version,
                project,
                failed: None,
            });
            self.writing.push_back(Some(version));
        }
    }

    /// Save the table as the format that the name ends with, or else as the usual one.
    pub fn save_table_to(&mut self, to: PathBuf) {
        if let Some(session) = &self.open {
            let format = Format::of(&to).unwrap_or(&FORMATS[0]);
            let table = Box::new(session.table_for_file(format));
            self.jobs.push(Job::SaveTable { table, to });
            self.writing.push_back(None);
        }
    }

    /// Ask where to save this picture of the graph.
    pub fn ask_where_to_put(&mut self, picture: Picture, format: &'static PictureFormat) {
        self.asked_for += 1;
        let number = self.asked_for;
        self.pictures.push((number, Box::new(picture)));
        self.request(Request::AskWhereToPutPicture(format, number));
    }

    /// Save the picture with this number as the format that the name ends with, or else as
    /// the usual one.
    pub fn save_picture_to(&mut self, number: u64, to: PathBuf) {
        let place = self.pictures.iter().position(|(n, _)| *n == number);
        let picture = place.map(|place| self.pictures.swap_remove(place).1);
        self.forget_pictures();
        if let Some(picture) = picture {
            let format = PictureFormat::of(&to).unwrap_or(&PICTURES[0]);
            self.jobs.push(Job::SavePicture {
                picture,
                format,
                to,
            });
            self.writing.push_back(None);
        }
    }

    /// Ask where to save a table that a tool made.
    pub(super) fn ask_where_to_put_table(&mut self, what: &'static str, table: Box<TableToSave>) {
        self.asked_for += 1;
        let (number, format) = (self.asked_for, table.format);
        self.tool_tables.push((number, table));
        self.request(Request::AskWhereToPutToolTable(format, what, number));
    }

    /// Save the table with this number as the format that the name ends with, or else as the
    /// usual one.
    pub fn save_tool_table_to(&mut self, number: u64, to: PathBuf) {
        let place = self.tool_tables.iter().position(|(n, _)| *n == number);
        let table = place.map(|place| self.tool_tables.swap_remove(place).1);
        self.forget_pictures();
        if let Some(mut table) = table {
            table.format = Format::of(&to).unwrap_or(&FORMATS[0]);
            self.jobs.push(Job::SaveTable { table, to });
            self.writing.push_back(None);
        }
    }

    /// There is one dialog at a time. Once it is answered, only those still to be asked
    /// about can get a name.
    fn forget_pictures(&mut self) {
        let requests = &self.requests;
        let is_to_ask = |number| {
            let is_it = |request: &Request| {
                matches!(request, Request::AskWhereToPutPicture(_, n)
                    | Request::AskWhereToPutToolTable(_, _, n) if *n == number)
            };
            requests.iter().any(is_it)
        };
        self.pictures.retain(|(number, _)| is_to_ask(*number));
        self.tool_tables.retain(|(number, _)| is_to_ask(*number));
    }

    /// Nothing was written, and this is why. A question about unsaved work stays open.
    pub fn refuse_to_save(&mut self, why: String) {
        if std::mem::take(&mut self.asks_where) && !self.is_being_saved() {
            // The next clip may open before the user has chosen another name.
            self.refused = self.save_of_now(Some(TOO_LATE.into()));
        }
        self.leave_after_saving = false;
        self.problem = Some(why);
    }

    /// A name was chosen for this clip, and another one is open now.
    pub fn refuse_name_for(&mut self, clip: u64) {
        let why = "Not saved: the name was chosen for the clip that was open before.";
        let is_kept = self.unsure.iter().any(|save| save.version.clip == clip);
        let why = if is_kept {
            self.and_later(why)
        } else {
            why.into()
        };
        self.refuse_to_save(why);
    }

    /// The user closed a file dialog without choosing.
    pub fn nothing_chosen(&mut self) {
        self.forget_pictures();
        if self.has_to_ask_where() {
            return;
        }
        self.asks_where = false;
        self.stay();
    }

    /// The open clip goes, and perhaps before its last save is done.
    pub(super) fn let_go(&mut self) {
        let saves = [self.last_save.take(), self.refused.take()];
        for save in saves.into_iter().flatten() {
            if let Some(why) = &save.failed {
                self.problem = Some(self.and_later(why));
            }
            self.unsure.push(save);
        }
    }

    /// The open clip goes before the user has said where to save it. Whatever was
    /// answered before that, the last answer was to save.
    pub(super) fn let_go_unnamed(&mut self) {
        if std::mem::take(&mut self.asks_where) {
            self.unsure.extend(self.save_of_now(None));
        }
    }

    /// A save of the unsaved work, although it is on its way to no file.
    fn save_of_now(&self, failed: Option<String>) -> Option<Saving> {
        let (version, project) = self.unsaved_work()?;
        Some(Saving {
            version,
            project: Box::new(project.clone()),
            failed,
        })
    }

    /// A save did not work. Gives what to tell the user.
    pub(super) fn failed(&mut self, version: Option<Version>, why: String) -> String {
        if let Some(save) = &mut self.last_save
            && Some(save.version) == version
        {
            save.failed = Some(why.clone());
        }
        if self.unsure.iter().any(|save| Some(save.version) == version) {
            return self.and_later(&why);
        }
        why
    }

    pub(super) fn and_later(&self, why: &str) -> String {
        if self.keeps_copies {
            format!("{why} {LATER}")
        } else {
            why.to_owned()
        }
    }

    pub(super) fn saved(&mut self, file: PathBuf, version: Version, video: Option<Placed>) {
        let saved = name(&file);
        self.notice = Some(format!("Saved {saved}"));
        self.last_save.take_if(|save| save.version == version);
        self.unsure.retain(|save| save.version != version);
        // Another clip may have been opened since.
        if version.clip == self.opened {
            self.with_session(|s| s.was_saved(file, version));
            if let Some(video) = &video {
                // A save on its way holds the change since then, and names the video itself.
                let is_last = self.last_save.is_none();
                self.with_session(|s| s.video_is_called(&video.name, is_last));
            }
        }
        if video.is_some_and(|video| !video.is_there) {
            // To be read before the window closes.
            self.leaving = None;
            self.leave_after_saving = false;
            self.problem = Some(format!(
                "Saved {saved}, but not its video, which this computer has cleared away. Keep the \
                 project that it came from. The video is still in there, so choose that project \
                 when {saved} asks for its video."
            ));
        }
        self.go_on_leaving();
    }
}
