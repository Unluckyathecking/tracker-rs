//! Finding and starting ffmpeg.

use super::VideoError;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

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

/// Formats that hold their own pictures. Playlists and scripts such as `concat`,
/// `hls` and `dash` are left out, because they make ffmpeg open other files or
/// addresses, and it recognises them by content whatever the file is called.
const FORMATS: &str = "mov,mp4,matroska,webm,avi,mpegts,mpeg,asf,flv,ogg,gif";

/// Larger pictures are refused, by ffmpeg before it makes room for them.
pub const MAX_PIXELS: usize = 1 << 26;

/// Name the file to read. Everything that opens a user's file goes through here.
pub fn read_from(command: &mut Command, path: &Path) -> std::io::Result<()> {
    command
        .args(["-protocol_whitelist", "file"])
        .args(["-max_pixels", &MAX_PIXELS.to_string()])
        .args(["-format_whitelist", FORMATS, "-i"])
        // A bare name such as `-y.mp4` or `a:b.mp4` would be read as something else.
        .arg(std::path::absolute(path)?);
    Ok(())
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

/// Have each frame passed on once, whatever its time. ffmpeg 5.1 renamed the
/// option for this, and 9.0 dropped the old name.
pub fn every_frame_once(command: &mut Command) {
    static RENAMED: OnceLock<bool> = OnceLock::new();
    let renamed = RENAMED.get_or_init(|| {
        self::command()
            .and_then(|mut c| Ok(c.args(["-hide_banner", "-h", "long"]).output()?))
            // If it will not even start, running it for real will tell the user why.
            .map_or(true, |help| {
                String::from_utf8_lossy(&help.stdout).contains("-fps_mode")
            })
    });
    let option = if *renamed { "-fps_mode" } else { "-vsync" };
    command.args([option, "passthrough"]);
}
