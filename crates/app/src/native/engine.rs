//! Runs jobs on threads of their own, because decoding makes them wait.

use super::{follow, open, show};
use crate::model::{Engine, Job, News};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use tracker_core::project::{Project, ProjectError, write_whole};
use tracker_core::video::Video;

/// Tells the window that there is news.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// What one kind of work is now for. Work for anything earlier is out of date.
#[derive(Clone, Default)]
pub struct Turn(Arc<AtomicU64>);

/// A piece of work's own place among the turns.
#[derive(Clone)]
pub struct Ticket {
    turn: Turn,
    number: u64,
}

impl Turn {
    /// Make earlier work out of date.
    fn next(&self) -> Ticket {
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

enum Message {
    /// News that counts only while its work is current.
    News(Ticket, News),
    /// An opened video, to be kept for later jobs.
    Video(Ticket, Box<Video>),
    /// News of a file written, which always counts.
    Always(News),
}

/// A way for a thread to tell its news.
#[derive(Clone)]
pub struct Teller {
    ticket: Ticket,
    out: Sender<Message>,
    wake: Wake,
}

impl Teller {
    /// `false` once nobody wants to know, so that the thread can end.
    pub fn tell(&self, news: News) -> bool {
        self.send(Message::News(self.ticket.clone(), news))
    }

    /// Hand over an opened video. Send this before saying it is open.
    pub fn video(&self, video: Video) -> bool {
        self.send(Message::Video(self.ticket.clone(), Box::new(video)))
    }

    pub fn is_current(&self) -> bool {
        self.ticket.is_current()
    }

    fn send(&self, message: Message) -> bool {
        let sent = self.is_current() && self.out.send(message).is_ok();
        (self.wake)();
        sent
    }
}

pub struct Native {
    out: Sender<Message>,
    inbox: Receiver<Message>,
    wake: Wake,
    opening: Turn,
    /// Apart from `opening`, so that the clip on show stays if the next one fails.
    showing: Turn,
    following: Turn,
    video: Option<Arc<Video>>,
    /// Requests to the thread that shows pictures of this video.
    show: Option<Sender<show::Range>>,
}

impl Native {
    pub fn new(wake: Wake) -> Self {
        let (out, inbox) = channel();
        Self {
            out,
            inbox,
            wake,
            opening: Turn::default(),
            showing: Turn::default(),
            following: Turn::default(),
            video: None,
            show: None,
        }
    }

    fn teller(&self, ticket: Ticket) -> Teller {
        Teller {
            ticket,
            out: self.out.clone(),
            wake: self.wake.clone(),
        }
    }

    fn open(&self, work: impl FnOnce(&Teller) + Send + 'static) {
        let teller = self.teller(self.opening.next());
        thread::spawn(move || work(&teller));
    }

    fn use_video(&mut self, video: Video) {
        // Whatever was being followed was in the video before.
        self.following.next();
        let video = Arc::new(video);
        let (sender, ranges) = channel();
        let teller = self.teller(self.showing.next());
        let shown = video.clone();
        thread::spawn(move || show::run(&shown, &ranges, &teller));
        self.show = Some(sender);
        self.video = Some(video);
    }

    /// Write a file and tell how it went. Files are small, but a slow disk should
    /// not stop the window.
    fn write(&self, work: impl FnOnce() -> News + Send + 'static) {
        let (out, wake) = (self.out.clone(), self.wake.clone());
        thread::spawn(move || {
            // The window may have closed, and then nobody needs to know.
            let _ = out.send(Message::Always(work()));
            wake();
        });
    }
}

impl Engine for Native {
    fn start(&mut self, job: Job) {
        match job {
            Job::Open(path) => self.open(move |tell| open::file(&path, tell)),
            Job::Attach { project, video } => {
                self.open(move |tell| open::attach(*project, &video, tell));
            }
            Job::Sample => self.open(open::sample),
            Job::Show { from, to } => {
                if let Some(show) = &self.show {
                    // It ends by itself when the video cannot be read, after
                    // saying so.
                    let _ = show.send(show::Range { from, to });
                }
            }
            Job::Follow { start, target } => {
                let teller = self.teller(self.following.next());
                if let Some(video) = self.video.clone() {
                    thread::spawn(move || follow::run(&video, start, target, &teller));
                }
            }
            Job::StopFollowing => {
                self.following.next();
            }
            Job::Save { project, to } => self.write(move || save(&project, to)),
            Job::SaveTable { text, to } => self.write(move || save_table(&text, to)),
        }
    }

    fn news(&mut self) -> Option<News> {
        loop {
            match self.inbox.try_recv().ok()? {
                Message::Always(news) => return Some(news),
                Message::News(ticket, news) if ticket.is_current() => return Some(news),
                Message::Video(ticket, video) if ticket.is_current() => {
                    self.use_video(*video);
                }
                Message::News(..) | Message::Video(..) => {}
            }
        }
    }
}

fn save(project: &Project, to: PathBuf) -> News {
    match project.save(&to) {
        Ok(()) => News::Saved(to),
        Err(ProjectError::Io(why)) => not_written(&why),
        Err(why) => News::Failed(why.to_string()),
    }
}

fn save_table(text: &str, to: PathBuf) -> News {
    match write_whole(&to, text.as_bytes()) {
        Ok(()) => News::TableSaved(to),
        Err(why) => not_written(&why),
    }
}

fn not_written(why: &std::io::Error) -> News {
    News::Failed(format!(
        "The file could not be saved. If it is open in another program, close it there and try again. ({why})"
    ))
}
