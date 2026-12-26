//! The frames of a film in order, each drawn on and with its time.

use super::Film;
use super::overlay::Overlay;
use crate::video::{Frame, Frames, Picture, Stop, Timed, Video, VideoError};

pub struct Shots<'a, F> {
    film: &'a Film,
    video: &'a Video,
    overlay: Overlay<'a>,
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
        (film, video): (&'a Film, &'a Video),
        picture: Picture,
        overlay: Overlay<'a>,
        stop: &'a Stop,
        each: F,
    ) -> Result<Self, VideoError> {
        stop.check()?;
        Ok(Self {
            film,
            video,
            overlay,
            stop,
            each,
            frames: video.frames(film.range.start, picture)?,
            began: None,
            drawn: 0,
            ended: false,
        })
    }

    /// What to tell the user about pictures that could not be read.
    pub fn note(&self) -> Option<String> {
        match self.film.frames().saturating_sub(self.drawn) {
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

    fn draw(&mut self, mut frame: Frame) -> Timed {
        self.overlay.draw(&mut frame.data, frame.index, frame.time);
        self.drawn += 1;
        (self.each)(self.drawn);
        let began = *self.began.get_or_insert(frame.time);
        Timed {
            time: frame.time - began,
            length: self.length(frame.index),
            data: evened(frame.data, frame.width),
        }
    }

    /// Seconds until the next frame would be shown, had the film gone on.
    fn length(&self, index: usize) -> f64 {
        const ONLY_ONE: f64 = 1.0;
        let (video, step) = (self.video, self.film.range.step.get());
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
    type Item = Result<Timed, VideoError>;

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
fn evened(mut data: Vec<u8>, width: usize) -> Vec<u8> {
    const PIXEL: usize = 4;
    let row = PIXEL * width;
    if width % 2 == 1 {
        let wider = |row: &[u8]| [row, &row[row.len() - PIXEL..]].concat();
        data = data.chunks_exact(row).flat_map(wider).collect();
    }
    let row = PIXEL * width.next_multiple_of(2);
    if data.len() / row % 2 == 1 {
        data.extend_from_within(data.len() - row..);
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_odd_picture_gets_one_more_column_and_row() {
        let even = |width: usize, height: usize| {
            let pixels = (0..width * height).flat_map(|n| [n as u8; 4]).collect();
            let data = evened(pixels, width);
            data.chunks(4).map(|pixel| pixel[0]).collect::<Vec<_>>()
        };
        assert_eq!(even(2, 2), [0, 1, 2, 3]);
        assert_eq!(even(3, 2), [0, 1, 2, 2, 3, 4, 5, 5]);
        assert_eq!(even(2, 1), [0, 1, 0, 1]);
        assert_eq!(even(1, 3), [0, 0, 1, 1, 2, 2, 2, 2]);
    }
}
