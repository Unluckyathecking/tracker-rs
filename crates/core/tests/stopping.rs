//! Stopping the opening or writing of a video leaves no ffmpeg running.
//!
//! This program takes the place of ffmpeg, answers as it would for a VP8 file without
//! times, which takes every stage there is, and hangs at the stage it is told to.
//! Only another process can be given another ffmpeg, so each case runs in its own.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use std::{env, fs, iter};
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, Stop, Video, VideoError, encode_until, find_ffmpeg};

const CASE: &str = "STOPPING_CASE";
const FOLDER: &str = "STOPPING_FOLDER";
const HANG_AT: &str = "STOPPING_HANG_AT";
const HOW: &str = "STOPPING_HOW";
const REAL: &str = "STOPPING_REAL";
/// How the system's list of processes shows this program, whose name ends in a number.
const NAME: &str = "stopping";

/// What opening does, in order.
const OPENING: [&str; 5] = ["first", "times", "hidden", "help", "decode"];
const WRITING: [&str; 2] = ["help", "encode"];

/// The ways to hang. The last two are launchers, which start another process that goes
/// on by itself: one that writes until it cannot, and one that will not end.
const HANGS: [&str; 3] = ["alone", "writing", "stuck"];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "-hide_banner") {
        return pretend(&args.join(" "));
    }
    if let Ok(case) = env::var(CASE) {
        run_case(&case);
        return ExitCode::SUCCESS;
    }
    let stages = OPENING.iter().chain(&["encode"]);
    let during = stages.flat_map(|stage| HANGS.map(|how| (format!("during {stage}"), how)));
    let others = ["before", "after"].map(|case| (case.to_owned(), "alone"));
    let failed = during
        .chain(others)
        .filter(|(case, how)| !passes(case, how))
        .count();
    let failed = failed + usize::from(cfg!(unix) && !passes("real", "launcher"));
    ExitCode::from(u8::from(failed > 0))
}

fn passes(case: &str, how: &str) -> bool {
    let name = format!("{}-{case}-{how}", std::process::id()).replace(' ', "-");
    let folder = env::temp_dir().join(format!("tracker-stopping-{name}"));
    fs::create_dir_all(&folder).unwrap();
    let program = env::current_exe().unwrap();
    let real = find_ffmpeg().expect("this test needs ffmpeg");
    let used = if case == "real" {
        folder.join("launcher")
    } else {
        program.clone()
    };
    let ran = Command::new(&program)
        .env(CASE, case)
        .env(FOLDER, &folder)
        .env(HOW, how)
        .env(HANG_AT, case.strip_prefix("during ").unwrap_or_default())
        .env(REAL, real)
        .env("TRACKER_FFMPEG", used)
        .status()
        .unwrap();
    let _ = fs::remove_dir_all(&folder);
    let result = if ran.success() { "ok" } else { "FAILED" };
    println!("test stopped {case}, {how} ... {result}");
    ran.success()
}

fn folder() -> PathBuf {
    PathBuf::from(env::var_os(FOLDER).unwrap())
}

/// The stages begun, in order, with the process that did each.
fn begun() -> Vec<(String, u32)> {
    let mut names: Vec<(u128, String, u32)> = fs::read_dir(folder())
        .unwrap()
        .filter_map(|entry| {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let mut parts = name.split('.');
            let (time, stage, id) = (parts.next()?, parts.next()?, parts.next()?);
            Some((time.parse().ok()?, stage.to_owned(), id.parse().ok()?))
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|(_, stage, id)| (stage, id))
        .collect()
}

fn note_beginning(stage: &str) {
    let time = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let name = format!("{time}.{stage}.{}", std::process::id());
    fs::write(folder().join(name), "").unwrap();
}

/// Stand in for ffmpeg.
fn pretend(args: &str) -> ExitCode {
    let how = env::var(HOW).unwrap();
    if env::var_os("STOPPING_LAUNCHED").is_some() {
        note_beginning("launched");
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(60) {
            if how == "writing" && writeln!(std::io::stdout(), "0").is_err() {
                break;
            }
            sleep(Duration::from_millis(5));
        }
        return ExitCode::FAILURE;
    }
    let stage = match args {
        _ if args.contains("-h long") => "help",
        _ if args.contains("pipe:0") => "encode",
        _ if args.contains("-frames:v 1") => "first",
        _ if args.contains("wrapped_avframe") => "decode",
        _ if args.contains("framecrc") => "times",
        _ => "hidden",
    };
    note_beginning(stage);
    if env::var(HANG_AT).unwrap() == stage {
        if how == "alone" {
            sleep(Duration::from_secs(60));
        } else {
            let mut real = Command::new(env::current_exe().unwrap());
            let real = real.args(env::args().skip(1)).env("STOPPING_LAUNCHED", "1");
            let _ = real.status();
        }
        return ExitCode::FAILURE;
    }
    answer(stage);
    ExitCode::SUCCESS
}

/// Two pictures, and a third that is hidden.
fn answer(stage: &str) {
    let tag = "[Parsed_showinfo_0 @ 0x1]";
    let picture = "fmt:yuv420p sar:1/1 s:64x48 i:P iskey:1 type:I";
    match stage {
        "help" => println!("-fps_mode"),
        "first" => eprintln!("{tag} n:   0 pts:      0 pts_time:0 {picture}"),
        "times" => {
            println!("#tb 0: 1/30\n#codec_id 0: vp8");
            let unknown = i64::MIN;
            // The last is so long that reading them all takes until ffmpeg ends.
            for size in [2, 2, u64::MAX >> 1] {
                println!("0, 0, {unknown}, 1, {size}, 0x0");
            }
        }
        "hidden" => std::io::stdout()
            .write_all(&[0x10, 0, 0x01, 0, 0x11, 0])
            .unwrap(),
        "decode" => {
            eprintln!("{tag} config in time_base: 1/30, frame_rate: 30/1");
            (0..2).for_each(|n| eprintln!("{tag} n: {n} pts: {n} pts_time:0 {picture}"));
        }
        _ => {
            let read = std::io::stdin().read_to_end(&mut Vec::new());
            assert!(read.unwrap() > 0);
        }
    }
}

fn run_case(case: &str) {
    match case {
        "before" => stopped_before(),
        "after" => stopped_after(),
        #[cfg(unix)]
        "real" => stopped_writing_for_real(),
        _ => stopped_during(case.strip_prefix("during ").unwrap()),
    }
}

fn open(stop: &Stop) -> Result<Video, VideoError> {
    // Any file will do, as nothing reads it.
    Video::open_until(&env::current_exe().unwrap(), stop)
}

fn write(count: usize, stop: &Stop) -> Result<(), VideoError> {
    // More than fits in a pipe.
    let picture = Yuv::new(640, 480, vec![90; Yuv::byte_len(640, 480)]).unwrap();
    let pictures = iter::repeat_n(picture, count);
    let path = folder().join("written.mkv");
    encode_until(&path, 30.0, Codec::Lossless, None, pictures, stop)
}

fn was_cancelled<T>(result: Result<T, VideoError>) -> bool {
    matches!(result, Err(VideoError::Cancelled))
}

fn stopped_before() {
    let stop = Stop::default();
    stop.clone().stop();
    assert!(was_cancelled(open(&stop)));
    assert!(was_cancelled(write(1, &stop)));
    assert_eq!(begun(), []);
}

fn stopped_after() {
    let stop = Stop::default();
    let video = open(&stop).unwrap();
    write(3, &stop).unwrap();
    stop.stop();
    stop.stop();
    assert_eq!((video.frame_count(), video.width), (2, 64));
    let begun = begun();
    let stages: Vec<&str> = begun.iter().map(|(stage, _)| stage.as_str()).collect();
    // What the help says is remembered.
    assert_eq!(stages, [&OPENING[..], &["encode"]].concat());
    assert!(begun.iter().all(|(_, id)| !is_running(*id, NAME)));
    assert!(was_cancelled(open(&stop)));
    assert_eq!(self::begun().len(), begun.len());
}

/// The real ffmpeg prints nothing while it writes a file, so behind a launcher it can
/// only tell from its input that nobody wants it any more.
#[cfg(unix)]
fn stopped_writing_for_real() {
    use std::os::unix::fs::PermissionsExt;
    let launcher = folder().join("launcher");
    // The shell would give a process in the background an empty input.
    let script = format!(
        "#!/bin/sh\nexec 3<&0\n\"${REAL}\" \"$@\" <&3 &\n\
         : > \"${FOLDER}/1.real.$!\"\nwait $!\n"
    );
    fs::write(&launcher, script).unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
    let stop = Stop::default();
    let working = spawn({
        let stop = stop.clone();
        move || write(1_000_000, &stop)
    });
    let written = folder().join("written.mkv");
    let began = Instant::now();
    while fs::metadata(&written).map_or(0, |file| file.len()) == 0 {
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", begun());
        assert!(!working.is_finished(), "{:?}", working.join());
        sleep(Duration::from_millis(5));
    }
    stop.stop();
    assert!(was_cancelled(working.join().unwrap()));
    let begun = begun();
    assert!(!begun.is_empty());
    let ended = Instant::now();
    while begun.iter().any(|(_, id)| is_running(*id, "ffmpeg")) {
        assert!(ended.elapsed() < Duration::from_secs(5), "{begun:?}");
        sleep(Duration::from_millis(5));
    }
}

fn stopped_during(stage: &str) {
    let how = env::var(HOW).unwrap();
    let writing = stage == "encode";
    let stop = Stop::default();
    let working = spawn({
        let stop = stop.clone();
        move || match writing {
            true => write(1000, &stop),
            false => open(&stop).map(|_| ()),
        }
    });
    let last = if how == "alone" { stage } else { "launched" };
    let began = Instant::now();
    while begun().last().is_none_or(|(stage, _)| stage != last) {
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", begun());
        assert!(!working.is_finished(), "{:?}", working.join());
        sleep(Duration::from_millis(5));
    }
    // By now it is stuck, handing over a picture if it is writing.
    sleep(Duration::from_millis(200));
    let began = Instant::now();
    stop.stop();
    stop.stop();
    let result = working.join().unwrap();
    let waited = began.elapsed();
    assert!(was_cancelled(result), "it finished by itself");

    let mut begun = begun();
    if how == "stuck" {
        // It is given up on, and everything else is still dealt with.
        let (_, id) = begun.pop().unwrap();
        assert!(is_running(id, NAME));
        assert!(waited < Duration::from_secs(4), "{waited:?}");
        end(id);
    } else {
        assert!(waited < Duration::from_millis(1500), "{waited:?}");
    }
    for (stage, id) in &begun {
        // The system collects what a launcher started, and may take a moment.
        let patience = Duration::from_secs(u64::from(stage == "launched"));
        let ended = Instant::now();
        while is_running(*id, NAME) {
            assert!(ended.elapsed() < patience, "{stage} is still running");
            sleep(Duration::from_millis(5));
        }
    }
    let order = if writing { &WRITING[..] } else { &OPENING[..] };
    let stages = begun.iter().map(|(stage, _)| stage.as_str());
    let expected = order.iter().copied().take_while(|s| *s != stage);
    let expected = expected
        .chain([stage])
        .chain((how == "writing").then_some("launched"));
    assert!(stages.eq(expected), "{begun:?}");
}

/// Or has finished without being collected. A number may since have been given to
/// another program, so the name has to match too.
fn is_running(id: u32, name: &str) -> bool {
    let id = id.to_string();
    let mut command = if cfg!(windows) {
        let mut command = Command::new("tasklist");
        command.args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {id}")]);
        command
    } else {
        let mut command = Command::new("ps");
        command.args(["-o", "comm=", "-p", &id]);
        command
    };
    let output = command.stderr(Stdio::inherit()).output().unwrap();
    String::from_utf8_lossy(&output.stdout).contains(name)
}

fn end(id: u32) {
    let id = id.to_string();
    let ended = if cfg!(windows) {
        Command::new("taskkill").args(["/F", "/PID", &id]).status()
    } else {
        Command::new("kill").arg(&id).status()
    };
    assert!(ended.unwrap().success());
}
