//! Some installers put a small program in front of ffmpeg that starts the real
//! one. Stopping the small one leaves the other running, with the clip open.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tracker_core::demo;
use tracker_core::video::{Picture, Video, find_ffmpeg};

const FOLDER: &str = "LAUNCHER_TEST_FOLDER";

/// Starts ffmpeg as a separate process, which does something more before it
/// finishes, and notes when each one begins and ends.
fn write_launcher(path: &Path, more: &str) {
    let real = find_ffmpeg().unwrap();
    let script = format!(
        "#!/bin/sh\n\
         log=\"${FOLDER}/log\"\n\
         echo began >> \"$log\"\n\
         exec 3<&0\n\
         ( \"{}\" \"$@\"; code=$?; {more}; echo ended >> \"$log\"; exit $code ) <&3 &\n\
         wait $!\n",
        real.display()
    );
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Run part of the test called `name` with a launcher in front of ffmpeg. It takes
/// another process, as that is the only way to give it another ffmpeg.
fn behind_a_launcher(name: &str, more: &str, part: impl Fn(&Path, &Video)) {
    if let Some(folder) = std::env::var_os(FOLDER) {
        let folder = Path::new(&folder);
        let path = folder.join("a.mp4");
        demo::write(&path).unwrap();
        return part(folder, &Video::open(&path).unwrap());
    }
    let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let launcher = folder.join("ffmpeg");
    write_launcher(&launcher, more);
    let output = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact"])
        .env(FOLDER, &folder)
        .env("TRACKER_FFMPEG", &launcher)
        .output()
        .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
fn ffmpeg_behind_a_launcher_has_finished_once_the_pictures_are_dropped() {
    let name = "ffmpeg_behind_a_launcher_has_finished_once_the_pictures_are_dropped";
    behind_a_launcher(name, "sleep 0.3", |folder, video| {
        let still_running = || {
            let log = fs::read_to_string(folder.join("log")).unwrap();
            log.matches("began").count() - log.matches("ended").count()
        };
        assert_eq!(still_running(), 0);
        // From the start, and from part way, which may start ffmpeg twice.
        for start in [0, 20] {
            let mut frames = video.frames(start, Picture::Yuv).unwrap();
            assert_eq!(frames.next().unwrap().unwrap().index, start);
            drop(frames);
            assert_eq!(still_running(), 0, "from frame {start}");
        }
    });
}

/// As when the clip is on a network drive that has stopped answering.
#[test]
fn an_ffmpeg_that_will_not_end_is_not_waited_for_long() {
    let name = "an_ffmpeg_that_will_not_end_is_not_waited_for_long";
    // Only when decoding pictures. It keeps both pipes open and writes to neither.
    let stall = "case \"$*\" in *\"-f rawvideo -\") sleep 60;; esac";
    behind_a_launcher(name, stall, |_, video| {
        // After one picture there are more to hand over. After the last, the
        // reader is waiting for one that never comes.
        for taken in [1, demo::FRAMES] {
            let mut frames = video.frames(0, Picture::Yuv).unwrap();
            assert_eq!(frames.by_ref().take(taken).count(), taken);
            let began = Instant::now();
            drop(frames);
            let waited = began.elapsed();
            assert!(waited < Duration::from_secs(10), "{taken}: {waited:?}");
        }
    });
}
