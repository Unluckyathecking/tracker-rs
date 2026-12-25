use super::*;

fn waiting(why: Option<&str>) -> Box<NoVideo> {
    Box::new(NoVideo {
        project: opened().project,
        file: Some("throw.motion".into()),
        recovered: None,
        why: why.map(Into::into),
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
    let image = Yuv::new(2, 2, vec![0; 6]).unwrap();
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
