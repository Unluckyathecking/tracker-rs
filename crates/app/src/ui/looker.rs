//! Reads something off a picture away from the thread that draws, as it can take a while.

use eframe::egui::Context;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use tracker_core::notation;

const FAILED: &str = "The line could not be read: something went wrong inside the program.";

/// `K` tells one look from another: two with the same are the same.
pub struct Looker<K, T> {
    going: Option<(K, Receiver<Result<T, String>>)>,
    seen: Option<(K, Result<T, String>)>,
}

impl<K, T> Default for Looker<K, T> {
    fn default() -> Self {
        Self {
            going: None,
            seen: None,
        }
    }
}

impl<K: PartialEq, T: Send + 'static> Looker<K, T> {
    /// Take in what has come, and see to it that this is read next. Only one look is taken at
    /// a time, and those that were passed over meanwhile never are. `look` gives the work.
    pub fn want<W>(&mut self, ctx: &Context, which: K, look: impl FnOnce(&K) -> W)
    where
        W: FnOnce() -> Result<T, String> + Send + 'static,
    {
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
        let (look, ctx) = (look(&which), ctx.clone());
        let notation = notation::now();
        // If it does not start, the other end hears that nothing will come.
        let _ = thread::Builder::new().spawn(move || {
            notation::set(notation);
            // However it ends, the window looks again.
            let _again = Again(ctx);
            // Dropped before that, so that the window finds the answer or that none comes.
            let out = out;
            let _ = out.send(look());
        });
        self.going = Some((which, answer));
    }

    /// The frame on show has no picture. What was seen in another is not about it.
    pub fn forget(&mut self) {
        self.going = None;
        self.seen = None;
    }

    /// The last look, even if a newer one is still going.
    pub fn last(&self) -> Option<&(K, Result<T, String>)> {
        self.seen.as_ref()
    }
}

struct Again(Context);

impl Drop for Again {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}
