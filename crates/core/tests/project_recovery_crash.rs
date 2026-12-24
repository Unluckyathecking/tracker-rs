//! Recovery after a program that really is stopped from outside. It has a file of
//! its own because starting programs beside other tests can hold on to their locks.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use tracker_core::project::{Clip, Project, WorkingCopy, recoverable};

const FOLDER: &str = "TRACKER_TEST_RECOVERY";
const READY: &str = "the copy is written";

fn work() -> Project {
    Project::new(Clip {
        name: "throw.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    })
}

#[test]
fn a_program_that_is_killed_leaves_its_work_to_the_next_one() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        // This is the other program.
        let mut window = WorkingCopy::new(folder.as_ref()).unwrap();
        window.keep(&work()).unwrap();
        println!("\n{READY}");
        std::thread::sleep(std::time::Duration::from_secs(60));
        return;
    }
    let folder = std::env::temp_dir().join(format!("recovery-killed-{}", std::process::id()));
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("a_program_that_is_killed_leaves_its_work_to_the_next_one")
        .env(FOLDER, &folder)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap() == READY));
    let while_open = recoverable(&folder).unwrap().copies.len();
    other.kill().unwrap();
    other.wait().unwrap();
    let mut found = recoverable(&folder).unwrap().copies;
    assert_eq!((while_open, found.len()), (0, 1));
    let (project, copy) = found.remove(0).open().unwrap();
    copy.discard().unwrap();
    std::fs::remove_dir(&folder).unwrap();
    assert_eq!(project, work());
}
