use super::*;

fn waiting(why: Option<&str>) -> Box<NoVideo> {
    Box::new(NoVideo {
        project: opened().project,
        file: Some("throw.motion".into()),
        recovered: None,
        why: why.map(Into::into),
        some_at: None,
    })
}

#[test]
fn a_missing_video_can_be_found_by_hand_after_wrong_guesses() {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    engine.news.push_back(News::VideoMissing(waiting(None)));
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.open_file("another.mp4".into());
    // Not the right one.
    let told = waiting(Some("This is not the video."));
    engine.news.push_back(News::VideoMissing(told.clone()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.missing(), Some(&*told));
    // Not a video at all.
    desk.open_file("notes.txt".into());
    engine
        .news
        .push_back(News::NotOpened("This is not a video.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.missing().is_some() && desk.problem.is_some());
    desk.open_file("moved.mp4".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    let right = Job::Attach {
        waiting: told,
        video: "moved.mp4".into(),
    };
    assert_eq!(engine.jobs.last(), Some(&right));
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.missing().is_none() && desk.problem.is_none());
}

#[test]
fn nothing_can_be_changed_while_a_file_opens() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.open_file("other.mp4".into());
    assert!(desk.session_mut().is_none() && desk.session().is_some());
    desk.exchange(&mut engine, &mut Pictures::default());
    engine
        .news
        .push_back(News::NotOpened("This is not a video.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    // It did not open, so the one before can be worked on again.
    change(&mut desk);
    assert!(!desk.may_quit());
}

#[test]
fn opening_can_be_given_up() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.open_file("on a dead drive.mp4".into());
    desk.stop_opening();
    assert!(desk.busy().is_none() && desk.session_mut().is_some());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(engine.jobs.last(), Some(&Job::StopOpening));
}

#[test]
fn finding_a_missing_video_asks_about_unsaved_work_first() {
    let (mut desk, mut engine) = desk_with_clip();
    engine.news.push_back(News::VideoMissing(waiting(None)));
    desk.exchange(&mut engine, &mut Pictures::default());
    change(&mut desk);
    desk.open_file("moved.mp4".into());
    assert_eq!(desk.leaving(), Some(&Leaving::Open("moved.mp4".into())));
    desk.leave_without_saving();
    desk.exchange(&mut engine, &mut Pictures::default());
    let attach = Job::Attach {
        waiting: waiting(None),
        video: "moved.mp4".into(),
    };
    assert_eq!(engine.jobs.last(), Some(&attach));
}

#[test]
fn pictures_of_the_clip_before_are_not_shown() {
    let (mut desk, mut engine) = desk_with_clip();
    let mut pictures = Pictures::default();
    let image = Yuv::new(2, 2, vec![0; 6]).unwrap().into();
    engine
        .news
        .push_back(News::Picture(Picture { frame: 0, image }));
    desk.exchange(&mut engine, &mut pictures);
    assert!(pictures.get(0).is_some());
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut pictures);
    assert!(pictures.get(0).is_none());
}

fn left_behind(id: u64) -> LeftBehind {
    LeftBehind {
        id,
        time: std::time::SystemTime::UNIX_EPOCH,
        work: Ok(Box::new(opened().project)),
    }
}

fn recovered(id: u64) -> Box<NoVideo> {
    Box::new(NoVideo {
        project: opened().project,
        file: None,
        recovered: Some(id),
        why: None,
        some_at: None,
    })
}

#[test]
fn work_left_behind_is_on_offer_until_it_is_open_and_then_unsaved() {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    desk.offer(vec![left_behind(3), left_behind(4)]);
    desk.recover(4);
    assert!(desk.offered().is_empty());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(engine.jobs, [Job::Recover(recovered(4))]);
    engine.news.push_back(News::VideoMissing(recovered(4)));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.missing().is_some() && desk.offered().is_empty());
    // The user cannot find the video now.
    desk.forget_missing();
    assert_eq!(desk.offered().len(), 2);
    assert_eq!(desk.take_decisions(), []);

    desk.recover(4);
    let found = Opened {
        recovered: Some(4),
        ..opened()
    };
    engine.news.push_back(News::Opened(Box::new(found)));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.take_decisions(), [Decision::Recovered(4)]);
    assert!(desk.offered().is_empty() && !desk.may_quit());
    // Saving asks where, and must not write over the copy.
    desk.save();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
}

#[test]
fn recovering_asks_about_the_work_that_is_open_first() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.offer(vec![left_behind(3)]);
    change(&mut desk);
    desk.recover(3);
    assert_eq!(desk.leaving(), Some(&Leaving::Recover(3)));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(engine.jobs.is_empty());
    desk.stay();
    assert_eq!(desk.offered().len(), 1);
}

#[test]
fn work_left_behind_can_be_discarded_or_left() {
    let mut desk = Desk::default();
    desk.offer(vec![left_behind(3), left_behind(4)]);
    desk.discard(3);
    assert_eq!(desk.offered(), [left_behind(4)]);
    desk.recover_later();
    assert!(desk.offered().is_empty());
    let decided = [Decision::Discard(3), Decision::Later];
    assert_eq!(desk.take_decisions(), decided);
}

/// A file of another program that has come with its video.
fn imported() -> News {
    let imported = Imported {
        project: opened().project,
        colours: Vec::new(),
        brought: vec!["The scale.".into()],
        warnings: Vec::new(),
        left_out: Vec::new(),
    };
    let report = Report::new("old/lesson.trz".as_ref(), true, &imported);
    News::Imported(Box::new(opened()), Box::new(report))
}

fn wanted() -> Box<Wanted> {
    Box::new(Wanted {
        file: "lesson.trk".into(),
        which: "It was called \"throw.mp4\".".into(),
        why: None,
    })
}

#[test]
fn a_project_of_another_program_counts_as_unsaved_until_it_is_saved_here() {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    engine.news.push_back(imported());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.report().unwrap().file, "lesson.trz");
    assert!(!desk.may_quit() && desk.unsaved_work().is_some());
    // Never over the file that it came from.
    desk.save();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.may_quit() && desk.report().is_some());
    // The next clip has nothing to do with it.
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.report().is_none() && desk.may_quit());
}

#[test]
fn the_video_of_a_file_of_another_program_can_be_found_by_hand() {
    let (mut desk, mut engine) = desk_with_clip();
    engine.news.push_back(News::VideoWanted(wanted()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.wanted(), Some(&*wanted()));
    assert!(desk.missing().is_none());
    let mut open = |desk: &mut Desk, path: &str| {
        desk.open_file(path.into());
        desk.exchange(&mut engine, &mut Pictures::default());
        engine.jobs.last().cloned().unwrap()
    };
    let import = Job::Import {
        file: "lesson.trk".into(),
        video: "moved.mp4".into(),
    };
    assert_eq!(open(&mut desk, "moved.mp4"), import);
    // Any other project is opened in its place.
    for other in ["other.trz", "other.motion"] {
        assert_eq!(open(&mut desk, other), Job::Open(other.into()));
    }
    desk.forget_missing();
    assert!(desk.wanted().is_none());
}

#[test]
fn giving_up_on_the_video_stops_the_file_that_is_being_tried() {
    for news in [
        News::VideoWanted(wanted()),
        News::VideoMissing(recovered(4)),
    ] {
        let (mut desk, mut engine) = desk_with_clip();
        engine.news.push_back(news);
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.open_file("moved.mp4".into());
        desk.forget_missing();
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs.last(), Some(&Job::StopOpening));
        assert!(desk.busy().is_none());
    }
}

/// An imported clip, saved with this video beside it, and `meanwhile` done before the
/// save was.
fn saved_with(video: &str, is_there: bool, meanwhile: fn(&mut Desk)) -> Desk {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    engine.news.push_back(imported());
    desk.exchange(&mut engine, &mut Pictures::default());
    change(&mut desk);
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    let Some(Job::Save { to, version, .. }) = engine.jobs.last().cloned() else {
        panic!("{:?}", engine.jobs);
    };
    meanwhile(&mut desk);
    let video = Some(Placed {
        name: video.into(),
        is_there,
    });
    engine.news.push_back(News::Saved { to, version, video });
    desk.exchange(&mut engine, &mut Pictures::default());
    desk
}

/// The next save would name another video of the user's.
#[test]
fn the_name_that_the_video_got_beside_the_project_stays() {
    let mut desk = saved_with("throw 2.mp4", true, |_| {});
    assert!(desk.may_quit() && desk.problem.is_none());
    let session = desk.session_mut().unwrap();
    assert_eq!(session.clip.name, "throw 2.mp4");
    assert_eq!(session.project().clip.name, "throw 2.mp4");
    session.undo();
    assert_eq!(session.project().clip.name, "throw 2.mp4");
    session.redo();
    assert_eq!(session.project().clip.name, "throw 2.mp4");
    assert!(desk.may_quit(), "as it was saved");
}

/// The copy for after a crash follows from the version.
#[test]
fn work_that_is_newer_than_the_save_is_kept_again_with_the_new_name() {
    let mut desk = saved_with("throw 2.mp4", true, change_more);
    let mut before = saved_with(&opened().project.clip.name, true, change_more);
    let version = |desk: &mut Desk| desk.unsaved_work().unwrap().0;
    assert_ne!(version(&mut desk), version(&mut before));
    assert_eq!(
        desk.unsaved_work().unwrap().1.clip.name,
        "throw 2.mp4",
        "it is in the copy"
    );
}

fn change_more(desk: &mut Desk) {
    let session = desk.session_mut().unwrap();
    session.move_zero(Point::new(9.0, 9.0));
    session.settle();
}

#[test]
fn a_project_saved_without_its_video_says_so_before_the_window_closes() {
    let leave = |desk: &mut Desk| desk.quit();
    let mut desk = saved_with("throw.mp4", true, leave);
    assert_eq!(desk.take_requests(), [Request::Quit]);
    let mut desk = saved_with("throw.mp4", false, leave);
    let why = desk.problem.clone().unwrap();
    assert!(
        why.contains("Saved mine.motion, but not its video"),
        "{why}"
    );
    assert_eq!(desk.take_requests(), []);
    // It is saved, so that nothing is asked the next time.
    desk.quit();
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

/// After a crash that may be the only place where the video still is.
#[test]
fn the_video_of_a_project_can_be_inside_a_file_of_another_program() {
    let (mut desk, mut engine) = (Desk::default(), Fake::default());
    engine.news.push_back(News::VideoMissing(waiting(None)));
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.open_file("lesson.trz".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    let attach = Job::Attach {
        waiting: waiting(None),
        video: "lesson.trz".into(),
    };
    assert_eq!(engine.jobs.last(), Some(&attach));
}

#[test]
fn a_file_of_another_program_is_not_the_next_clip() {
    let (mut desk, mut engine) = desk_with_clip();
    let session = desk.session_mut().unwrap();
    session.ask_for_another("lamp", &vec![1, 2]).unwrap();
    desk.exchange(&mut engine, &mut Pictures::default());
    let jobs = engine.jobs.len();
    desk.open_another("lesson.trz".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.problem.is_some());
    assert_eq!(engine.jobs.len(), jobs);
}
