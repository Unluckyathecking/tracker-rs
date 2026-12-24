//! How threads tell the window what came of their work, and how news that nobody
//! waits for any more is dropped.

use crate::model::{News, Opened, Picture};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use tracker_core::video::Video;

/// Tells the window that there is news.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Pictures of followed frames that may wait for the window. Following can be much
/// faster than drawing, and each takes megabytes.
const MOST_WAITING: usize = 8;

/// What one kind of work is now for. Work for anything earlier is out of date.
#[derive(Clone, Debug, Default)]
pub struct Turn(Arc<AtomicU64>);

/// A piece of work's own place among the turns.
#[derive(Clone, Debug)]
pub struct Ticket {
    turn: Turn,
    number: u64,
}

impl Turn {
    /// Make earlier work out of date.
    pub fn next(&self) -> Ticket {
        let number = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        Ticket {
            turn: self.clone(),
            number,
        }
    }
}

impl Ticket {
    pub fn is_current(&self) -> bool {
        self.turn.0.load(Ordering::SeqCst) == self.number
    }
}

pub struct Message {
    /// It counts only while this is current. Without one it always counts.
    pub ticket: Option<Ticket>,
    pub what: What,
    /// Counts a picture as waiting until the message is gone, read or not.
    _waiting: Option<Waiting>,
}

pub enum What {
    News(News),
    /// An opened clip, together with what is needed to read it.
    Opened(Box<(Video, Opened)>),
}

impl Message {
    pub fn always(news: News) -> Self {
        Self {
            ticket: None,
            what: What::News(news),
            _waiting: None,
        }
    }
}

struct Waiting(Arc<AtomicUsize>);

impl Waiting {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A way for a thread to tell its news.
#[derive(Clone)]
pub struct Teller {
    ticket: Ticket,
    out: Sender<Message>,
    wake: Wake,
    waiting: Arc<AtomicUsize>,
}

impl Teller {
    pub fn new(ticket: Ticket, out: Sender<Message>, wake: Wake) -> Self {
        Self {
            ticket,
            out,
            wake,
            waiting: Arc::default(),
        }
    }

    pub fn is_current(&self) -> bool {
        self.ticket.is_current()
    }

    /// `false` once nobody wants to know, so that the work can stop.
    pub fn tell(&self, news: News) -> bool {
        self.send(What::News(news), None)
    }

    pub fn opened(&self, video: Video, opened: Opened) -> bool {
        self.send(What::Opened(Box::new((video, opened))), None)
    }

    /// Pass on the picture of a followed frame, unless the window is behind. It can
    /// ask for the picture later.
    pub fn picture_if_wanted(&self, picture: Picture) {
        if self.waiting.load(Ordering::SeqCst) < MOST_WAITING {
            let waiting = Waiting::new(&self.waiting);
            self.send(What::News(News::Picture(picture)), Some(waiting));
        }
    }

    fn send(&self, what: What, waiting: Option<Waiting>) -> bool {
        let message = Message {
            ticket: Some(self.ticket.clone()),
            what,
            _waiting: waiting,
        };
        let sent = self.is_current() && self.out.send(message).is_ok();
        if sent {
            (self.wake)();
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use tracker_core::image::Yuv;

    fn picture(frame: usize) -> Picture {
        let image = Yuv::new(2, 2, vec![0; 6]).unwrap();
        Picture { frame, image }
    }

    #[test]
    fn pictures_wait_for_the_window_only_up_to_a_limit() {
        let (out, inbox) = channel();
        let teller = Teller::new(Turn::default().next(), out, Arc::new(|| {}));
        for round in 0..3 {
            for frame in 0..100 {
                teller.picture_if_wanted(picture(frame));
            }
            // Taken out, whether or not anybody looks at them.
            assert_eq!(inbox.try_iter().count(), MOST_WAITING, "{round}");
        }
    }

    #[test]
    fn work_that_is_out_of_date_is_told_to_stop() {
        let (out, inbox) = channel();
        let turn = Turn::default();
        let teller = Teller::new(turn.next(), out, Arc::new(|| {}));
        assert!(teller.tell(News::FollowingEnded));
        turn.next();
        assert!(!teller.tell(News::FollowingEnded));
        assert_eq!(inbox.try_iter().count(), 1);
    }
}
