//! Runs jobs on threads of their own, because decoding and slow disks make them
//! wait. Every job is answered, whatever happens to it.

use super::open::{Found, Opener, Opening};
use super::orders::{Follow, Orders, Show};
use super::painter::{self, Painter};
use super::reader::Reader;
use super::saving::{LastSeen, save, save_picture, save_table};
use super::tell::{Message, Teller, Ticket, Turn, Wake, What};
use super::unpacked::Unpacked;
use super::{BROKEN, NO_ROOM, Start, guarded, start_thread};
use crate::model::{Engine, Job, News, Work};
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::notation;
use tracker_core::track::{Guess, Object};
use tracker_core::video::{Stop, Video};

/// How long to wait for files still being written when the program ends. The window
/// waits before it closes, so there are none unless the user would not wait or the
/// system ends the program.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long to wait for ffmpeg to stop then. It may be stuck on a slow drive, and
/// opening gives up on it after two seconds.
const STOPPING: Duration = Duration::from_secs(3);

type Writing = Box<dyn FnOnce() -> News + Send>;

pub struct Native {
    start: Start,
    out: Sender<Message>,
    inbox: Receiver<Message>,
    wake: Wake,
    opener: Opener,
    /// What is being opened, until there is news of it.
    opening: Option<Job>,
    /// For the last thing opened.
    stop: Stop,
    open_turn: Turn,
    /// Apart from opening, so that the clip on show stays if the next one fails.
    clip_turn: Turn,
    follow_turn: Turn,
    work_turn: Turn,
    look_turn: Turn,
    paint_turn: Turn,
    /// The open clip, for the work of tools.
    video: Option<Video>,
    /// For the thread that reads the open clip.
    orders: Option<Arc<Orders>>,
    /// For the thread that puts effects on its pictures, while there are any. It ends when
    /// this is dropped.
    painter: Option<Sender<painter::Order>>,
    /// Every thread that may run ffmpeg holds a copy of the first until it ends.
    decoding: (Sender<()>, Receiver<()>),
    writer: Option<Writer>,
    /// By the open clip.
    seen: LastSeen,
    /// Where the open clip is if it was inside a file of another program.
    unpacked: Option<Unpacked>,
    /// For copies of videos that are put beside projects.
    copying: Stop,
}

/// The thread that writes files.
struct Writer {
    work: Sender<Writing>,
    /// Closes when everything has been written.
    written: Receiver<()>,
}

impl Native {
    pub fn new(wake: Wake) -> Self {
        Self::starting_with(start_thread, wake)
    }

    fn starting_with(start: Start, wake: Wake) -> Self {
        let (out, inbox) = channel();
        Self {
            start,
            out,
            inbox,
            wake,
            opener: Opener::default(),
            opening: None,
            stop: Stop::default(),
            open_turn: Turn::default(),
            clip_turn: Turn::default(),
            follow_turn: Turn::default(),
            work_turn: Turn::default(),
            look_turn: Turn::default(),
            paint_turn: Turn::default(),
            video: None,
            orders: None,
            painter: None,
            decoding: channel(),
            writer: None,
            seen: LastSeen::default(),
            unpacked: None,
            copying: Stop::default(),
        }
    }

    fn teller(&self, ticket: Ticket) -> Teller {
        Teller::new(ticket, self.out.clone(), self.wake.clone())
    }

    /// Answer at once.
    fn answer(&self, news: News) {
        // It cannot fail while this holds the other end.
        let _ = self.out.send(Message::always(news));
        (self.wake)();
    }

    /// Open something. It takes the place of anything still being opened, but asking
    /// twice for the same thing does not start again.
    fn open(&mut self, job: Job, work: impl FnOnce(&Opener, &Stop) -> Opening + Send + 'static) {
        if self.opening.as_ref() == Some(&job) {
            return;
        }
        self.stop_opening();
        self.opening = Some(job);
        let teller = self.teller(self.open_turn.next());
        let refused = teller.clone();
        let (opener, stop) = (self.opener.clone(), self.stop.clone());
        let decoding = self.decoding.0.clone();
        let started = (self.start)(Box::new(move || {
            let _decoding = decoding;
            // Let go of first, as the last one to do so clears the sample away.
            let opener = opener;
            let found = guarded(|| work(&opener, &stop));
            match found.unwrap_or_else(|| Err(News::NotOpened(BROKEN.into()))) {
                Ok(found) => teller.opened(found),
                Err(news) => teller.tell(news),
            };
        }));
        if started.is_err() {
            refused.tell(News::NotOpened(NO_ROOM.into()));
        }
    }

    /// Give up on what is being opened, and stop its ffmpeg.
    fn stop_opening(&mut self) {
        self.opening = None;
        self.open_turn.next();
        std::mem::take(&mut self.stop).stop();
    }

    /// Read this clip from now on, and leave the one before. If that cannot be, the
    /// one before stays.
    fn use_video(&mut self, video: Video, unpacked: Option<Unpacked>) -> io::Result<()> {
        let (reader, take) = channel::<Reader>();
        let decoding = self.decoding.0.clone();
        let uses = unpacked.clone();
        (self.start)(Box::new(move || {
            let _decoding = decoding;
            // Let go of first, as the last one to do so clears the video away.
            let _uses = uses;
            if let Ok(reader) = take.recv() {
                reader.run();
            }
        }))?;
        // Whatever was being followed or worked on was in the clip before.
        self.follow_turn.next();
        self.work_turn.next();
        self.look_turn.next();
        self.stop_painting();
        self.video = Some(video.clone());
        self.unpacked = unpacked;
        if let Some(before) = self.orders.take() {
            before.close();
        }
        let orders = Arc::new(Orders::default());
        self.orders = Some(orders.clone());
        let teller = self.teller(self.clip_turn.next());
        // The thread waits for it, so this cannot fail.
        let _ = reader.send(Reader::new(
            video,
            orders,
            self.opener.files.clone(),
            teller,
        ));
        Ok(())
    }

    /// Do the work of a tool on a thread of its own, so that pictures still come.
    fn work(&self, work: Work) {
        let (tool, teller) = (work.tool, self.teller(self.work_turn.next()));
        let refuse = |why: &str| News::WorkDone {
            tool,
            answer: Err(why.into()),
        };
        let Some(video) = self.video.clone() else {
            teller.tell(refuse("No video is open."));
            return;
        };
        let refused = teller.clone();
        let (files, decoding) = (self.opener.files.clone(), self.decoding.0.clone());
        let uses = self.unpacked.clone();
        let started = (self.start)(Box::new(move || {
            let _decoding = decoding;
            let _uses = uses;
            let answer = {
                let _using = files.now(&video.path);
                guarded(|| work.run(&video, &|| teller.is_current()))
            };
            let answer = answer.unwrap_or_else(|| Err(BROKEN.into()));
            teller.tell(News::WorkDone { tool, answer });
        }));
        if started.is_err() {
            refused.tell(refuse(NO_ROOM));
        }
    }

    /// Look at a picture on a thread of its own, as neither drawing nor decoding may wait
    /// for it. When it cannot be done, nothing was found.
    fn look(&self, request: u64, picture: Arc<Yuv>, at: Point) {
        let teller = self.teller(self.look_turn.next());
        let answer = move |guess| News::Looked { request, guess };
        let refused = teller.clone();
        let started = (self.start)(Box::new(move || {
            let guess = guarded(|| Object::guess(&picture, at));
            teller.tell(answer(guess.unwrap_or(Guess::Nothing)));
        }));
        if started.is_err() {
            refused.tell(answer(Guess::Nothing));
        }
    }

    fn paint(&mut self, order: painter::Order) {
        let request = order.request;
        let is_sent = self.painter().is_some_and(|to| to.send(order).is_ok());
        if !is_sent {
            self.painter = None;
            self.answer(News::AllPainted { request });
        }
    }

    /// The way to the thread that paints, which is started if there is none.
    fn painter(&mut self) -> Option<&Sender<painter::Order>> {
        if self.painter.is_none() {
            let painter = Painter::new(self.video.clone()?, self.opener.files.clone());
            let (send, orders) = channel();
            let (decoding, uses) = (self.decoding.0.clone(), self.unpacked.clone());
            let work = move || {
                let _decoding = decoding;
                // Let go of before that, as the last one to do so clears the video away.
                let _uses = uses;
                painter.run(&orders);
            };
            (self.start)(Box::new(work)).ok()?;
            self.painter = Some(send);
        }
        self.painter.as_ref()
    }

    fn stop_painting(&mut self) {
        self.paint_turn.next();
        self.painter = None;
    }

    fn write(&mut self, work: impl FnOnce() -> News + Send + 'static) {
        let writer = match self.writer.take() {
            Some(writer) => writer,
            None => match self.start_writer() {
                Ok(writer) => writer,
                Err(_) => return self.answer(News::Failed(NO_ROOM.into())),
            },
        };
        // The writer lives on, and this may have changed since it began.
        let notation = notation::now();
        let work = move || notation::within(notation, work);
        if writer.work.send(Box::new(work)).is_err() {
            self.answer(News::Failed(BROKEN.into()));
        }
        self.writer = Some(writer);
    }

    fn start_writer(&self) -> io::Result<Writer> {
        let (work, writings) = channel();
        let (finished, written) = channel();
        let (tell, wake) = (self.out.clone(), self.wake.clone());
        (self.start)(Box::new(move || {
            let _finished: Sender<()> = finished;
            write_in_order(&writings, &tell, &wake);
        }))?;
        Ok(Writer { work, written })
    }
}

impl Engine for Native {
    fn start(&mut self, job: Job) {
        match job {
            Job::Open(ref path) => {
                let path = path.clone();
                self.open(job, move |opener, stop| opener.file(&path, stop));
            }
            Job::OpenSeveral(ref paths) => {
                let paths = paths.clone();
                self.open(job, move |opener, stop| opener.look_at(&paths, stop));
            }
            Job::OpenPictures(ref files) => {
                let files = files.clone();
                self.open(job, move |opener, stop| opener.new_pictures(&files, stop));
            }
            Job::Attach {
                ref waiting,
                ref video,
            } => {
                let (waiting, video) = (waiting.clone(), video.clone());
                self.open(job, move |opener, stop| {
                    opener.attach(*waiting, &video, stop)
                });
            }
            Job::AttachSome(ref waiting) => {
                let waiting = waiting.clone();
                self.open(job, move |opener, stop| opener.attach_some(*waiting, stop));
            }
            Job::Import {
                ref file,
                ref video,
            } => {
                let (file, video) = (file.clone(), video.clone());
                self.open(job, move |opener, stop| opener.import(&file, &video, stop));
            }
            Job::Recover(ref waiting) => {
                let waiting = waiting.clone();
                self.open(job, move |opener, stop| opener.find(*waiting, stop));
            }
            Job::Sample => self.open(job, Opener::sample),
            Job::StopOpening => self.stop_opening(),
            Job::Show { request, from, to } => match &self.orders {
                Some(orders) => orders.show(Show { request, from, to }),
                None => self.answer(News::Shown { request }),
            },
            Job::Look {
                request,
                picture,
                at,
            } => self.look(request, picture, at),
            Job::Follow {
                start,
                end,
                circle,
                run,
            } => {
                let tell = self.teller(self.follow_turn.next());
                match &self.orders {
                    Some(orders) => orders.follow(Follow {
                        start,
                        end,
                        circle,
                        run,
                        tell,
                    }),
                    None => self.answer(News::FollowingFailed("No video is open.".into())),
                }
            }
            Job::StopFollowing => {
                self.follow_turn.next();
            }
            Job::Save {
                project,
                to,
                version,
                replace,
            } => {
                let seen = self.seen.clone();
                let (video, stop) = (self.unpacked.clone(), self.copying.clone());
                self.write(move || {
                    let video = video.as_ref().map(|video| (video, &stop));
                    save(&project, to, version, replace, &seen, video)
                });
            }
            Job::SavePicture {
                picture,
                format,
                to,
            } => self.write(move || save_picture(&picture, format, to)),
            Job::SaveTable { table, to } => self.write(move || save_table(&table, to)),
            Job::Work(work) => self.work(work),
            Job::StopWork => {
                self.work_turn.next();
            }
            Job::Paint {
                request,
                effects,
                first,
                from,
                to,
            } => {
                let tell = self.teller(self.paint_turn.next());
                self.paint(painter::Order {
                    request,
                    effects,
                    first,
                    from,
                    to,
                    tell,
                });
            }
            Job::PausePainting => {
                self.paint_turn.next();
            }
            Job::StopPainting => self.stop_painting(),
        }
    }

    fn news(&mut self) -> Option<News> {
        loop {
            let Message { ticket, what, .. } = self.inbox.try_recv().ok()?;
            // Checked here, as it may have been on its way when it went out of date.
            if ticket.is_some_and(|ticket| !ticket.is_current()) {
                continue;
            }
            let news = match what {
                What::News(news) => news,
                What::Opened(found) => {
                    let Found {
                        video,
                        opened,
                        in_file,
                        report,
                        unpacked,
                    } = *found;
                    match self.use_video(video, unpacked) {
                        Ok(()) => {
                            // A save of the clip before may still be on its way, and
                            // this one has not seen what it holds.
                            self.seen = LastSeen::default();
                            if let (Some(file), Some(project)) = (&opened.file, in_file) {
                                self.seen.set(file.clone(), project);
                            }
                            let opened = Box::new(opened);
                            match report {
                                Some(report) => News::Imported(opened, Box::new(report)),
                                None => News::Opened(opened),
                            }
                        }
                        Err(_) => News::NotOpened(NO_ROOM.into()),
                    }
                }
            };
            if matches!(
                news,
                News::Opened(_)
                    | News::Imported(..)
                    | News::NotOpened(_)
                    | News::VideoMissing(_)
                    | News::VideoWanted(_)
                    | News::Offered(_)
            ) {
                self.opening = None;
            }
            return Some(news);
        }
    }

    fn finish(&mut self) {
        self.stop_opening();
        self.follow_turn.next();
        self.work_turn.next();
        self.look_turn.next();
        self.stop_painting();
        if let Some(Writer { work, written }) = self.writer.take() {
            drop(work);
            if written.recv_timeout(PATIENCE) == Err(RecvTimeoutError::Timeout) {
                // Half a video is no use, so a copy that is not done goes again.
                self.copying.stop();
                let _ = written.recv_timeout(STOPPING);
            }
        }
    }
}

impl Drop for Native {
    /// Finish writing, so that nothing said to be saved is lost, and leave no ffmpeg
    /// behind. It would keep the clip open, and the sample could not be deleted.
    fn drop(&mut self) {
        if let Some(orders) = &self.orders {
            orders.close();
        }
        self.finish();
        let (copy, all_ended) = std::mem::replace(&mut self.decoding, channel());
        drop(copy);
        let _ = all_ended.recv_timeout(STOPPING);
    }
}

/// One after another, so that the newest version of a file is the one that stays.
fn write_in_order(writings: &Receiver<Writing>, tell: &Sender<Message>, wake: &Wake) {
    for work in writings {
        let news = guarded(work).unwrap_or_else(|| News::Failed(BROKEN.into()));
        // The window may have closed, and then nobody needs to know.
        let _ = tell.send(Message::always(news));
        wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Version;
    use crate::model::testing::{session, step, tracked};
    use std::io::ErrorKind;
    use std::thread;
    use tracker_core::demo;
    use tracker_core::export::FORMATS;
    use tracker_core::project::Project;

    fn native() -> Native {
        Native::new(Arc::new(|| {}))
    }

    #[test]
    fn news_already_on_its_way_from_a_stopped_opening_is_dropped() {
        let mut native = native();
        let teller = native.teller(native.open_turn.next());
        assert!(teller.tell(News::NotOpened("Too late.".into())));
        native.start(Job::StopOpening);
        assert!(native.news().is_none());
    }

    #[test]
    fn steps_already_on_their_way_from_an_old_run_are_dropped() {
        for next in [Job::StopFollowing, follow()] {
            let mut native = native();
            let teller = native.teller(native.follow_turn.next());
            assert!(teller.tell(News::Step(Box::new(step(3, Ok(tracked(3, 0, 0)))))));
            assert!(teller.tell(News::FollowingEnded));
            native.start(next);
            let news = native.news();
            assert!(!matches!(news, Some(News::Step(_) | News::FollowingEnded)));
        }
    }

    #[test]
    fn jobs_without_a_clip_are_answered() {
        let mut native = native();
        native.start(Job::Show {
            request: 7,
            from: 0,
            to: 5,
        });
        assert!(matches!(native.news(), Some(News::Shown { request: 7 })));
        native.start(follow());
        assert!(matches!(native.news(), Some(News::FollowingFailed(_))));
        native.start(paint(8));
        let news = native.news();
        assert!(matches!(news, Some(News::AllPainted { request: 8 })));
    }

    fn paint(request: u64) -> Job {
        Job::Paint {
            request,
            effects: Vec::new(),
            first: 0,
            from: 0,
            to: 5,
        }
    }

    #[test]
    fn painting_that_gets_no_thread_is_answered_and_can_be_tried_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.mp4");
        demo::write(&path).unwrap();
        let mut native = native();
        native.start(Job::Open(path));
        assert!(matches!(next(&mut native), News::Opened(_)));
        native.start = FULL;
        native.start(paint(1));
        assert!(matches!(next(&mut native), News::AllPainted { request: 1 }));
        native.start = start_thread;
        native.start(paint(2));
        assert!(matches!(
            next(&mut native),
            News::Painted { request: 2, .. }
        ));
        // The rest is given up, but not what was read for it.
        native.start(Job::PausePainting);
        assert!(native.news().is_none() && native.painter.is_some());
        native.start(paint(3));
        assert!(matches!(
            next(&mut native),
            News::Painted { request: 3, .. }
        ));
        // Nothing of it comes once it is stopped.
        native.start(Job::StopPainting);
        assert!(native.news().is_none() && native.painter.is_none());
    }

    #[test]
    fn work_that_breaks_is_answered_and_the_next_is_done() {
        let mut native = native();
        native.write(|| panic!("on purpose"));
        native.write(|| News::TableSaved("next.csv".into()));
        native.open(Job::Sample, |_, _| panic!("on purpose"));
        let mut told = Vec::new();
        while told.len() < 3 {
            told.extend(native.news());
            thread::sleep(Duration::from_millis(1));
        }
        let some = |test: fn(&News) -> bool| told.iter().any(test);
        assert!(some(|n| matches!(n, News::Failed(_))));
        assert!(some(|n| matches!(n, News::TableSaved(_))));
        assert!(some(|n| matches!(n, News::NotOpened(_))));
        assert!(native.opening.is_none());
    }

    /// As when the computer is out of memory.
    const FULL: Start = |_| Err(ErrorKind::WouldBlock.into());

    #[test]
    fn work_that_gets_no_thread_is_answered_and_can_be_tried_again() {
        let mut native = Native::starting_with(FULL, Arc::new(|| {}));
        for _ in 0..2 {
            native.start(Job::Sample);
            let told = native.news();
            assert!(matches!(told, Some(News::NotOpened(why)) if why.contains("Close")));
            let table = session().table_for_file(&FORMATS[0]);
            native.start(Job::SaveTable {
                table: Box::new(table),
                to: "nowhere/a.csv".into(),
            });
            let told = native.news();
            assert!(matches!(told, Some(News::Failed(why)) if why.contains("Close")));
        }
        native.start = start_thread;
        native.write(|| News::TableSaved("next.csv".into()));
        assert!(matches!(next(&mut native), News::TableSaved(_)));
    }

    /// Its message is on its way when the user asks for something else.
    #[test]
    fn an_opening_that_got_no_thread_says_nothing_once_it_is_out_of_date() {
        let mut native = Native::starting_with(FULL, Arc::new(|| {}));
        native.start(Job::Sample);
        native.start(Job::StopOpening);
        assert!(native.news().is_none());

        native.start(Job::Sample);
        native.start = start_thread;
        native.start(Job::Open("nowhere/a.mp4".into()));
        let news = next(&mut native);
        let about_the_first = matches!(&news, News::NotOpened(why) if why == NO_ROOM);
        assert!(!about_the_first, "{news:?}");
        assert!(native.opening.is_none());
    }

    #[test]
    fn the_clip_on_show_stays_if_the_next_gets_no_thread() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.mp4");
        demo::write(&path).unwrap();
        let mut native = native();
        native.start(Job::Open(path.clone()));
        assert!(matches!(next(&mut native), News::Opened(_)));
        native.start(Job::Open(path));
        // The thread that opens it has started, but not the one that will read it.
        native.start = FULL;
        assert!(matches!(next(&mut native), News::NotOpened(_)));
        native.start(Job::Show {
            request: 1,
            from: 0,
            to: 0,
        });
        assert!(matches!(next(&mut native), News::Picture(_)));
    }

    /// The program ends then, and a drive can be so slow that a copy takes minutes.
    #[test]
    fn a_copy_that_takes_too_long_is_stopped_when_the_program_ends() {
        let mut native = native();
        let stop = native.copying.clone();
        let (tell, told) = channel();
        native.write(move || {
            while !stop.is_stopped() {
                thread::sleep(Duration::from_millis(1));
            }
            let _ = tell.send(());
            News::Failed("It was stopped.".into())
        });
        drop(native);
        assert!(told.try_recv().is_ok());
    }

    /// On a slow drive a project can be opened again while it is still being saved. The
    /// clip on show then began with what was in the file before.
    #[test]
    fn what_the_clip_before_saved_is_not_replaced_unasked() {
        let folder = tempfile::tempdir().unwrap();
        demo::write(&folder.path().join("a.mp4")).unwrap();
        let file = folder.path().join("mine.motion");
        let mut native = native();
        native.start(Job::Open(folder.path().join("a.mp4")));
        let News::Opened(first) = next(&mut native) else {
            panic!("it opens");
        };
        let save = |clip, window| Job::Save {
            project: Box::new(Project {
                window,
                ..first.project.clone()
            }),
            to: file.clone(),
            version: Version { clip, revision: 1 },
            replace: false,
        };
        native.start(save(1, 11));
        assert!(matches!(next(&mut native), News::Saved { .. }));

        let (let_through, is_through) = channel::<()>();
        native.write(move || {
            let _ = is_through.recv();
            News::TableSaved("slow.csv".into())
        });
        native.start(save(1, 13));
        native.start(Job::Open(file.clone()));
        let news = next(&mut native);
        assert!(matches!(&news, News::Opened(o) if o.project.window == 11));
        let_through.send(()).unwrap();
        assert!(matches!(next(&mut native), News::TableSaved(_)));
        assert!(matches!(next(&mut native), News::Saved { .. }));

        native.start(save(2, 15));
        let news = next(&mut native);
        assert!(matches!(news, News::ChangedElsewhere { .. }), "{news:?}");
        assert_eq!(Project::open(&file).unwrap().window, 13);
    }

    fn next(native: &mut Native) -> News {
        loop {
            if let Some(news) = native.news() {
                return news;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn follow() -> Job {
        Job::Follow {
            start: 0,
            end: 59,
            circle: tracker_core::follow::Circle::Drawn {
                centre: Point::new(1.0, 1.0),
                radius: 5.0,
            },
            run: 0,
        }
    }
}
