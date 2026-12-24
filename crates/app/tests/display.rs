//! What the program does on Linux when there is nothing to show its window on.
#![cfg(target_os = "linux")]

use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::NAME;

/// Far more than it takes to find no display.
const LONGEST: Duration = Duration::from_secs(60);

/// Start the program with only these displays, and check that it ends with a plain
/// sentence after it looked for X11.
fn cannot_open(displays: &[(&str, &str)]) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_tracker-app"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .envs(displays.iter().copied())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while program.try_wait().unwrap().is_none() {
        if start.elapsed() > LONGEST {
            program.kill().unwrap();
            panic!("it neither opened a window nor ended");
        }
        sleep(Duration::from_millis(50));
    }
    let output = program.wait_with_output().unwrap();
    let said = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.starts_with(&format!("{NAME} cannot open its window")),
        "{said}"
    );
    assert!(said.contains("XWayland"), "{said}");
    assert!(!said.contains("panicked"), "{said}");
    // The second is what a computer without X11's own libraries gives.
    let looked_for_x11 = [
        "Failed to open connection to X server",
        "Failed to load one of xlib's shared libraries",
    ];
    assert!(
        looked_for_x11.iter().any(|why| said.contains(why)),
        "{said}"
    );
}

#[test]
fn without_a_display_it_says_what_is_missing() {
    cannot_open(&[]);
}

/// Wayland's graphics are not built in, so a window there could not be drawn.
#[test]
fn it_asks_for_x11_even_if_there_is_wayland() {
    cannot_open(&[("WAYLAND_DISPLAY", "nowhere"), ("DISPLAY", ":987")]);
}
