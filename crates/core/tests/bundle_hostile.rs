//! Files made to look like a project with its video by someone who means harm, and
//! damaged ones.

use std::io::{Cursor, Write};
use tracker_core::archive::ArchiveError;
use tracker_core::project::{Bundle, BundleError, Clip, Project, ProjectError};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const FILM: &[u8] = b"0123456789";

fn project() -> Vec<u8> {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    Project::new(clip).to_bytes().unwrap()
}

fn zipped(files: &[(&str, &[u8])], method: CompressionMethod) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, bytes) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A project and one other file.
fn with(name: &str, bytes: &[u8]) -> Vec<u8> {
    let files = [("project.json", &project()[..]), (name, bytes)];
    zipped(&files, CompressionMethod::Deflated)
}

fn open(zip: Vec<u8>) -> Result<Bundle<Cursor<Vec<u8>>>, BundleError> {
    Bundle::read(Cursor::new(zip))
}

fn refusal(zip: Vec<u8>) -> BundleError {
    let why = open(zip).err().expect("it was opened");
    let said = why.to_string();
    assert!(
        !said.contains(char::is_control) && said.len() < 400,
        "{said:?}"
    );
    why
}

fn is_refused(why: &BundleError) -> bool {
    matches!(why, BundleError::Archive(ArchiveError::Refused(_)))
}

fn copied(bundle: &mut Bundle<Cursor<Vec<u8>>>) -> (Vec<u8>, Result<(), BundleError>) {
    let mut video = Vec::new();
    let done = bundle.copy_video(&mut video, &|_| true);
    (video, done)
}

/// Where the last file is in the list at the end of a zip.
fn last_entry(zip: &[u8]) -> usize {
    let entry = zip.windows(4).rposition(|four| four == b"PK\x01\x02");
    entry.unwrap()
}

/// Change how large the last file claims to be, 20 bytes into its entry while packed
/// and 24 once unpacked.
fn claiming(mut zip: Vec<u8>, at: usize, size: usize) -> Vec<u8> {
    let start = last_entry(&zip) + at;
    let size = u32::try_from(size).unwrap().to_le_bytes();
    zip[start..start + 4].copy_from_slice(&size);
    zip
}

#[test]
fn either_order_and_any_plain_name_will_do() {
    let project = project();
    let mut files = [("project.json", &project[..]), ("anything", FILM)];
    for _ in 0..2 {
        let mut bundle = open(zipped(&files, CompressionMethod::Deflated)).unwrap();
        assert_eq!(bundle.project().clip.name, "a.mp4");
        let (video, done) = copied(&mut bundle);
        done.unwrap();
        assert_eq!(video, FILM);
        files.reverse();
    }
}

#[test]
fn anything_but_one_project_and_one_video_is_something_else() {
    let project = project();
    let ours = ("project.json", &project[..]);
    let others: [&[(&str, &[u8])]; 6] = [
        &[],
        &[ours],
        &[("a.mp4", FILM)],
        &[("a.mp4", FILM), ("b.mp4", FILM)],
        &[ours, ("a.mp4", FILM), ("notes.txt", b"")],
        &[("folder/project.json", &project), ("folder/a.mp4", FILM)],
    ];
    for files in others {
        let why = refusal(zipped(files, CompressionMethod::Deflated));
        assert!(matches!(why, BundleError::SomethingElse), "{why}");
    }
}

#[test]
fn names_that_lead_out_are_refused() {
    for name in [
        "../a.mp4",
        "videos/../../a.mp4",
        "videos/../a.mp4",
        "/a.mp4",
        "C:/a.mp4",
        "..\\..\\a.mp4",
    ] {
        let why = refusal(with(name, FILM));
        assert!(is_refused(&why), "{name}: {why}");
    }
}

#[test]
fn links_locked_files_and_twins_are_refused() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.start_file("project.json", options).unwrap();
    zip.write_all(&project()).unwrap();
    zip.add_symlink("a.mp4", "/etc/passwd", options).unwrap();
    let why = refusal(zip.finish().unwrap().into_inner());
    assert!(is_refused(&why) && why.to_string().contains("link"));

    // The lowest bit of the flags, 8 bytes into an entry, says it is locked.
    let mut locked = with("a.mp4", FILM);
    let entry = last_entry(&locked);
    locked[entry + 8] |= 1;
    let why = refusal(locked);
    assert!(is_refused(&why) && why.to_string().contains("password"));

    // Both files say that they are the project. Names of the same length change
    // nothing else.
    let mut twins = with("project.jsox", FILM);
    let last = twins.windows(4).rposition(|four| four == b"jsox").unwrap();
    twins[last + 3] = b'n';
    assert!(is_refused(&refusal(twins)));
}

#[test]
fn a_zip_that_unpacks_to_too_much_is_refused() {
    let why = refusal(with("a.mp4", &vec![0; 8 << 20]));
    assert!(is_refused(&why), "{why}");
    let names: Vec<String> = (0..1001).map(|n| format!("{n}.txt")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let why = refusal(zipped(&files, CompressionMethod::Stored));
    assert!(is_refused(&why), "{why}");
    // More than there is, and then only more than there is room for beside the rest.
    let zip = with("a.mp4", FILM);
    for packed in [zip.len() + 1, zip.len() - 1] {
        let why = refusal(claiming(zip.clone(), 20, packed));
        assert!(is_refused(&why), "{why}");
    }
}

/// None of them is too large by itself, or shrinks too much.
#[test]
fn files_that_are_too_large_together_are_refused() {
    let files = ["a", "b", "c"].map(|name| (name, FILM));
    let mut zip = zipped(&files, CompressionMethod::Deflated);
    let entries: Vec<usize> = (0..zip.len() - 4)
        .filter(|at| zip[*at..].starts_with(b"PK\x01\x02"))
        .collect();
    assert_eq!(entries.len(), 3);
    for at in entries {
        zip[at + 20..at + 24].copy_from_slice(&(22_u32 << 20).to_le_bytes());
        zip[at + 24..at + 28].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
    }
    // Bytes in front of a zip make room for the claims.
    let why = refusal([vec![b'x'; 70 << 20], zip].concat());
    assert!(
        is_refused(&why) && why.to_string().contains("8 GB"),
        "{why}"
    );
}

/// It is read before anything in it can be checked.
#[test]
fn a_list_of_files_that_is_too_long_is_not_read() {
    let names: Vec<String> = (100..400).map(|n| format!("{n}").repeat(20_000)).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let why = refusal(zipped(&files, CompressionMethod::Stored));
    let is_damaged = matches!(why, BundleError::Archive(ArchiveError::Damaged(_)));
    assert!(is_damaged, "{why}");
}

/// What it says is what is checked against the free space on the disk.
#[test]
fn no_more_is_written_than_the_file_says_it_has() {
    for claimed in [5, 0] {
        let mut bundle = open(claiming(with("a.mp4", FILM), 24, claimed)).unwrap();
        assert_eq!(bundle.video_size().unwrap(), claimed as u64);
        let (video, done) = copied(&mut bundle);
        assert!(done.is_err());
        assert!(video.len() <= claimed, "{} were written", video.len());
    }
    let mut bundle = open(claiming(with("a.mp4", FILM), 24, 11)).unwrap();
    assert!(copied(&mut bundle).1.is_err());
}

#[test]
fn copying_stops_when_a_video_grows_too_much() {
    let zip = with("a.mp4", &vec![0; 64 << 20]);
    // Bytes in front of a zip belong to no file, so there is room for a false claim.
    let padded = [vec![b'x'; 1 << 20], claiming(zip, 20, 400 << 10)].concat();
    let (video, done) = copied(&mut open(padded).unwrap());
    assert!(is_refused(&done.unwrap_err()));
    assert!(video.len() < 16 << 20, "{} were written", video.len());
}

/// Its text can shrink a lot, and it is read into memory.
#[test]
fn a_project_that_is_no_project_is_refused() {
    let zip = |project: &[u8]| {
        let files = [("project.json", project), ("a.mp4", FILM)];
        zipped(&files, CompressionMethod::Deflated)
    };
    let newer = String::from_utf8(project()).unwrap();
    let newer = newer.replace("\"version\":1", "\"version\":999");
    let why = refusal(zip(newer.as_bytes()));
    assert!(matches!(why, BundleError::Project(ProjectError::Newer)));
    for text in [&b""[..], b"{}", b"PK\x03\x04", &[0xff; 100]] {
        let why = refusal(zip(text));
        assert!(matches!(
            why,
            BundleError::Project(ProjectError::Damaged(_))
        ));
    }
}

/// Neither a panic nor a video that is not the one that was put in.
#[test]
fn a_damaged_file_is_never_taken_for_a_whole_one() {
    let project = project();
    let files = [("project.json", &project[..]), ("a.mp4", FILM)];
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        let whole = zipped(&files, method);
        for length in 0..whole.len() {
            assert!(open(whole[..length].to_vec()).is_err(), "{length}");
        }
        for at in 0..whole.len() {
            for flip in [0xff, 0x01, 0x80] {
                let mut bytes = whole.clone();
                bytes[at] ^= flip;
                let Ok(mut bundle) = open(bytes) else {
                    continue;
                };
                if let (video, Ok(())) = copied(&mut bundle) {
                    assert_eq!(video, FILM, "byte {at}");
                }
            }
        }
    }
}
