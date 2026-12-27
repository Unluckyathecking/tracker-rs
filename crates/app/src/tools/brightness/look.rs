//! Reads lines away from the thread that draws, as a long one with many fringes takes a while.

use super::fringes::{Ask, Seen, Which};
use crate::model::Session;
use eframe::egui::Context;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use tracker_core::image::Yuv;
use tracker_core::notation;

const FAILED: &str = "The line could not be read: something went wrong inside the program.";

#[derive(Default)]
pub struct Looker {
    going: Option<(Which, Receiver<Result<Seen, String>>)>,
    seen: Option<(Which, Result<Seen, String>)>,
}

impl Looker {
    /// Take in what has come, and see to it that this is read next. Only one line is read at
    /// a time, and those that were passed over meanwhile never are.
    pub fn want(&mut self, ctx: &Context, session: &Session, which: Which, image: Arc<Yuv>) {
        if let Some((_, answer)) = &self.going {
            let seen = match answer.try_recv() {
                // It asks for another look at the window when it is done.
                Err(TryRecvError::Empty) => return,
                Ok(seen) => seen,
                Err(TryRecvError::Disconnected) => Err(FAILED.into()),
            };
            self.seen = self.going.take().map(|(which, _)| (which, seen));
        }
        if self.seen.as_ref().is_some_and(|(seen, _)| *seen == which) {
            return;
        }
        let (out, answer) = channel();
        let (ask, ctx) = (Ask::new(session, which), ctx.clone());
        let notation = notation::now();
        // If it does not start, the other end hears that nothing will come.
        let _ = thread::Builder::new().spawn(move || {
            notation::set(notation);
            // However it ends, the window looks again.
            let _again = Again(ctx);
            // Dropped before that, so that the window finds the answer or that none comes.
            let out = out;
            let _ = out.send(ask.look(&image));
        });
        self.going = Some((which, answer));
    }

    /// The frame on show has no picture. What was seen in another is not about it.
    pub fn forget(&mut self) {
        self.going = None;
        self.seen = None;
    }

    /// The last look at this line, even if a newer one is still going.
    pub fn of(&self, line: u32) -> Option<&(Which, Result<Seen, String>)> {
        self.seen
            .as_ref()
            .filter(|(which, _)| which.line.number == line)
    }
}

struct Again(Context);

impl Drop for Again {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}
