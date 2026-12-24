//! Drawing on the clip.

use super::{CLIP, Folder, with};
use std::fs;
use tracker_core::video::Video;

#[test]
fn a_project_becomes_a_video_a_gif_or_pictures() {
    let folder = Folder::with_clip("film");
    folder.works(&with(&["--end", "9", "--project", "a.motion"]));
    let said = folder.works(&["film", "a.motion", "drawn 球.mp4"]);
    assert_eq!(
        (said.results.as_str(), said.notes.as_str()),
        ("", "Wrote drawn 球.mp4\n")
    );
    let video = Video::open(&folder.0.join("drawn 球.mp4")).unwrap();
    assert_eq!((video.frame_count(), video.width), (10, 640));

    let more = "--start 4 --end 8 --step 2 --width 100 --hide trails,labels";
    let args = |output| {
        let more = more.split(' ');
        ["film", "a.motion", output]
            .into_iter()
            .chain(more)
            .collect::<Vec<_>>()
    };
    folder.works(&args("small.gif"));
    let gif = fs::read(folder.0.join("small.gif")).unwrap();
    assert_eq!(gif[..10], *b"GIF89a\x64\x00\x4b\x00");
    folder.works(&args("pictures"));
    let table = folder.read("pictures/times.csv");
    let pictures: Vec<_> = table.lines().skip(1).map(|l| l.split(',').next()).collect();
    let names = ["frame-000004.png", "frame-000006.png", "frame-000008.png"];
    assert_eq!(pictures, names.map(Some));

    // It does not go looking for a clip that is elsewhere.
    fs::create_dir(folder.0.join("elsewhere")).unwrap();
    fs::rename(
        folder.0.join("a.motion"),
        folder.0.join("elsewhere/a.motion"),
    )
    .unwrap();
    let said = folder.fails(1, &["film", "elsewhere/a.motion", "b.mp4"]);
    assert!(said.contains("--clip"), "{said}");
    folder.works(&["film", "elsewhere/a.motion", "b.mp4", "--clip", CLIP]);
}

#[test]
fn a_film_never_replaces_anything() {
    let folder = Folder::with_clip("film refused");
    folder.works(&with(&["--end", "3", "--project", "a.motion"]));
    let clip = fs::read(folder.0.join(CLIP)).unwrap();
    let count = || fs::read_dir(&folder.0).unwrap().count();
    let before = count();
    for (output, words) in [
        (CLIP, "already exists"),
        ("film.avi", "has to end in .mp4"),
        ("none/film.mp4", "no folder"),
    ] {
        let said = folder.fails(1, &["film", "a.motion", output]);
        assert!(said.contains(words), "{said}");
    }
    let said = folder.fails(1, &["film", "a.motion", "b.mp4", "--end", "60"]);
    assert!(said.contains("frames 0 to 59"), "{said}");
    folder.fails(2, &["film", "a.motion", "b.mp4", "--hide", "nose"]);
    folder.fails(2, &["film", "a.motion", "b.mp4", "--step", "0"]);
    assert_eq!(fs::read(folder.0.join(CLIP)).unwrap(), clip);
    assert_eq!(count(), before);
}
