//! Pictures from a decoder that nobody can wait for, as in a browser.
//!
//! Whoever decodes says what it is about to deliver, then adds each picture as it
//! comes. Reading ahead of it gives [`VideoError::NotYet`], after which the same
//! [`Frames`] can be read again.

use super::{Frame, Frames, Picture, Source, Video, VideoError};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Debug, Default)]
struct Waiting {
    pictures: VecDeque<Result<Frame, VideoError>>,
    ended: bool,
}

/// Pictures on their way from the decoder to one [`Frames`].
#[derive(Clone, Debug, Default)]
pub struct Queue(Arc<Mutex<Waiting>>);

impl Queue {
    pub fn add(&self, picture: Result<Frame, VideoError>) {
        locked(&self.0).pictures.push_back(picture);
    }

    /// After the last picture.
    pub fn end(&self) {
        locked(&self.0).ended = true;
    }

    /// Pictures added and not yet read.
    pub fn len(&self) -> usize {
        locked(&self.0).pictures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Iterator for Queue {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut waiting = locked(&self.0);
        match waiting.pictures.pop_front() {
            None if !waiting.ended => Some(Err(VideoError::NotYet)),
            picture => picture,
        }
    }
}

#[derive(Debug)]
struct Begun {
    start: usize,
    picture: Picture,
    queue: Queue,
}

/// A [`Source`] that passes on what it is given.
#[derive(Debug, Default)]
pub struct Feed(Mutex<Option<Begun>>);

impl Feed {
    /// Say that pictures of this kind from frame `start` on are coming, and get the
    /// queue to add them to. The next call to [`Video::frames`] must ask for them.
    pub fn begin(&self, start: usize, picture: Picture) -> Queue {
        let queue = Queue::default();
        *locked(&self.0) = Some(Begun {
            start,
            picture,
            queue: queue.clone(),
        });
        queue
    }
}

impl Source for Feed {
    fn frames(&self, _: &Video, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        locked(&self.0)
            .take_if(|begun| (begun.start, begun.picture) == (start, picture))
            .map(|begun| Frames::new(begun.queue))
            .ok_or(VideoError::NotYet)
    }
}

/// A panic elsewhere leaves nothing half done here.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{Ratio, Times};

    fn video(feed: &Arc<Feed>) -> Video {
        let base = Ratio { top: 1, bottom: 30 };
        let times = Times::new(base, (0..5).collect()).unwrap();
        Video::new("clip.mp4".into(), (4, 2), times, feed.clone())
    }

    fn frame(video: &Video, index: usize) -> Frame {
        Frame {
            index,
            time: video.time(index),
            width: 4,
            height: 2,
            data: vec![0; Picture::Yuv.bytes(4, 2)],
        }
    }

    #[test]
    fn reading_ahead_of_the_decoder_is_not_the_end() {
        let feed = Arc::new(Feed::default());
        let video = video(&feed);
        let queue = feed.begin(3, Picture::Yuv);
        let mut frames = video.frames(3, Picture::Yuv).unwrap();
        assert!(matches!(frames.next(), Some(Err(VideoError::NotYet))));
        queue.add(Ok(frame(&video, 3)));
        assert_eq!(queue.len(), 1);
        assert_eq!(frames.next().unwrap().unwrap().index, 3);
        assert!(matches!(frames.next(), Some(Err(VideoError::NotYet))));
        queue.add(Ok(frame(&video, 4)));
        queue.end();
        assert_eq!(frames.next().unwrap().unwrap(), frame(&video, 4));
        assert!(frames.next().is_none());
    }

    #[test]
    fn pictures_go_only_to_whoever_asked_for_them() {
        let feed = Arc::new(Feed::default());
        let video = video(&feed);
        let asked = |start, picture| video.frames(start, picture).is_ok();
        assert!(!asked(0, Picture::Yuv));
        let old = feed.begin(0, Picture::Yuv);
        assert!(!asked(1, Picture::Yuv));
        assert!(!asked(0, Picture::Rgba { max_width: 9 }));
        // Decoding began again elsewhere, so what the first run adds is not wanted.
        let new = feed.begin(2, Picture::Yuv);
        old.add(Ok(frame(&video, 0)));
        new.add(Ok(frame(&video, 2)));
        let mut frames = video.frames(2, Picture::Yuv).unwrap();
        assert_eq!(frames.next().unwrap().unwrap().index, 2);
        // Each run is handed out once.
        assert!(!asked(2, Picture::Yuv));
    }
}
