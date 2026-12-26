//! The thread that writes copies of unsaved work. It is not the one that saves
//! files, as a slow drive can hold that one up for long.

use crate::model::{Decision, LeftBehind, Unreadable, Version};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use tracker_core::project::{Project, ProjectError, Recoverable, WorkingCopy, recoverable};

/// Following changes the work many times a second, and each copy waits for the disk.
/// So at most this much is lost.
const PAUSE: Duration = Duration::from_secs(1);

pub enum Order {
    /// This is unsaved now.
    Keep(Box<Project>),
    /// Nothing is unsaved now.
    Clear,
    /// The clip has been left while this was being saved.
    LetGo(Version, Box<Project>),
    /// And that worked.
    Saved(Version),
    Decided(Decision),
}

pub enum Told {
    LeftBehind(Vec<LeftBehind>),
    OutOfReach(String),
    NotKept(String),
    /// It works again.
    Kept,
}

/// Do as ordered until the window closes.
pub fn keep(folder: &Path, orders: &Receiver<Order>, tell: &dyn Fn(Told)) {
    let mut copies = Copies {
        folder,
        tell,
        own: None,
        let_go: Vec::new(),
        left_behind: BTreeMap::new(),
        failed: false,
    };
    copies.look();
    // Only the newest is written.
    let mut waiting: Option<Box<Project>> = None;
    let mut due = Instant::now();
    loop {
        let order = match waiting {
            Some(_) => orders.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => orders.recv().map_err(RecvTimeoutError::from),
        };
        match order {
            Ok(Order::Keep(project)) => waiting = Some(project),
            Ok(Order::Clear) => {
                waiting = None;
                copies.clear();
            }
            Ok(Order::LetGo(version, project)) => {
                waiting = None;
                copies.let_go(version, &project);
            }
            Ok(Order::Saved(version)) => copies.saved(version),
            Ok(Order::Decided(decision)) => {
                if matches!(decision, Decision::Recovered(_)) {
                    // It was of the clip before.
                    waiting = None;
                }
                copies.decided(decision);
            }
            Err(end) => {
                if let Some(project) = waiting.take() {
                    copies.write(&project);
                    due = Instant::now() + PAUSE;
                }
                if end == RecvTimeoutError::Disconnected {
                    return;
                }
            }
        }
    }
}

struct Copies<'a> {
    folder: &'a Path,
    tell: &'a dyn Fn(Told),
    /// The copy of what is open here.
    own: Option<WorkingCopy>,
    /// Copies of what was being saved when its clip was left. They stay unless that
    /// worked.
    let_go: Vec<(Version, WorkingCopy)>,
    /// While they are here, no other window is offered them.
    left_behind: BTreeMap<u64, Recoverable>,
    /// Whether the last copy could not be written. Only a change of that is told.
    failed: bool,
}

impl Copies<'_> {
    /// Look for what crashes left behind.
    fn look(&mut self) {
        let found = match recoverable(self.folder) {
            Ok(found) => found,
            Err(why) => return (self.tell)(out_of_reach(&why)),
        };
        if let Some(why) = found.out_of_reach.first() {
            (self.tell)(out_of_reach(why));
        }
        let offers: Vec<_> = (0..).zip(&found.copies).map(offer).collect();
        self.left_behind = (0..).zip(found.copies).collect();
        if !offers.is_empty() {
            (self.tell)(Told::LeftBehind(offers));
        }
    }

    fn write(&mut self, project: &Project) {
        let result = match &mut self.own {
            Some(own) => own.keep(project),
            None => WorkingCopy::new(self.folder)
                .map_err(ProjectError::from)
                .and_then(|copy| self.own.insert(copy).keep(project)),
        };
        match &result {
            Err(why) if !self.failed => (self.tell)(Told::NotKept(why.to_string())),
            Ok(()) if self.failed => (self.tell)(Told::Kept),
            _ => {}
        }
        self.failed = result.is_err();
    }

    /// A copy that cannot be removed is offered the next time, and does no harm.
    fn clear(&mut self) {
        if let Some(own) = self.own.take() {
            let _ = own.discard();
        }
    }

    fn let_go(&mut self, version: Version, project: &Project) {
        self.write(project);
        if let Some(copy) = self.own.take() {
            self.let_go.push((version, copy));
        }
    }

    fn saved(&mut self, version: Version) {
        for (_, copy) in self.let_go.extract_if(.., |(of, _)| *of == version) {
            let _ = copy.discard();
        }
    }

    fn decided(&mut self, decision: Decision) {
        match decision {
            Decision::Recovered(id) => {
                self.clear();
                // From now on its copy is that of the open clip.
                let one = self.left_behind.remove(&id);
                self.own = one.and_then(|one| Some(one.open().ok()?.1));
                self.left_behind.clear();
            }
            Decision::Discard(id) => {
                if let Some(one) = self.left_behind.remove(&id)
                    && let Err(why) = one.discard()
                {
                    (self.tell)(out_of_reach(&why));
                }
            }
            Decision::Later => self.left_behind.clear(),
        }
    }
}

fn offer((id, found): (u64, &Recoverable)) -> LeftBehind {
    let work = match &found.project {
        Ok(project) => Ok(Box::new(project.clone())),
        Err(why) => Err(Unreadable {
            why: why.to_string(),
            for_good: matches!(why, ProjectError::Damaged(_)),
        }),
    };
    LeftBehind {
        id,
        time: found.time,
        work,
    }
}

fn out_of_reach(why: &std::io::Error) -> Told {
    Told::OutOfReach(format!(
        "Some unsaved work from an earlier time cannot be reached. ({why})"
    ))
}
