//! The frames of a film, drawn on, in order.

use super::Film;
use super::overlay::Overlay;
use crate::project::ClipRange;
use crate::video::{Frame, Frames, Picture, Stop, Timed, VideoError};

/// A frame with everything drawn on it.
pub struct Shot {
    pub index: usize,
    /// In seconds of the file from its first frame.
    pub in_clip: f64,
    pub width: usize,
    /// Its picture, and when the film shows it.
    pub timed: Timed,
}

pub struct Shots<'a, F> {
    film: &'a Film<'a>,
    overlay: &'a Overlay<'a>,
    stop: &'a Stop,
    each: F,
    frames: Frames,
    /// When the first one is shown.
    began: Option<f64>,
    drawn: usize,
    ended: bool,
}

impl<'a, F: FnMut(usize)> Shots<'a, F> {
    pub fn new(
        film: &'a Film<'a>,
        picture: Picture,
        overlay: &'a Overlay<'a>,
        stop: &'a Stop,
        each: F,
    ) -> Result<Self, VideoError> {
        stop.check()?;
        Ok(Self {
            film,
            overlay,
            stop,
            each,
            frames: film.video.frames(film.range.start, picture)?,
            began: None,
            drawn: 0,
            ended: false,
        })
    }

    /// What to tell the user about pictures that could not be read.
    pub fn note(&self) -> Option<String> {
        let ClipRange { start, end, step } = self.film.range;
        match ((end - start) / step + 1).saturating_sub(self.drawn) {
            0 => None,
            1 => Some(
                "1 picture could not be read and is left out. The others keep their times.".into(),
            ),
            n => Some(format!(
                "{n} pictures could not be read and are left out. The others keep their times."
            )),
        }
    }

    /// The next frame to use.
    fn find(&mut self) -> Option<Result<Frame, VideoError>> {
        loop {
            if let Err(why) = self.stop.check() {
                return Some(Err(why));
            }
            let frame = match self.frames.next() {
                Some(Ok(frame)) if frame.index <= self.film.range.end => frame,
                Some(Err(why)) => return Some(Err(why)),
                _ if self.drawn > 0 => return None,
                _ => {
                    let why = "None of these frames could be read.";
                    return Some(Err(VideoError::Unreadable(why.into())));
                }
            };
            if self.film.range.uses(frame.index) {
                return Some(Ok(frame));
            }
        }
    }

    fn draw(&mut self, frame: Frame) -> Shot {
        let mut data = frame.data;
        self.overlay.draw(&mut data, frame.index, frame.time);
        self.drawn += 1;
        (self.each)(self.drawn);
        let began = *self.began.get_or_insert(frame.time);
        Shot {
            index: frame.index,
            in_clip: frame.time,
            width: frame.width,
            timed: Timed {
                time: frame.time - began,
                length: self.length(frame.index),
                data,
            },
        }
    }

    /// Seconds until the next frame would be shown, had the film gone on.
    fn length(&self, index: usize) -> f64 {
        const ONLY_ONE: f64 = 1.0;
        let (video, step) = (self.film.video, self.film.range.step.get());
        if index + step < video.frame_count() {
            video.time(index + step) - video.time(index)
        } else if index >= step {
            video.time(index) - video.time(index - step)
        } else {
            ONLY_ONE
        }
    }
}

impl<F: FnMut(usize)> Iterator for Shots<'_, F> {
    type Item = Result<Shot, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.ended {
            return None;
        }
        let next = self.find();
        // Otherwise the rest of the video would be read to find nothing more.
        self.ended = !matches!(&next, Some(Ok(frame)) if frame.index < self.film.range.end);
        next.map(|frame| frame.map(|frame| self.draw(frame)))
    }
}

/// With an even number of columns and rows, which videos need. Any that is added
/// repeats the one before it.
pub fn evened(shot: Result<Shot, VideoError>) -> Result<Timed, VideoError> {
    const PIXEL: usize = 4;
    let Shot { width, timed, .. } = shot?;
    let row = PIXEL * width;
    let mut data = timed.data;
    if width % 2 == 1 {
        let wider = |row: &[u8]| [row, &row[row.len() - PIXEL..]].concat();
        data = data.chunks_exact(row).flat_map(wider).collect();
    }
    let row = PIXEL * width.next_multiple_of(2);
    if data.len() / row % 2 == 1 {
        data.extend_from_within(data.len() - row..);
    }
    Ok(Timed { data, ..timed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odd_picture_gets_one_more_column_and_row() {
        let even = |width: usize, height: usize| {
            let pixels = (0..width * height).flat_map(|n| [n as u8; 4]).collect();
            let timed = Timed {
                time: 0.0,
                length: 1.0,
                data: pixels,
            };
            let shot = Shot {
                index: 0,
                in_clip: 0.0,
                width,
                timed,
            };
            let data = evened(Ok(shot)).unwrap().data;
            data.chunks(4).map(|pixel| pixel[0]).collect::<Vec<_>>()
        };
        assert_eq!(even(2, 2), [0, 1, 2, 3]);
        assert_eq!(even(3, 2), [0, 1, 2, 2, 3, 4, 5, 5]);
        assert_eq!(even(2, 1), [0, 1, 0, 1]);
        assert_eq!(even(1, 3), [0, 0, 1, 1, 2, 2, 2, 2]);
    }
}
