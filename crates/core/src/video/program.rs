//! Finding and starting ffmpeg.

use super::run::{Running, Stop, everything};
use super::{MAX_PIXELS, VideoError};
use std::env;
use std::ffi::OsStr;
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
    // A bare name found here would be looked up again elsewhere when it is started.
    let named = env::var_os("TRACKER_FFMPEG").and_then(|p| std::path::absolute(p).ok());
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(NAME)));
    let path = env::var_os("PATH").unwrap_or_default();
    let installed = folders(&path).map(|dir| dir.join(NAME));
    named
        .into_iter()
        .chain(beside)
        .chain(installed)
        .find(|p| p.is_file())
        .ok_or(VideoError::NoFfmpeg)
}

/// Folders to search. An empty or relative entry in PATH depends on the folder the
/// program was started from, so those are left out.
fn folders(path: &OsStr) -> impl Iterator<Item = PathBuf> {
    env::split_paths(path)
        .chain(USUAL_PLACES.map(PathBuf::from))
        .filter(|dir| dir.is_absolute())
}

/// Formats that hold their own pictures. Playlists and scripts such as `concat`,
/// `hls` and `dash` are left out, because they make ffmpeg open other files or
/// addresses, and it recognises them by content whatever the file is called.
const FORMATS: &str = "mov,mp4,matroska,webm,avi,mpegts,mpeg,asf,flv,ogg,gif";

/// Name the file to read. Everything that opens a user's file goes through here.
pub fn read_from(command: &mut Command, path: &Path) -> std::io::Result<()> {
    command
        .args(["-protocol_whitelist", "file"])
        // Refused before ffmpeg makes room for them.
        .args(["-max_pixels", &MAX_PIXELS.to_string()])
        .args(["-format_whitelist", FORMATS, "-i"])
        // A bare name such as `-y.mp4` or `a:b.mp4` would be read as something else.
        .arg(std::path::absolute(path)?);
    Ok(())
}

/// Read pictures that the program hands over one after another. `decoder` is for whole
/// files, or `None` if they are bare pixels.
pub fn command_for_pictures(decoder: Option<&str>) -> Result<Command, VideoError> {
    let mut command = command()?;
    command
        .args(["-loglevel", "info", "-copyts"])
        .args(["-protocol_whitelist", "pipe"])
        .args(["-max_pixels", &MAX_PIXELS.to_string()])
        // Or damaged pictures would be joined to the ones after them.
        .args(["-fflags", "+noparse+nofillin"])
        // The program turns them itself, as older versions do not.
        .arg("-noautorotate");
    if let Some(decoder) = decoder {
        command.args(["-c:v", decoder]);
        // Or half a photo would pass for a whole one. The others refuse one anyway, and
        // take odd notes in a sound file for damage.
        if decoder == "mjpeg" {
            command.args(["-err_detect", "explode"]);
        }
    }
    command
        .args(["-f", "matroska", "-i", "pipe:0"])
        // However many are damaged.
        .args(["-max_error_rate", "1"]);
    Ok(command)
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
pub fn every_frame_once(command: &mut Command, stop: &Stop) -> Result<(), VideoError> {
    static RENAMED: OnceLock<bool> = OnceLock::new();
    let renamed = match RENAMED.get() {
        Some(renamed) => *renamed,
        None => {
            let help = self::command()
                .and_then(|mut c| Running::start(c.args(["-h", "long"]), stop, everything))
                .and_then(Running::finish);
            let renamed = match help {
                Ok(help) => String::from_utf8_lossy(&help.stdout).contains("-fps_mode"),
                Err(VideoError::Cancelled) => return Err(VideoError::Cancelled),
                // If it will not even start, running it for real will tell the user why.
                Err(_) => true,
            };
            *RENAMED.get_or_init(|| renamed)
        }
    };
    let option = if renamed { "-fps_mode" } else { "-vsync" };
    command.args([option, "passthrough"]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_paths_are_searched() {
        let here = env::temp_dir();
        let path = env::join_paths(["", ".", "bin"].map(PathBuf::from).iter().chain([&here]));
        let found: Vec<_> = folders(&path.unwrap()).collect();
        assert_eq!(found[0], here);
        assert!(found.iter().all(|dir| dir.is_absolute()));
    }
}
