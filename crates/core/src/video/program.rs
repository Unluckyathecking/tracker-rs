//! Finding and starting ffmpeg.

use super::VideoError;
use std::env;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NAME: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};

/// Apps opened from the Finder do not see the shell's PATH.
const USUAL_PLACES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

/// The one named by `TRACKER_FFMPEG`, then beside this program, then installed.
pub fn find_ffmpeg() -> Result<PathBuf, VideoError> {
    let named = env::var_os("TRACKER_FFMPEG").map(PathBuf::from);
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(NAME)));
    let path = env::var_os("PATH").unwrap_or_default();
    let installed = env::split_paths(&path)
        .chain(USUAL_PLACES.map(PathBuf::from))
        .map(|dir| dir.join(NAME));
    named
        .into_iter()
        .chain(beside)
        .chain(installed)
        .find(|p| p.is_file())
        .ok_or(VideoError::NoFfmpeg)
}

/// ffmpeg with quiet, script-friendly settings and no console window.
pub fn command() -> Result<Command, VideoError> {
    let mut command = Command::new(find_ffmpeg()?);
    command
        .args(["-hide_banner", "-nostdin", "-nostats"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(command)
}
