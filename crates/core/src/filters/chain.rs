//! A list of filters, checked against one video.

use super::{BLACK, Filter, FilterError, Greys, Step, WHITE};
use crate::image::Yuv;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;

/// A chain may come from someone else's project file, so it is kept from using up
/// the memory. The limit allows for the pictures that a [`super::Player`] holds
/// and for large tables. Small ones, under about 2 MB a filter, are not counted.
pub(super) const MOST_BYTES: f64 = 512e6;
pub(super) const MOST_FILTERS: usize = 16;
/// Likewise for time. This many pictures of 1920 x 1080 take about a second to
/// combine on one thread. Two filters of 50 frames each, one after the other, need 2,550.
pub(super) const MOST_COMBINED: usize = 3000;

/// The size and number of the pictures going into a filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
}

/// Filters ready to run, each on what the one before it makes.
pub struct Chain {
    source: Clip,
    stages: Vec<Stage>,
}

pub(super) struct Stage {
    pub step: Box<dyn Step>,
    pub output: Clip,
    caution: Option<&'static str>,
}

impl Clip {
    /// Bytes in one picture. Unlike a whole number, this cannot overflow.
    pub(super) fn picture_bytes(self) -> f64 {
        let half = |side: usize| side.div_ceil(2) as f64;
        self.width as f64 * self.height as f64 + 2.0 * half(self.width) * half(self.height)
    }
}

impl Chain {
    /// Checks every setting. The error is in words for the user.
    pub fn new(filters: &[Filter], source: Clip) -> Result<Self, FilterError> {
        if source.width == 0 || source.height == 0 || source.frames == 0 {
            return Err(FilterError::NoPictures);
        }
        if filters.len() > MOST_FILTERS {
            return Err(FilterError::TooManyFilters);
        }
        let mut clip = source;
        let mut greys = Greys {
            low: BLACK,
            high: WHITE,
        };
        let mut bytes = 0.0;
        let mut stages = Vec::with_capacity(filters.len());
        for filter in filters {
            let filter = filter.description();
            bytes += filter.table_bytes(clip);
            fits(bytes + clip.picture_bytes())?;
            let step = filter.prepare(clip)?;
            let moved = stages.iter().any(|s: &Stage| s.step.moves().is_some());
            if moved && step.needs_camera_lines() {
                return Err(FilterError::DeinterlaceLate);
            }
            bytes += clip.picture_bytes() * step.most_needed().min(clip.frames) as f64;
            clip = step.output(clip);
            fits(bytes + clip.picture_bytes())?;
            let caution = step.caution(greys);
            greys = step.greys(greys);
            stages.push(Stage {
                step,
                output: clip,
                caution,
            });
        }
        if combines_too_many(&stages, source.frames - 1) {
            return Err(FilterError::TooMuchWork);
        }
        Ok(Self { source, stages })
    }

    /// The pictures going in.
    pub fn source(&self) -> Clip {
        self.source
    }

    /// The pictures coming out.
    pub fn output(&self) -> Clip {
        self.stages.last().map_or(self.source, |s| s.output)
    }

    /// What to tell someone who tracks an object in the filtered pictures, about
    /// errors the filters may add. Filters that move everything on purpose, such as
    /// a turn, are not listed: marks and calibration follow those exactly.
    ///
    /// This takes the video to run from 16 for black to 235 for white. Parts
    /// beyond that can be cut off without a caution.
    pub fn cautions(&self) -> Vec<&'static str> {
        let mut said = Vec::new();
        for caution in self.stages.iter().filter_map(|s| s.caution) {
            if !said.contains(&caution) {
                said.push(caution);
            }
        }
        said
    }

    pub(super) fn stages(&self) -> &[Stage] {
        &self.stages
    }
}

fn fits(bytes: f64) -> Result<(), FilterError> {
    if bytes > MOST_BYTES {
        return Err(FilterError::TooMuchMemory);
    }
    Ok(())
}

/// Whether making frame `index` with nothing held would read too many pictures, in
/// the filters that combine several. The last frame is about the most work, as every
/// frame before it exists.
fn combines_too_many(stages: &[Stage], index: usize) -> bool {
    let mut wanted = BTreeSet::from([index]);
    let mut read = 0;
    for stage in stages.iter().rev().filter(|s| s.step.most_needed() > 1) {
        let mut before = BTreeSet::new();
        for index in wanted {
            let needs = stage.step.needs(index);
            read += needs.len();
            if read > MOST_COMBINED {
                return true;
            }
            before.extend(needs);
        }
        wanted = before;
    }
    false
}

impl Stage {
    /// Make a picture, sharing its rows between this many threads. How they are
    /// shared cannot show in the result, because `fill` works row by row.
    pub fn apply(&self, from: &[Arc<Yuv>], threads: usize) -> Yuv {
        let (width, height) = (self.output.width, self.output.height);
        let mut data = vec![0; Yuv::byte_len(width, height)];
        let (luma, colour) = data.split_at_mut(width * height);
        let (u, v) = colour.split_at_mut(colour.len() / 2);
        // One row of colour goes with two of brightness.
        let share = height.div_ceil(2).div_ceil(threads.max(1));
        let colour_share = share * width.div_ceil(2);
        let shares = luma
            .chunks_mut(2 * share * width)
            .zip(u.chunks_mut(colour_share))
            .zip(v.chunks_mut(colour_share))
            .map(|((luma, u), v)| [luma, u, v])
            .enumerate();
        let work = |(n, planes): (usize, [&mut [u8]; 3])| {
            for (plane, rows) in planes.into_iter().enumerate() {
                let top = if plane == 0 { 2 * share * n } else { share * n };
                self.step.fill(from, plane, top, rows);
            }
        };
        if threads > 1 {
            thread::scope(|scope| {
                for share in shares {
                    scope.spawn(|| work(share));
                }
            });
        } else {
            // Browsers may have no threads to start.
            shares.for_each(work);
        }
        Yuv {
            width,
            height,
            data,
        }
    }
}
