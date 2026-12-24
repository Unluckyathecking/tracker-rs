//! Reading video through a separate `ffmpeg` process.

mod decode;
mod encode;
mod log;
mod open;
mod program;

pub use decode::{Frame, Frames, Picture};
pub use encode::{Codec, encode};
pub use open::Video;
pub use program::find_ffmpeg;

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
    #[error("ffmpeg stopped early. {0}")]
    Stopped(String),
    #[error("Could not write the video. {0}")]
    Unwritable(String),
    #[error("Could not run ffmpeg: {0}")]
    Io(#[from] std::io::Error),
}
