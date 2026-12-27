//! Puts the effects of tools on pictures of the open clip.
//!
//! It reads the clip with an ffmpeg of its own, so that the video's own pictures never wait
//! for it. Its thread ends when no effects are left.

use super::guarded;
use super::in_use::InUse;
use super::tell::Teller;
use crate::model::{Effect, Makers, News, NoPicture, Picture};
use std::collections::BTreeMap;
use std::iter::once;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use tracker_core::filters::Made;
use tracker_core::image::Yuv;
use tracker_core::video::{self, Frames, Video};

/// Read on through this many pictures sooner than start ffmpeg again.
const WORTH_READING: usize = 60;

/// Going back, begin this many pictures before the wanted one, as they are next.
const LEAD: usize = 12;

/// Give up on a request after ffmpeg has been started this many times for nothing. A clip
/// that is damaged all over would keep starting it.
const MOST_FAILURES: usize = 5;

/// Memory for the video's own pictures, in bytes. An effect that needs many frames wants
/// nearly the same ones for the next picture, and for other settings.
const BUDGET: usize = 256 << 20;

/// Pictures to make: `first`, and then the others from `from` to `to`.
pub struct Order {
    pub request: u64,
    pub effects: Vec<Effect>,
    pub first: usize,
    pub from: usize,
    pub to: usize,
    pub tell: Teller,
}

pub struct Painter {
    source: Source,
    effects: Vec<Effect>,
    makers: Makers,
}

impl Painter {
    pub fn new(video: Video, files: InUse) -> Self {
        Self {
            source: Source {
                video,
                files,
                stream: None,
                held: Held::default(),
                lead: 0,
                failures: 0,
            },
            effects: Vec::new(),
            makers: Makers::new(&[]),
        }
    }

    pub fn run(mut self, orders: &Receiver<Order>) {
        for order in orders {
            if guarded(|| self.paint(&order)).is_none() {
                // Whatever broke may be in the middle of something.
                self.effects.clear();
                self.makers = Makers::new(&[]);
            }
            let request = order.request;
            order.tell.tell(News::AllPainted { request });
        }
    }

    /// Any that cannot be made are missing from what is told.
    fn paint(&mut self, order: &Order) {
        if !order.tell.is_current() {
            return;
        }
        if self.effects != order.effects {
            self.makers = Makers::new(&order.effects);
            // Someone who changes them may do so because nothing came.
            self.source.held.forget_missing();
            self.effects.clone_from(&order.effects);
        }
        let Order {
            first, from, to, ..
        } = *order;
        self.source.lead = if from < first { LEAD } else { 0 };
        self.source.failures = 0;
        // Someone who goes back wants the nearest one next.
        let frames = once(first).chain((from..first).rev()).chain(first + 1..=to);
        let size = (self.source.video.width, self.source.video.height);
        for frame in frames {
            let (source, tell) = (&mut self.source, &order.tell);
            let made = self
                .makers
                .picture(frame, &mut |f| Ok(source.picture(f, tell)?.into()));
            if !tell.is_current() {
                return;
            }
            // Clicks would be about another place in one of another size.
            let is_right = |made: &Made| (made.picture.width, made.picture.height) == size;
            if let Some(made) = made.ok().filter(is_right) {
                tell.tell(News::Painted {
                    request: order.request,
                    picture: Picture {
                        frame,
                        image: made.picture,
                    },
                    has_gaps: made.has_gaps,
                });
            }
        }
    }
}

/// The video's own pictures.
struct Source {
    video: Video,
    files: InUse,
    /// Kept, as the next one wanted mostly comes next.
    stream: Option<Stream>,
    held: Held,
    /// How far before a picture to begin.
    lead: usize,
    /// How often ffmpeg gave nothing in this request.
    failures: usize,
}

/// Decoding under way.
struct Stream {
    frames: Frames,
    /// The next frame it should give.
    next: usize,
}

/// What came of reading on to a picture.
enum Read {
    Found(Arc<Yuv>),
    /// The clip goes on without it.
    Absent,
    /// Nothing more comes from this stream.
    Ended,
    /// Nobody wants it any more.
    Stopped,
}

impl Source {
    fn picture(&mut self, frame: usize, tell: &Teller) -> Result<Arc<Yuv>, NoPicture> {
        if let Some(known) = self.held.get(frame) {
            return known.ok_or(NoPicture::Never);
        }
        let near = |s: &Stream| (s.next..=s.next + WORTH_READING).contains(&frame);
        let mut stream = self.stream.take().filter(near);
        let mut from = frame.saturating_sub(self.lead);
        loop {
            let is_last_try = stream.is_none() && from == frame;
            let read = match stream.take().or_else(|| self.start(from)) {
                Some(mut open) => {
                    let read = self.read_to(&mut open, frame, tell);
                    if !matches!(read, Read::Ended) {
                        self.stream = Some(open);
                    }
                    read
                }
                None => Read::Ended,
            };
            match read {
                Read::Found(picture) => return Ok(picture),
                Read::Stopped => return Err(NoPicture::NotNow),
                Read::Absent => break,
                Read::Ended => {
                    self.failures += 1;
                    if self.failures > MOST_FAILURES {
                        return Err(NoPicture::NotNow);
                    }
                    if is_last_try {
                        break;
                    }
                    // What follows damage may be readable, from a new start.
                    from = frame;
                }
            }
        }
        self.held.add(frame, None);
        Err(NoPicture::Never)
    }

    /// Do something that waits for ffmpeg.
    fn waiting<T>(&self, work: impl FnOnce() -> T) -> T {
        let _using = self.files.now(&self.video.path);
        work()
    }

    fn start(&self, next: usize) -> Option<Stream> {
        let frames = self.waiting(|| self.video.frames(next, video::Picture::Yuv));
        Some(Stream {
            frames: frames.ok()?,
            next,
        })
    }

    /// Hold on to those on the way, as they may be wanted too.
    fn read_to(&mut self, stream: &mut Stream, frame: usize, tell: &Teller) -> Read {
        loop {
            if !tell.is_current() {
                return Read::Stopped;
            }
            let Some(Ok(read)) = self.waiting(|| stream.frames.next()) else {
                return Read::Ended;
            };
            let index = read.index;
            stream.next = index + 1;
            let picture = read.into_yuv().map(Arc::new);
            self.held.add(index, picture.clone());
            if index >= frame {
                return match picture.filter(|_| index == frame) {
                    Some(picture) => Read::Found(picture),
                    None => Read::Absent,
                };
            }
        }
    }
}

/// Pictures read lately, and which cannot be read.
#[derive(Default)]
struct Held {
    pictures: BTreeMap<usize, (u64, Option<Arc<Yuv>>)>,
    bytes: usize,
    /// Counts uses, to tell which was used longest ago.
    uses: u64,
}

impl Held {
    /// `Some(None)` if it is known that there is none.
    fn get(&mut self, frame: usize) -> Option<Option<Arc<Yuv>>> {
        let (used, picture) = self.pictures.get_mut(&frame)?;
        self.uses += 1;
        *used = self.uses;
        Some(picture.clone())
    }

    /// Try those again that could not be read.
    fn forget_missing(&mut self) {
        self.pictures.retain(|_, (_, picture)| picture.is_some());
    }

    fn add(&mut self, frame: usize, picture: Option<Arc<Yuv>>) {
        let size = |picture: &Option<Arc<Yuv>>| picture.as_ref().map_or(0, |p| p.data.len());
        self.uses += 1;
        self.bytes += size(&picture);
        if let Some((_, old)) = self.pictures.insert(frame, (self.uses, picture)) {
            self.bytes -= size(&old);
        }
        while self.bytes > BUDGET {
            let pictures = self.pictures.iter().filter(|(_, (_, p))| p.is_some());
            let oldest = pictures.min_by_key(|(_, (used, _))| *used).map(|(f, _)| *f);
            let Some((_, old)) = oldest.and_then(|frame| self.pictures.remove(&frame)) else {
                break;
            };
            self.bytes -= size(&old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tell::{Message, Turn, What};
    use super::*;
    use crate::model::Before;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;
    use tracker_core::demo;

    /// The brightness of `back` frames before, or of the first one.
    fn echo(back: usize) -> Effect {
        Effect::new("lamp", &back, move || {
            Box::new(move |frame, before: &mut Before<'_>| before(frame.saturating_sub(back)))
        })
    }

    fn clip(folder: &tempfile::TempDir) -> Video {
        let path = folder.path().join("a.mp4");
        demo::write(&path).unwrap();
        Video::open(&path).unwrap()
    }

    fn all(video: &Video) -> Vec<Yuv> {
        let frames = video.frames(0, video::Picture::Yuv).unwrap();
        frames.map(|f| f.unwrap().into_yuv().unwrap()).collect()
    }

    /// The frames in the order in which they came, with their pictures, for each request.
    fn paint(painter: Painter, orders: &[(Effect, [usize; 3])]) -> Vec<Vec<(usize, Arc<Yuv>)>> {
        let (send, receive) = channel();
        let (out, inbox) = channel::<Message>();
        // Each has a turn of its own, so none takes the place of another.
        for (request, (effect, [first, from, to])) in (0..).zip(orders) {
            let tell = Teller::new(Turn::default().next(), out.clone(), Arc::new(|| {}));
            let effects = vec![effect.clone()];
            let (first, from, to) = (*first, *from, *to);
            let order = Order {
                request,
                effects,
                first,
                from,
                to,
                tell,
            };
            send.send(order).ok().unwrap();
        }
        drop((send, out));
        painter.run(&receive);
        let mut told = vec![Vec::new()];
        for message in inbox {
            match message.what {
                What::News(News::Painted {
                    request, picture, ..
                }) => {
                    assert_eq!(request as usize + 1, told.len());
                    let last = told.last_mut().unwrap();
                    last.push((picture.frame, picture.image));
                }
                What::News(News::AllPainted { request }) => {
                    assert_eq!(request as usize + 1, told.len());
                    told.push(Vec::new());
                }
                _ => panic!("it says nothing else"),
            }
        }
        told.pop();
        told
    }

    #[test]
    fn every_picture_is_of_its_own_frame_wherever_the_clip_was_before() {
        let folder = tempfile::tempdir().unwrap();
        let video = clip(&folder);
        let own = all(&video);
        let last = own.len() - 1;
        let orders = [
            (echo(3), [40, 40, 50]),
            (echo(3), [39, 30, 41]),
            (echo(0), [last, last, last]),
            (echo(20), [0, 0, 5]),
            (echo(20), [last - 1, last - 9, last]),
        ];
        let backs = [3, 3, 0, 20, 20];
        let told = paint(Painter::new(video, InUse::default()), &orders);
        for ((told, (_, [first, from, to])), back) in told.iter().zip(&orders).zip(backs) {
            assert_eq!(told[0].0, *first);
            let mut frames: Vec<_> = told.iter().map(|(frame, _)| *frame).collect();
            frames.sort_unstable();
            assert_eq!(frames, (*from..=*to).collect::<Vec<_>>());
            for (frame, picture) in told {
                assert!(**picture == own[frame.saturating_sub(back)], "{frame}");
            }
        }
    }

    #[test]
    fn a_maker_that_breaks_or_gives_another_size_is_answered() {
        let folder = tempfile::tempdir().unwrap();
        let broken = Effect::new("lamp", &"broken", || Box::new(|_, _| panic!("on purpose")));
        let small = Effect::new("lamp", &"small", || {
            Box::new(|_, _| Ok(Arc::new(Yuv::new(2, 2, vec![0; 6]).unwrap()).into()))
        });
        let orders = [
            (broken, [0, 0, 3]),
            (small, [0, 0, 3]),
            (echo(0), [0, 0, 3]),
        ];
        let told = paint(Painter::new(clip(&folder), InUse::default()), &orders);
        let counts: Vec<_> = told.iter().map(Vec::len).collect();
        assert_eq!(counts, [0, 0, 4]);
    }

    #[test]
    fn a_request_that_nobody_waits_for_is_left_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let turn = Turn::default();
        let (out, inbox) = channel::<Message>();
        let tell = Teller::new(turn.next(), out, Arc::new(|| {}));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let note = asked.clone();
        let effect = Effect::new("lamp", &(), move || {
            let (note, turn) = (note.clone(), turn.clone());
            Box::new(move |frame, before: &mut Before<'_>| {
                note.lock().unwrap().push(frame);
                turn.next();
                before(frame)
            })
        });
        let (send, receive) = channel();
        let order = Order {
            request: 1,
            effects: vec![effect],
            first: 5,
            from: 5,
            to: 20,
            tell,
        };
        send.send(order).ok().unwrap();
        drop(send);
        Painter::new(clip(&folder), InUse::default()).run(&receive);
        assert_eq!(*asked.lock().unwrap(), [5]);
        assert_eq!(inbox.iter().count(), 0);
    }

    #[test]
    fn pictures_that_are_not_there_are_looked_for_once() {
        let folder = tempfile::tempdir().unwrap();
        let video = clip(&folder);
        let last = video.frame_count() - 1;
        let mut painter = Painter::new(video.clone(), InUse::default());
        // As a clip that is shorter than it says.
        std::fs::write(&video.path, b"nothing").unwrap();
        let (out, _inbox) = channel();
        let tell = Teller::new(Turn::default().next(), out, Arc::new(|| {}));
        assert_eq!(painter.source.picture(last, &tell), Err(NoPicture::Never));
        let failures = painter.source.failures;
        assert!(failures > 0);
        assert_eq!(painter.source.picture(last, &tell), Err(NoPicture::Never));
        assert_eq!(painter.source.failures, failures);
        // Too much of that says nothing about the next one.
        painter.source.failures = MOST_FAILURES;
        assert_eq!(painter.source.picture(0, &tell), Err(NoPicture::NotNow));
        painter.source.held.forget_missing();
        assert!(painter.source.held.get(last).is_none());
    }

    #[test]
    fn the_pictures_used_last_are_held() {
        let mut held = Held::default();
        let big = Arc::new(Yuv {
            width: 0,
            height: 0,
            data: vec![0; BUDGET / 4],
        });
        held.add(100, None);
        for frame in 0..10 {
            held.add(frame, Some(big.clone()));
            // The background of all of them.
            assert!(held.get(0).is_some());
        }
        let frames: Vec<_> = held.pictures.keys().copied().collect();
        assert_eq!(frames, [0, 7, 8, 9, 100]);
        assert!(held.bytes <= BUDGET);
    }
}
