//! Reading video: a clip's size, the exact time of every frame, and its pictures.
//!
//! On a computer a separate `ffmpeg` process does the decoding. A browser decodes
//! for itself and hands the pictures over through a [`Feed`].

mod clip;
mod feed;
mod frames;
mod times;

#[cfg(not(target_arch = "wasm32"))]
mod decode;
#[cfg(not(target_arch = "wasm32"))]
mod encode;
#[cfg(not(target_arch = "wasm32"))]
mod head;
#[cfg(not(target_arch = "wasm32"))]
mod log;
#[cfg(not(target_arch = "wasm32"))]
mod open;
#[cfg(not(target_arch = "wasm32"))]
mod pictures;
#[cfg(not(target_arch = "wasm32"))]
mod program;
#[cfg(not(target_arch = "wasm32"))]
mod run;
#[cfg(not(target_arch = "wasm32"))]
mod stills;
#[cfg(not(target_arch = "wasm32"))]
mod timed;

pub use clip::{MAX_PIXELS, PICTURE_RATE, Source, Video, shown_size};
#[cfg(not(target_arch = "wasm32"))]
pub use encode::{Codec, encode, encode_until};
pub use feed::{Feed, Queue};
pub use frames::{Frame, Frames, Picture};
#[cfg(not(target_arch = "wasm32"))]
pub use pictures::{Choice, Offer, PICTURES, find_pictures, find_some_pictures, is_picture};
#[cfg(not(target_arch = "wasm32"))]
pub use program::find_ffmpeg;
#[cfg(not(target_arch = "wasm32"))]
pub use run::Stop;
#[cfg(not(target_arch = "wasm32"))]
pub use timed::{Timed, encode_timed};
pub use times::{Ratio, Times};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum VideoError {
    #[error(
        "ffmpeg was not found. Put it beside this program, install it, or set TRACKER_FFMPEG to its path."
    )]
    NoFfmpeg,
    #[error("There is no file at {0}.")]
    NoFile(String),
    #[error("This file has no video that can be read. {0}")]
    Unreadable(String),
    /// About numbered pictures, in a sentence of its own.
    #[error("{0}")]
    Pictures(String),
    #[error("ffmpeg stopped early. {0}")]
    Stopped(String),
    /// Somebody asked for it, with a `Stop`.
    #[error("This was stopped before it had finished.")]
    Cancelled,
    #[error("Could not write the video. {0}")]
    Unwritable(String),
    #[error("Could not run ffmpeg: {0}")]
    Io(#[from] std::io::Error),
    /// Only from a [`Feed`]. Ask again once another picture has been handed over.
    #[error("The next picture has not been decoded yet.")]
    NotYet,
}
