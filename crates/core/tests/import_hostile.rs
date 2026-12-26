//! Files made to look like Tracker's by someone who means harm, or damaged ones.

mod trk;

use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::time::{Duration, Instant};
use tracker_core::import::tracker::{Archive, MAX_BYTES, read};
use tracker_core::import::{self, ImportError};
use trk::{FRAMES, TRK, changed, video};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn why(text: &str) -> ImportError {
    let opened = read(text.as_bytes());
    let made = opened.and_then(|opened| opened.project(&video((640, 480), FRAMES, 30)));
    let why = made.expect_err(&text[..text.len().min(300)]);
    let said = why.to_string();
    assert!(
        !said.contains(char::is_control) && said.len() < 400,
        "{said:?}"
    );
    why
}

#[test]
fn document_types_are_refused() {
    for kind in [
        "<!DOCTYPE object>",
        "<!DOCTYPE object SYSTEM \"http://example.com/osp10.dtd\">",
        "<!DOCTYPE object [<!ENTITY a SYSTEM \"file:///etc/passwd\">]>",
        "<!DOCTYPE object [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]>",
    ] {
        let text = changed(
            "<object class=\"org.opensourcephysics.cabrillo.tracker.TrackerPanel\"",
            &format!("{kind}<object class=\"org.opensourcephysics.cabrillo.tracker.TrackerPanel\""),
        );
        assert!(matches!(why(&text), ImportError::Refused(_)), "{kind}");
    }
    let entity = why(&changed(">Ball<", ">&ball;<"));
    assert!(matches!(entity, ImportError::Damaged(_)), "{entity}");
}

#[test]
fn xml_that_costs_too_much_is_refused_quickly() {
    let began = Instant::now();
    let deep = format!(
        "{}{}",
        "<object>".repeat(1_000_000),
        "</object>".repeat(1_000_000)
    );
    assert!(matches!(why(&deep), ImportError::Refused(_)));
    let wide = changed(
        "<property name=\"tracks\"",
        &format!("{}<property name=\"tracks\"", "<a/>".repeat(1_100_000)),
    );
    assert!(matches!(why(&wide), ImportError::Refused(_)));
    let attributes: String = (0..60_000).map(|n| format!(" a{n}=\"\"")).collect();
    let long = changed(
        "<property name=\"tracks\"",
        &format!("<a{attributes}/><property name=\"tracks\"").repeat(8),
    );
    assert!(matches!(why(&long), ImportError::Damaged(_)));
    let large = format!("{TRK}{}", " ".repeat(MAX_BYTES));
    assert!(matches!(why(&large), ImportError::Refused(_)));
    let open = "<!--".repeat(1_000_000);
    assert!(matches!(why(&open), ImportError::Damaged(_)));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
}

/// The parser copies every namespace in force into each part that declares one.
#[test]
fn namespaces_are_refused_but_the_word_is_not() {
    let declared = |level: usize| -> String {
        (0..30)
            .map(|n| format!(" xmlns:a{level}b{n}=\"u\""))
            .collect()
    };
    let nested: String = (0..40)
        .map(|level| format!("<a{}>", declared(level)))
        .collect();
    let siblings = "<a xmlns:c=\"u\"/>".repeat(1000);
    let nested = format!("{nested}{siblings}{}", "</a>".repeat(40));
    for part in [
        nested.as_str(),
        "<a xmlns=\"u\"/>",
        "<a\n\txmlns:b = 'u'/>",
        "<a b='\"' xmlns:c=\"u\"/>",
    ] {
        let text = changed(
            "<property name=\"tracks\"",
            &format!("{part}<property name=\"tracks\""),
        );
        let why = why(&text);
        assert!(matches!(why, ImportError::Refused(_)), "{why}");
    }

    let honest = changed(">Ball<", ">a xmlns:b=\"u\" ball<").replace(
        "name=\"visible\"",
        "note=\"the xmlns:b='u' one\" name=\"visible\"",
    );
    let opened = read(honest.as_bytes()).unwrap();
    let made = opened.project(&video((640, 480), FRAMES, 30)).unwrap();
    assert_eq!(made.project.objects[0].name, "a xmlns:b=\"u\" ball");
}

#[test]
fn a_file_cut_off_anywhere_is_never_opened() {
    // The last line break is the only thing that it can do without.
    let end = TRK.trim_end().len();
    for length in (0..end).step_by(7).chain([end - 1]) {
        why(&TRK[..length]);
    }
}

#[test]
fn other_files_are_not_taken_for_a_project() {
    for text in [
        "",
        "hello",
        "{}",
        "<svg/>",
        "<object class=\"java.util.ArrayList\"/>",
    ] {
        assert!(!matches!(why(text), ImportError::Refused(_)), "{text}");
    }
    let tabs = changed("tracker.TrackerPanel", "tracker.SomethingElse");
    assert!(matches!(why(&tabs), ImportError::NotTracker));
    assert!(matches!(
        read(&[0xff, 0xfe, 0x00]),
        Err(ImportError::NotTracker)
    ));
}

#[test]
fn impossible_numbers_are_refused() {
    for (from, to) in [
        ("150.0", "NaN"),
        ("150.0", "Infinity"),
        ("150.0", "1e999"),
        ("150.0", "1e300"),
        ("150.0", "=1+1"),
        ("name=\"[12]\"", "name=\"[10]\""),
        ("name=\"[12]\"", "name=\"[-1]\""),
        ("name=\"[12]\"", "name=\"[99999999999999999999999]\""),
        (
            "\"startframe\" type=\"int\">10",
            "\"startframe\" type=\"int\">-10",
        ),
        ("33.333333333333336", "0"),
        ("33.333333333333336", "1e-300"),
        (
            "\"starttime\" type=\"double\">500.0",
            "\"starttime\" type=\"double\">1e300",
        ),
        (
            "\"xorigin\" type=\"double\">50.0",
            "\"xorigin\" type=\"double\">1e30",
        ),
        (
            "\"angle\" type=\"double\">0.0",
            "\"angle\" type=\"double\">1e30",
        ),
        ("\"xorigin\"", "\"yorigin\""),
        ("\"y\" type=\"double\">230.0", "\"z\" type=\"double\">230.0"),
    ] {
        assert!(
            matches!(why(&changed(from, to)), ImportError::Damaged(_)),
            "{to}"
        );
    }
}

#[test]
fn names_are_made_safe_and_paths_lose_their_folders() {
    let opened = |path: &str| read(changed("videos/throw.mp4", path).as_bytes()).unwrap();
    for path in [
        "/etc/throw.mp4",
        "../../throw.mp4",
        "C:\\Users\\someone\\throw.mp4",
        "http://example.com/throw.mp4",
        "\\\\server\\share\\throw.mp4",
    ] {
        assert_eq!(opened(path).video_name(), Some("throw.mp4"), "{path}");
    }
    assert_eq!(opened("videos/..").video_name(), None);

    let orders = changed(">Ball<", ">a&#x202e;b&#x9;c<");
    let project = read(orders.as_bytes())
        .unwrap()
        .project(&video((640, 480), FRAMES, 30))
        .unwrap()
        .project;
    assert_eq!(project.objects[0].name, "a\u{fffd}b\u{fffd}c");
}

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn refusal(zip: Vec<u8>) -> ImportError {
    Archive::open(Cursor::new(zip)).err().unwrap()
}

const PROJECT: (&str, &[u8]) = ("throw.trk", TRK.as_bytes());

#[test]
fn a_zip_gives_its_project_and_the_video_beside_it() {
    let files: [(&str, &[u8]); 6] = [
        ("html/throw_info.html", b"<p>"),
        PROJECT,
        ("elsewhere/other.mp4", b"other"),
        ("videos/.hidden.mp4", b"hidden"),
        ("videos/notes.txt", b"notes"),
        ("videos/Ball 1.MP4", b"pictures"),
    ];
    let mut archive = Archive::open(Cursor::new(zipped(&files))).unwrap();
    assert_eq!(archive.project().unwrap(), TRK.as_bytes());
    // Not what the project calls it.
    assert_eq!(archive.video_name(), Some("Ball 1.MP4"));
    let mut video = Vec::new();
    archive.copy_video(&mut video).unwrap();
    assert_eq!(video, b"pictures");

    let archive = Archive::open(Cursor::new(zipped(&files[..5]))).unwrap();
    assert_eq!(archive.video_name(), None);
}

#[test]
fn a_zip_with_a_choice_asks() {
    let two: [(&str, &[u8]); 2] = [PROJECT, ("b.trk", b"")];
    let videos: [(&str, &[u8]); 3] = [PROJECT, ("videos/a.mp4", b""), ("videos/b.mov", b"")];
    for files in [&two[..], &videos[..]] {
        let why = refusal(zipped(files));
        assert!(matches!(why, ImportError::Several(_)), "{why}");
        assert!(why.to_string().contains("\"b."), "{why}");
    }
    assert!(matches!(refusal(zipped(&[])), ImportError::Damaged(_)));
}

#[test]
fn names_that_lead_out_of_a_zip_are_refused() {
    for name in [
        "../a.mp4",
        "videos/../../a.mp4",
        "videos/../a.mp4",
        "/a.mp4",
        "C:/a.mp4",
        "videos/C:/a.mp4",
        "videos\\..\\..\\a.mp4",
    ] {
        let why = refusal(zipped(&[PROJECT, (name, b"a")]));
        assert!(matches!(why, ImportError::Refused(_)), "{name}: {why}");
    }
}

#[test]
fn links_and_locked_files_in_a_zip_are_refused() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.start_file(PROJECT.0, options).unwrap();
    zip.write_all(PROJECT.1).unwrap();
    zip.add_symlink("videos/a.mp4", "/etc/passwd", options)
        .unwrap();
    let why = refusal(zip.finish().unwrap().into_inner());
    assert!(why.to_string().contains("link"), "{why}");

    // The lowest bit of the flags, 8 bytes into an entry of the list, says it is locked.
    let mut locked = zipped(&[PROJECT]);
    let entry = locked.windows(4).rposition(|four| four == b"PK\x01\x02");
    locked[entry.unwrap() + 8] |= 1;
    let why = refusal(locked);
    assert!(why.to_string().contains("password"), "{why}");
}

#[test]
fn a_zip_that_unpacks_to_too_much_is_refused() {
    let bomb = vec![0; 8 << 20];
    let why = refusal(zipped(&[PROJECT, ("videos/a.mp4", &bomb)]));
    assert!(matches!(why, ImportError::Refused(_)), "{why}");
    let names: Vec<String> = (0..1001).map(|n| format!("{n}.txt")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let why = refusal(zipped(&files));
    assert!(matches!(why, ImportError::Refused(_)), "{why}");

    // A list that claims less than there is.
    let mut zip = zipped(&[PROJECT, ("videos/a.mp4", b"0123456789")]);
    let entry = zip.windows(4).rposition(|four| four == b"PK\x01\x02");
    zip[entry.unwrap() + 24] = 5;
    let mut archive = Archive::open(Cursor::new(zip)).unwrap();
    let mut video = Vec::new();
    assert!(archive.copy_video(&mut video).is_err());
    assert!(video.len() <= 10);
}

/// Change how large the last file of a zip claims to be while packed.
fn claiming(mut zip: Vec<u8>, packed: usize) -> Vec<u8> {
    let entry = zip
        .windows(4)
        .rposition(|four| four == b"PK\x01\x02")
        .unwrap();
    let packed = u32::try_from(packed).unwrap().to_le_bytes();
    zip[entry + 20..entry + 24].copy_from_slice(&packed);
    zip
}

#[test]
fn a_zip_that_overstates_its_packed_sizes_is_refused() {
    let zip = zipped(&[PROJECT, ("videos/a.mp4", b"0123456789")]);
    // More than there is, and then only more than there is room for beside the rest.
    for packed in [zip.len() + 1, zip.len() - 1] {
        let why = refusal(claiming(zip.clone(), packed));
        assert!(matches!(why, ImportError::Refused(_)), "{why}");
    }
}

#[test]
fn copying_stops_when_a_video_grows_too_much() {
    let video = vec![0; 64 << 20];
    let zip = zipped(&[PROJECT, ("videos/a.mp4", &video)]);
    // Bytes in front of a zip belong to no file, so there is room for a false claim.
    let padded = [vec![b'x'; 1 << 20], claiming(zip, 400 << 10)].concat();
    let mut archive = Archive::open(Cursor::new(padded)).unwrap();
    let mut written = Vec::new();
    let why = archive.copy_video(&mut written).unwrap_err();
    assert!(matches!(why, ImportError::Refused(_)), "{why}");
    assert!(
        written.len() < 16 << 20,
        "{} bytes were written",
        written.len()
    );
}

#[test]
fn a_damaged_zip_is_never_a_panic() {
    let whole = zipped(&[PROJECT, ("videos/a.mp4", b"0123456789")]);
    let look = |bytes: Vec<u8>| {
        let Ok(mut archive) = Archive::open(Cursor::new(bytes)) else {
            return;
        };
        let _ = archive.project().map(|bytes| read(&bytes).is_ok());
        let _ = archive.copy_video(&mut Vec::new());
    };
    for length in 0..whole.len() {
        assert!(Archive::open(Cursor::new(whole[..length].to_vec())).is_err());
    }
    for at in 0..whole.len() {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xff;
        look(bytes);
    }
}

/// Through the one way in, by what is in the file.
#[test]
fn both_kinds_of_file_open_the_same_way() {
    let given = video((640, 480), FRAMES, 30);
    let plain = import::open(Cursor::new(TRK)).unwrap();
    assert_eq!(plain.wanted_video(), Some("throw.mp4"));
    assert_eq!(plain.packed_video(), None);
    assert_eq!(plain.project(&given).unwrap().project.objects.len(), 2);

    let zip = zipped(&[PROJECT, ("videos/a.mp4", b"pictures")]);
    let mut zip = import::open(Cursor::new(zip)).unwrap();
    assert_eq!(zip.wanted_video(), Some("throw.mp4"));
    assert_eq!(zip.packed_video(), Some("a.mp4"));
    let mut out = Vec::new();
    zip.copy_video(&mut out).unwrap();
    assert_eq!(out, b"pictures");
    assert_eq!(zip.project(&given).unwrap().project.objects.len(), 2);
}

#[test]
fn other_files_in_a_zip_are_named() {
    let given = video((640, 480), FRAMES, 30);
    let left_out = |files: &[(&str, &[u8])]| {
        let zip = import::open(Cursor::new(zipped(files))).unwrap();
        let lines = zip.project(&given).unwrap().left_out;
        lines.into_iter().find(|line| line.contains("in the zip"))
    };
    let used: [(&str, &[u8]); 3] = [PROJECT, ("videos/", b""), ("videos/a.mp4", b"a")];
    assert_eq!(left_out(&used), None);
    let more: [(&str, &[u8]); 2] = [("html/lesson.pdf", b"a"), ("b\u{202e}.mp4", b"b")];
    let line = left_out(&[&used[..], &more].concat()).unwrap();
    assert!(
        line.starts_with("2 other files in the zip: ") && line.contains("\"lesson.pdf\""),
        "{line}"
    );
    assert!(!line.contains('\u{202e}'), "{line:?}");
}

/// Windows cannot write files with these names, but nothing here does.
#[test]
fn odd_names_do_no_harm_on_any_system() {
    let long = format!("{}.pdf", "a".repeat(300));
    for name in ["why?.pdf", "notes.", "notes ", "con/aux.txt", &long] {
        let zip = zipped(&[PROJECT, ("videos/a.mp4", b"a"), (name, b"b")]);
        let archive = Archive::open(Cursor::new(zip)).unwrap();
        assert_eq!(archive.video_name(), Some("a.mp4"), "{name}");
    }
}

/// Never ends, and fails the test if more is read than was allowed.
struct Endless(usize);

impl Read for Endless {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0 += buffer.len();
        assert!(self.0 < 4 * MAX_BYTES, "It reads without end.");
        buffer.fill(b' ');
        Ok(buffer.len())
    }
}

impl Seek for Endless {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Ok(0)
    }
}

#[test]
fn a_file_without_end_is_refused() {
    let why = import::open(Endless(0)).err().unwrap();
    assert!(matches!(why, ImportError::Refused(_)), "{why}");
}

#[test]
fn a_project_in_a_zip_has_the_same_limit() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("throw.trk", stored).unwrap();
    zip.write_all(&vec![b' '; MAX_BYTES + 10]).unwrap();
    let zip = zip.finish().unwrap();
    let why = import::open(zip).err().unwrap();
    assert!(matches!(why, ImportError::Refused(_)), "{why}");
}

/// Few files, but names that take up more than any honest list.
#[test]
fn a_list_of_files_that_is_too_long_is_not_read() {
    let names: Vec<String> = (0..300).map(|n| format!("{n:060000}")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let why = refusal(zipped(&files));
    assert!(matches!(why, ImportError::Damaged(_)), "{why}");
    let few = refusal(zipped(&files[..200]));
    assert!(few.to_string().contains("no .trk"), "{few}");
}

#[test]
fn more_point_masses_than_anyone_would_mark_are_refused() {
    let body = r#"<property name="item" type="object">
        <object class="org.opensourcephysics.cabrillo.tracker.PointMass"/></property>"#;
    let list = r#"class="java.util.ArrayList">"#;
    let with = |n: usize| changed(list, &format!("{list}{}", body.repeat(n)));
    assert!(matches!(why(&with(999)), ImportError::Refused(_)));
    assert!(read(with(998).as_bytes()).is_ok());
}
