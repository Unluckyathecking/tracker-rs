//! Numbered pictures in place of a video.

use super::*;

const NAMES: &str = "球 100% %d ";
const AT: [&str; 4] = ["--at", "80,400", "--scale", "33,410,33,150=1m"];

/// Pictures 1 to 12 of a throw, 0.05 s apart, but not those left out.
fn pictures(folder: &Folder, left_out: &[usize]) {
    for i in (1..=12).filter(|i| !left_out.contains(i)) {
        let t = 0.05 * (i - 1) as f64;
        let (centre, angle) = (demo::pixel(t), 5.0 * t);
        let picture = Scene::default().render(Pose { centre, angle }, i as u64);
        write(folder, &format!("{NAMES}{i}.bmp"), &picture, picture.height);
    }
}

/// The top of a picture, as a grey BMP. That is stored from the bottom.
fn write(folder: &Folder, name: &str, picture: &Yuv, height: usize) {
    let row = (3 * picture.width).next_multiple_of(4);
    let bytes = (row * height) as u32;
    let (w, h) = (picture.width as u32, height as u32);
    let mut file = b"BM".to_vec();
    let head = [54 + bytes, 0, 54, 40, w, h, 0x18_0001, 0, bytes, 0, 0, 0, 0];
    file.extend(head.iter().flat_map(|number| number.to_le_bytes()));
    for y in (0..height).rev() {
        let line = &picture.data[y * picture.width..][..picture.width];
        let mut line: Vec<u8> = line.iter().flat_map(|grey| [*grey; 3]).collect();
        line.resize(row, 0);
        file.extend(line);
    }
    fs::write(folder.0.join(name), file).unwrap();
}

fn one(i: usize) -> String {
    format!("{NAMES}{i}.bmp")
}

fn track<'a>(what: &'a str, more: &[&'a str]) -> Vec<&'a str> {
    [&["track", what][..], &AT, more].concat()
}

#[test]
fn one_picture_stands_for_its_run_and_missing_ones_are_said() {
    let folder = Folder::new("a run of pictures");
    pictures(&folder, &[4, 9]);
    for what in [one(1), one(12), ".".into()] {
        let said = folder.works(&["info", &what]);
        assert!(said.results.contains("10 pictures"), "{}", said.results);
        assert!(!said.results.contains(" s"), "{}", said.results);
        assert!(
            said.notes.contains("Missing pictures: 4, 9"),
            "{}",
            said.notes
        );
        assert!(said.notes.contains("--every"), "{}", said.notes);
    }
    // Several are meant as they are.
    let said = folder.works(&["info", &one(10), &one(2), &one(3)]);
    assert!(said.results.contains("3 pictures"), "{}", said.results);
    assert!(said.notes.contains(&format!("{} to {}", one(2), one(10))));
}

#[test]
fn pictures_are_tracked_only_once_their_times_are_given() {
    let folder = Folder::new("times of pictures");
    pictures(&folder, &[4]);
    let said = folder.run(&track(".", &["--project", "no.motion"]));
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("--every 0.05"), "{}", said.notes);
    assert!(!folder.0.join("no.motion").exists());

    let fit = ["--fit", "y=parabola", "--project"];
    let every = folder.works(&track(
        ".",
        &[&["--every", "0.05"], &fit[..], &["a.motion"]].concat(),
    ));
    let rate = folder.works(&track(
        &one(3),
        &[&["--filmed-at", "20"], &fit[..], &["b.motion"]].concat(),
    ));
    assert_eq!(every.results, rate.results);
    let file = folder.0.join("a.motion");
    let project = Project::open(&file).unwrap();
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    // The place of the missing one stays empty.
    assert!((rows[3].state.time - 0.2).abs() < 1e-9);
    let up = rows[5].state.acceleration.unwrap().y.value;
    assert!((up + demo::G).abs() < 1.0, "{up}");
    assert!(project.pictures_beside(&file).is_ok());
    let table = folder.works(&["export", "a.motion"]);
    assert!(table.results.lines().count() > 11);
}

#[test]
fn what_cannot_be_opened_together_is_said() {
    let folder = Folder::new("pictures that differ");
    pictures(&folder, &[]);
    let picture = Scene::default().render(
        Pose {
            centre: demo::pixel(0.0),
            angle: 0.0,
        },
        1,
    );
    write(&folder, &one(5), &picture, 100);
    let said = folder.run(&["info", "."]);
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("x 100"), "{}", said.notes);
    write(&folder, "other 1.bmp", &picture, 100);
    write(&folder, "other 2.bmp", &picture, 100);
    let said = folder.run(&["info", "."]);
    assert_eq!(said.code, Some(1));
    assert!(
        said.notes.contains("other 1.bmp to other 2.bmp"),
        "{}",
        said.notes
    );
    fs::write(folder.0.join("other 2.bmp"), "BMno").unwrap();
    let said = folder.works(&["info", "other 1.bmp"]);
    assert!(
        said.notes.contains("Cannot be read: other 2.bmp"),
        "{}",
        said.notes
    );
    let said = folder.run(&["info", "none 1.bmp"]);
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("none 1.bmp"), "{}", said.notes);
}

#[test]
fn the_time_between_pictures_is_not_for_videos() {
    let folder = Folder::with_clip("every for a video");
    let said = folder.run(&track(CLIP, &["--every", "0.05"]));
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("--filmed-at"), "{}", said.notes);
}

#[test]
fn one_picture_alone_has_a_size_and_no_motion() {
    let folder = Folder::new("one picture");
    pictures(&folder, &[]);
    fs::create_dir(folder.0.join("alone")).unwrap();
    fs::copy(folder.0.join(one(1)), folder.0.join("alone/photo.bmp")).unwrap();
    let said = folder.works(&["info", "alone/photo.bmp"]);
    assert!(said.results.contains("1 picture\n"), "{}", said.results);
    let said = folder.run(&track("alone/photo.bmp", &["--every", "1"]));
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("One picture alone"), "{}", said.notes);
}

#[test]
fn trials_are_not_mixed_and_times_of_day_are_no_numbers() {
    let folder = Folder::new("trials of pictures");
    let pose = Pose {
        centre: demo::pixel(0.0),
        angle: 0.0,
    };
    let picture = Scene::default().render(pose, 1);
    for trial in 1..=5 {
        for i in 1..=4 {
            write(&folder, &format!("trial{trial}_{i}.bmp"), &picture, 100);
        }
    }
    let said = folder.run(&["info", "trial1_1.bmp"]);
    assert_eq!((said.code, &said.results[..]), (Some(1), ""));
    for run in [
        "trial1_1.bmp to trial1_4.bmp",
        "trial1_1.bmp to trial5_1.bmp",
    ] {
        assert!(said.notes.contains(run), "{}", said.notes);
    }
    let all = [1, 2, 3, 4].map(|i| format!("trial1_{i}.bmp"));
    let said = folder.works(&["info", &all[0], &all[1], &all[2], &all[3]]);
    assert!(said.results.contains("4 pictures"), "{}", said.results);
    for time in [120_058, 120_059, 120_100] {
        write(&folder, &format!("IMG_{time}.bmp"), &picture, 100);
    }
    let said = folder.run(&["info", "IMG_120058.bmp"]);
    assert_eq!(said.code, Some(1));
    assert!(said.notes.contains("times of day"), "{}", said.notes);
}
