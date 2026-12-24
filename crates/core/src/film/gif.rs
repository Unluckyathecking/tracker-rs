//! Animated GIFs.

use super::FilmError;
use super::shots::Shot;
use crate::video::VideoError;
use gif::{Encoder, EncodingError, Frame, Repeat};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// A GIF counts time in hundredths of a second. Browsers show a picture that is to last
/// less than two of them for ten, which would play a fast clip in slow motion.
const LEAST: u64 = 2;

/// From 1, the best colours, to 30, the quickest.
const SPEED: i32 = 10;

/// Write one, and give what to tell the user if it had to leave pictures out.
pub fn write(
    path: &Path,
    (width, height): (usize, usize),
    shots: impl Iterator<Item = Result<Shot, VideoError>>,
) -> Result<Option<String>, FilmError> {
    let side = |side: usize| u16::try_from(side).map_err(|_| FilmError::TooLarge);
    let (width, height) = (side(width)?, side(height)?);
    let file = BufWriter::new(File::create(path)?);
    let mut encoder = Encoder::new(file, width, height, &[]).map_err(failed)?;
    encoder.set_repeat(Repeat::Infinite).map_err(failed)?;
    let mut add = |mut shot: Shot, lasts: u64| {
        let lasts = u16::try_from(lasts).map_err(|_| FilmError::TooLong)?;
        let mut frame = Frame::from_rgba_speed(width, height, &mut shot.timed.data, SPEED);
        frame.delay = lasts;
        encoder.write_frame(&frame).map_err(failed)?;
        Ok::<_, FilmError>(())
    };
    // How long one lasts is known only once the next has come.
    let mut held: Option<(u64, Shot)> = None;
    let mut left_out = 0;
    for shot in shots {
        let shot = shot?;
        // Each from the start, so that rounding does not add up.
        let at = hundredths(shot.timed.time);
        held = match held {
            Some((since, last)) if at.saturating_sub(since) < LEAST => {
                left_out += 1;
                Some((since, last))
            }
            Some((since, last)) => {
                add(last, at - since)?;
                Some((at, shot))
            }
            None => Some((at, shot)),
        };
    }
    if let Some((_, last)) = held {
        let lasts = hundredths(last.timed.length).max(LEAST);
        add(last, lasts)?;
    }
    encoder.into_inner().map_err(failed)?.flush()?;
    Ok((left_out > 0).then(|| {
        format!(
            "A GIF can show at most 50 pictures a second, so {left_out} of them were left out. \
             It plays at the right speed. A video keeps them all."
        )
    }))
}

fn hundredths(seconds: f64) -> u64 {
    (100.0 * seconds).round() as u64
}

fn failed(why: EncodingError) -> FilmError {
    FilmError::Io(match why {
        EncodingError::Io(why) => why,
        why => io::Error::other(why),
    })
}
