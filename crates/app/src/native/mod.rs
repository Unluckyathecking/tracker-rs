//! What only a program on a computer can do: run ffmpeg, use threads and files.

mod engine;
mod files;
mod follow;
mod open;
mod shell;
mod show;

pub use engine::Native;
pub use shell::Shell;
