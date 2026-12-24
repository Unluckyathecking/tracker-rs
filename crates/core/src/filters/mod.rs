//! Changes made to pictures before they are shown or tracked.
//!
//! A [`Filter`] is a plain description, kept in the project file. A [`Chain`] is
//! a list of them, checked against one video; nothing can be applied without that
//! check. A [`Player`] makes the pictures. What it makes for a frame depends only
//! on the frame's number, never on which frames were shown before.
//!
//! Each filter says whether it can move a tracked position. Filters that can also
//! say so in words for the user, through [`Chain::cautions`].
//!
//! To add a filter, write its file, then add its `mod` line and its line in
//! `filters!`. The compiler asks for the rest.

mod average;
mod background;
mod chain;
mod deinterlace;
mod grey;
mod levels;
mod lookup;
mod moves;
mod negative;
mod player;
mod resize;
mod shades;
mod straighten;
mod strobe;
mod trails;
mod turn;
mod unbend;
mod warp;

pub use chain::{Chain, Clip};
pub use moves::Carried;
pub use player::Player;

use crate::calibration::CalibrationError;
use crate::image::Yuv;
use chain::{MOST_BYTES, MOST_COMBINED, MOST_FILTERS};
use moves::Moves;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::sync::Arc;
use thiserror::Error;

/// Black and white as video stores them. The decoder asks ffmpeg for `yuv420p`,
/// which keeps a little room beyond both.
const BLACK: u8 = 16;
const WHITE: u8 = 235;
/// The colour value of a grey.
const NEUTRAL: u8 = 128;
/// The most frames one filter may combine. Each picture held is about 3 MB at
/// 1920 x 1080 and 12 MB at 4K, where the limit on memory allows about 40.
const MOST_FRAMES: usize = 50;

/// How the object differs from what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Object {
    /// Lighter than what is behind it.
    Light,
    /// Darker than what is behind it.
    Dark,
}

/// The darkest and lightest brightness that pictures may hold.
#[derive(Clone, Copy)]
struct Greys {
    low: u8,
    high: u8,
}

impl Greys {
    fn all(self) -> RangeInclusive<u8> {
        self.low..=self.high
    }

    /// The same, with one more value among them.
    fn with(self, value: u8) -> Self {
        Self {
            low: self.low.min(value),
            high: self.high.max(value),
        }
    }
}

/// Lists the filters, each as its file and the description of the same name in it.
macro_rules! filters {
    ($($file:ident: $name:ident),* $(,)?) => {
        $(pub use $file::*;)*

        /// One change to the picture, as saved in a project.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum Filter { $($name($name)),* }

        impl Filter {
            /// One of each filter, with settings that change these pictures.
            pub fn examples(clip: Clip) -> Vec<Self> {
                vec![$(Self::$name($name::example(clip))),*]
            }

            fn description(&self) -> &dyn Describe {
                match self { $(Self::$name(filter) => filter),* }
            }
        }
    };
}

filters! {
    levels: Levels,
    grey: Greyscale,
    negative: Negative,
    shades: Shades,
    background: Background,
    average: Average,
    trails: Trails,
    strobe: Strobe,
    deinterlace: Deinterlace,
    turn: Turn,
    resize: Resize,
    straighten: Straighten,
    unbend: Unbend,
}

/// What each filter's description can do.
trait Describe {
    /// Settings that change these pictures. Tests use them to try every filter.
    fn example(clip: Clip) -> Self
    where
        Self: Sized;

    /// Bytes that `prepare` will take for tables that grow with the picture.
    fn table_bytes(&self, _clip: Clip) -> f64 {
        0.0
    }

    /// Check the settings against the pictures to come, and do any work that is
    /// the same for every frame.
    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError>;
}

/// A filter that is ready to run.
trait Step: Send + Sync {
    /// What comes out when `clip` goes in.
    fn output(&self, clip: Clip) -> Clip {
        clip
    }

    /// The frames that frame `index` is made from, all of them in the clip.
    fn needs(&self, index: usize) -> Vec<usize> {
        vec![index]
    }

    /// The most frames that `needs` ever gives.
    fn most_needed(&self) -> usize {
        1
    }

    /// Write whole rows of one plane, starting at row `top`. `from` holds the
    /// pictures asked for in `needs`, in that order. Rows must not depend on how
    /// they are shared out between calls.
    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]);

    /// How places move, for filters that move them.
    fn moves(&self) -> Option<&dyn Moves> {
        None
    }

    /// Whether this works on the camera's own lines, so must come before any
    /// filter that moves places.
    fn needs_camera_lines(&self) -> bool {
        false
    }

    /// The brightness that may come out when `old` goes in.
    fn greys(&self, old: Greys) -> Greys;

    /// What to tell someone who tracks an object in these pictures, made from ones
    /// with brightness `old`. `None` only if the centre of a ball on a plain
    /// background stays within 0.15 of a pixel of where `moves` puts it, down to a
    /// radius of 3 and by colour as well as by brightness.
    fn caution(&self, old: Greys) -> Option<&'static str>;
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum FilterError {
    #[error("{what} must be from {least} to {most}.")]
    OutOfRange {
        what: &'static str,
        least: f64,
        most: f64,
    },
    #[error("There are too many filters. Use at most {}.", MOST_FILTERS)]
    TooManyFilters,
    #[error(
        "These filters need more than {} MB of memory for a video of this size. Use fewer filters, combine fewer frames, or make the picture smaller first.",
        MOST_BYTES / 1e6
    )]
    TooMuchMemory,
    #[error(
        "These filters combine too many frames. Showing one could mean combining more than {} pictures. Combine fewer frames, or use fewer of the filters that combine them.",
        MOST_COMBINED
    )]
    TooMuchWork,
    #[error("The video has no pictures to filter.")]
    NoPictures,
    #[error("The video has no such frame.")]
    NoFrame,
    #[error("The frame chosen as the background is past the end of the video.")]
    NoBackground,
    #[error("A picture is {width} x {height}, which is not the size the filters were set up for.")]
    WrongSize { width: usize, height: usize },
    #[error("Put deinterlacing before filters that turn, resize or straighten the picture.")]
    DeinterlaceLate,
    #[error(
        "The filters cannot be combined with this lens correction. Remove it from the calibration, and correct the lens with a filter instead, before the others."
    )]
    LensLost,
    #[error("Part of the scale or axes falls outside anything the filtered picture could show.")]
    CalibrationLost,
    #[error(transparent)]
    Calibration(#[from] CalibrationError),
}

/// Refuses settings outside their range, and those that are not numbers.
fn within(what: &'static str, value: f64, least: f64, most: f64) -> Result<(), FilterError> {
    if (least..=most).contains(&value) {
        Ok(())
    } else {
        Err(FilterError::OutOfRange { what, least, most })
    }
}
