//! Keeps a copy of unsaved work, in case the program stops without warning.
//!
//! The copy follows from what is unsaved now, and not from what led to that. So
//! nothing that saves, undoes or opens has to think of it.

use super::keeping::{Order, Told, keep};
use super::tell::Wake;
use super::{BROKEN, NO_ROOM, Start, guarded, start_thread};
use crate::NAME;
use crate::model::{Desk, Version};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// How long to wait for the last copy when the window closes.
const PATIENCE: Duration = Duration::from_secs(5);

pub struct Keeper {
    orders: Option<Sender<Order>>,
    told: Receiver<Told>,
    /// Closes when the thread has done everything.
    done: Receiver<()>,
    /// The unsaved work that was last handed over.
    last: Option<Version>,
    /// What was handed over because nobody knew whether it was saved.
    unsure: Vec<Version>,
    /// Whether the last copy could be written, as far as is known.
    is_keeping: bool,
    /// What the user has still to be told.
    problem: Option<String>,
}

/// Where the copies go: in the user's own data on this computer.
pub fn folder() -> Option<PathBuf> {
    folder_from(|name| std::env::var_os(name))
}

fn folder_from(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // The systems say to ignore any that does not start at the root.
    let path = |name| {
        variable(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let data = if cfg!(windows) {
        path("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        path("HOME")?.join("Library/Application Support")
    } else {
        path("XDG_STATE_HOME").or_else(|| Some(path("HOME")?.join(".local/state")))?
    };
    Some(data.join(NAME).join("unsaved"))
}

impl Keeper {
    /// Keep copies in `folder`, which is for nothing else, and look for what was
    /// left there.
    pub fn new(folder: Option<PathBuf>, wake: Wake) -> Self {
        Self::starting_with(start_thread, folder, wake)
    }

    fn starting_with(start: Start, folder: Option<PathBuf>, wake: Wake) -> Self {
        let (orders, taken) = channel();
        let (tell, told) = channel();
        let (finished, done) = channel::<()>();
        let mut keeper = Self {
            orders: None,
            told,
            done,
            last: None,
            unsure: Vec::new(),
            is_keeping: false,
            problem: None,
        };
        let Some(folder) = folder else {
            keeper.problem = Some(not_kept("This computer has no folder for it."));
            return keeper;
        };
        let started = start(Box::new(move || {
            let _finished = finished;
            guarded(|| {
                keep(&folder, &taken, &|told| {
                    // The window may have closed.
                    let _ = tell.send(told);
                    wake();
                })
            });
        }));
        match started {
            Ok(()) => {
                keeper.orders = Some(orders);
                keeper.is_keeping = true;
            }
            Err(_) => keeper.problem = Some(not_kept(NO_ROOM)),
        }
        keeper
    }

    /// Hand over what is unsaved now, and tell the window what there is to tell. To
    /// be called whenever something may have changed.
    pub fn follow(&mut self, desk: &mut Desk) {
        // First, as another clip has taken the place of theirs.
        for (version, project) in desk.unsure() {
            if !self.unsure.contains(&version) {
                self.unsure.push(version);
                self.send(Order::LetGo(version, Box::new(project.clone())));
            }
        }
        for decision in desk.take_decisions() {
            self.send(Order::Decided(decision));
        }
        let unsaved = desk.unsaved_work();
        let version = unsaved.map(|(version, _)| version);
        if version != self.last {
            self.last = version;
            let order = match unsaved {
                Some((_, project)) => Order::Keep(Box::new(project.clone())),
                None => Order::Clear,
            };
            self.send(order);
        }
        let is_unsure = |version: &Version| desk.unsure().any(|(one, _)| one == *version);
        let gone: Vec<_> = self.unsure.extract_if(.., |one| !is_unsure(one)).collect();
        for version in gone {
            self.send(Order::Saved(version));
        }
        while let Ok(told) = self.told.try_recv() {
            match told {
                Told::LeftBehind(found) => desk.offer(found),
                Told::OutOfReach(why) => self.problem = Some(why),
                Told::NotKept(why) => {
                    self.is_keeping = false;
                    self.problem = Some(not_kept(&why));
                }
                Told::Kept => self.is_keeping = true,
            }
        }
        desk.keeps_copies = self.is_keeping;
        // Not over another problem, nor in the middle of a question.
        if desk.problem.is_none() && desk.leaving().is_none() {
            desk.problem = self.problem.take();
        }
    }

    fn send(&mut self, order: Order) {
        let lost = self
            .orders
            .as_ref()
            .is_some_and(|to| to.send(order).is_err());
        if lost {
            self.orders = None;
            self.is_keeping = false;
            self.problem = Some(not_kept(BROKEN));
        }
    }
}

impl Drop for Keeper {
    /// Finish writing. What is still unsaved stays, as this also happens when the
    /// program fails.
    fn drop(&mut self) {
        self.orders = None;
        let _ = self.done.recv_timeout(PATIENCE);
    }
}

fn not_kept(why: &str) -> String {
    format!("No copy of unsaved work is being kept, so save often. {why}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};
    use std::sync::Arc;

    #[test]
    fn copies_go_in_the_users_own_data() {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        let home = PathBuf::from(root).join("home");
        let only = |name: &'static str, value: PathBuf| {
            move |asked: &str| (asked == name).then(|| value.clone().into_os_string())
        };
        let (name, inside) = if cfg!(windows) {
            ("LOCALAPPDATA", home.clone())
        } else if cfg!(target_os = "macos") {
            ("HOME", home.join("Library/Application Support"))
        } else {
            ("HOME", home.join(".local/state"))
        };
        let expected = inside.join(NAME).join("unsaved");
        assert_eq!(folder_from(only(name, home)), Some(expected));
        assert_eq!(folder_from(only(name, "home".into())), None);
        assert_eq!(folder_from(|_| None), None);
    }

    #[test]
    fn the_user_is_told_once_if_nothing_can_be_kept() {
        let wake: Wake = Arc::new(|| {});
        let nowhere = Keeper::new(None, wake.clone());
        let full: Start = |_| Err(Error::from(ErrorKind::WouldBlock));
        let no_thread = Keeper::starting_with(full, Some("unused".into()), wake);
        for mut keeper in [nowhere, no_thread] {
            let mut desk = Desk::default();
            keeper.follow(&mut desk);
            let problem = desk.problem.take().expect("it is told");
            assert!(problem.contains("save often"), "{problem}");
            assert!(!desk.keeps_copies);
            keeper.follow(&mut desk);
            assert_eq!(desk.problem, None);
        }
    }
}
