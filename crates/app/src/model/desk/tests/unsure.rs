use super::*;
use tracker_core::export::FORMATS;

/// The last answer was to save, whether or not the dialog is open yet.
#[test]
fn work_that_got_no_name_in_time_is_kept() {
    for (is_open, keeps_copies) in [(false, true), (true, true), (false, false)] {
        let (mut desk, mut engine) = desk_with_clip();
        desk.keeps_copies = keeps_copies;
        change(&mut desk);
        let (version, project) = desk.unsaved_work().unwrap();
        let project = project.clone();
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        desk.quit();
        desk.save_and_leave();
        if is_open {
            assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        }
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        let unsure: Vec<_> = desk.unsure().collect();
        assert_eq!(unsure, [(version, &project)]);
        if is_open {
            desk.refuse_name_for(version.clip);
        }
        let why = desk.problem.take().expect("it is said");
        assert!(why.starts_with("Not saved"), "{why}");
        assert_eq!(why.ends_with(LATER), keeps_copies, "{why}");
    }
}

#[test]
fn a_run_that_got_no_name_in_time_is_kept() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    let (version, project) = desk.unsaved_work().unwrap();
    let project = project.clone();
    choose_another(&mut desk, &mut engine);
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    let unsure: Vec<_> = desk.unsure().collect();
    assert_eq!(unsure, [(version, &project)]);
    // The next one still starts with what came along.
    let next = desk.session().unwrap();
    assert_eq!(next.part::<Vec<i32>>("lamp").unwrap(), [1, 2]);
}

/// Such as one that is taken.
#[test]
fn work_whose_name_was_refused_is_kept_if_the_next_clip_opens() {
    for gives_up in [false, true] {
        let (mut desk, mut engine) = desk_with_clip();
        desk.keeps_copies = true;
        change(&mut desk);
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        desk.refuse_to_save("Not saved: there is already such a file.".into());
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
        if gives_up {
            desk.stay();
            desk.open_file("third.mp4".into());
            desk.leave_without_saving();
        }
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.unsure().count(), usize::from(!gives_up));
        let told = desk.problem.take();
        let kept = format!("{TOO_LATE} {LATER}");
        assert_eq!(told, (!gives_up).then_some(kept));
    }
}

/// The work has changed since the save, which may end before the next clip opens.
#[test]
fn a_refused_name_loses_neither_the_work_nor_the_save_before() {
    for is_done in [false, true] {
        let (mut desk, mut engine, version, saved) = desk_left_during_a_save();
        let (newer, project) = desk.unsaved_work().unwrap();
        let project = project.clone();
        desk.quit();
        desk.save_and_leave();
        assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        desk.refuse_to_save("Not saved: there is already such a file.".into());
        if is_done {
            save_done(&mut engine);
        }
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        let unsure: Vec<_> = desk.unsure().collect();
        let both = [(version, &saved), (newer, &project)];
        assert_eq!(unsure, both[usize::from(is_done)..]);
        assert_eq!(desk.problem, Some(format!("{TOO_LATE} {LATER}")));
    }
}

#[test]
fn work_that_the_user_gave_up_is_not_kept() {
    // Some systems leave the window in use while the dialog for a file is open.
    for is_still_asked in [false, true] {
        let (mut desk, mut engine) = desk_with_clip();
        desk.keeps_copies = true;
        change(&mut desk);
        desk.open_file("other.mp4".into());
        desk.save_and_leave();
        if !is_still_asked {
            desk.nothing_chosen();
            desk.open_file("other.mp4".into());
        }
        desk.leave_without_saving();
        // A table is not the work.
        desk.request(Request::AskWhereToPutTable(&FORMATS[0]));
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.unsure().count(), 0);
        let why = desk.problem.as_deref();
        assert_eq!(why, Some("Not saved: another clip has been opened since."));
    }
}

/// Leave the clip while its first change is being saved. The second is not wanted.
fn desk_left_during_a_save() -> (Desk, Fake, Version, Project) {
    let (mut desk, mut engine) = desk_with_clip();
    desk.keeps_copies = true;
    change(&mut desk);
    desk.save_to("mine.motion".into());
    let (version, project) = desk.unsaved_work().unwrap();
    let (version, project) = (version, project.clone());
    desk.session_mut().unwrap().set_window(15);
    desk.open_file("other.mp4".into());
    assert!(!desk.is_waiting_to_leave());
    desk.leave_without_saving();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.unsure().count(), 0, "the clip is still open");
    (desk, engine, version, project)
}

#[test]
fn a_save_that_nobody_waits_for_is_remembered_until_it_is_done() {
    let done: fn(Version) -> News = |version| News::Saved {
        to: "mine.motion".into(),
        version,
        video: None,
    };
    let changed: fn(Version) -> News = |version| News::ChangedElsewhere {
        to: "mine.motion".into(),
        version,
    };
    let failed: fn(Version) -> News = |_| News::Failed("The disk is full.".into());
    for (news, works) in [(done, true), (changed, false), (failed, false)] {
        // It may end after the next clip has opened, or before.
        for is_late in [true, false] {
            let (mut desk, mut engine, version, project) = desk_left_during_a_save();
            let next = News::Opened(Box::new(opened()));
            if is_late {
                engine.news.push_back(next.clone());
                desk.exchange(&mut engine, &mut Pictures::default());
                let unsure: Vec<_> = desk.unsure().collect();
                assert_eq!(unsure, [(version, &project)]);
                assert_eq!(desk.problem, None);
            }
            engine.news.push_back(news(version));
            if !is_late {
                engine.news.push_back(next);
            }
            desk.exchange(&mut engine, &mut Pictures::default());
            assert_eq!(desk.unsure().count(), usize::from(!works));
            let told = desk.problem.as_ref();
            assert_eq!(told.is_some_and(|why| why.ends_with(LATER)), !works);
            assert!(desk.may_quit() && desk.changed().is_none());
        }
    }
}

#[test]
fn nothing_is_promised_if_no_copies_are_kept() {
    for is_late in [true, false] {
        let (mut desk, mut engine, ..) = desk_left_during_a_save();
        desk.keeps_copies = false;
        let failed = News::Failed("The disk is full.".into());
        let next = News::Opened(Box::new(opened()));
        let news = if is_late {
            [next, failed]
        } else {
            [failed, next]
        };
        engine.news.extend(news);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.problem.as_deref(), Some("The disk is full."));
    }
}

#[test]
fn a_table_is_not_work_that_can_be_offered_again() {
    let (mut desk, _) = desk_with_clip();
    desk.save_table_to("a.csv".into());
    desk.quit();
    assert!(desk.is_waiting_to_leave() && !desk.is_saving_work());
    desk.stay();
    change(&mut desk);
    desk.save_to("mine.motion".into());
    desk.quit();
    assert!(desk.is_waiting_to_leave() && desk.is_saving_work());
}

/// A table is no reason to say that work was not saved.
#[test]
fn a_table_that_fails_says_nothing_of_the_clip_before() {
    let (mut desk, mut engine, version, _) = desk_left_during_a_save();
    engine.news.push_back(News::Opened(Box::new(opened())));
    engine.news.push_back(News::Saved {
        to: "mine.motion".into(),
        version,
        video: None,
    });
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.save_table_to("a.csv".into());
    engine
        .news
        .push_back(News::Failed("The disk is full.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.problem.as_deref(), Some("The disk is full."));
}

#[test]
fn what_the_user_knows_was_not_saved_goes_if_the_user_says_so() {
    for to in [Leaving::Quit, Leaving::Sample] {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        engine
            .news
            .push_back(News::Failed("The disk is full.".into()));
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.leave(to);
        assert!(!desk.is_waiting_to_leave());
        desk.leave_without_saving();
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.unsure().count(), 0);
    }
}

/// Closing the window and saving after all, while a dialog for the table is open.
#[test]
fn another_dialog_that_closes_does_not_take_back_the_save() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.request(Request::AskWhereToPutTable(&FORMATS[0]));
    desk.take_requests();
    desk.open_file("other.mp4".into());
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    desk.nothing_chosen();
    assert_eq!(desk.leaving(), Some(&Leaving::Quit));
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.unsure().count(), 1, "it was to be saved");
}
