use super::*;
use crate::model::testing::followed;
use tracker_core::export::PICTURES;

#[test]
fn unsaved_work_is_asked_about_before_it_is_lost() {
    let (mut desk, mut engine) = desk_with_clip();
    assert!(desk.may_quit());
    change(&mut desk);
    assert!(!desk.may_quit());
    desk.open_file("other.mp4".into());
    assert_eq!(desk.leaving(), Some(&Leaving::Open("other.mp4".into())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(engine.jobs.is_empty());
    desk.leave_without_saving();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(engine.jobs, [Job::Open("other.mp4".into())]);
}

#[test]
fn saving_first_then_leaves() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.quit();
    desk.save_and_leave();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.may_quit());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

#[test]
fn closing_waits_for_a_table_still_being_written() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.save_table_to("a.csv".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(!desk.may_quit());
    desk.quit();
    assert!(desk.is_waiting_to_leave() && desk.take_requests().is_empty());
    engine.news.push_back(News::TableSaved("a.csv".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.may_quit() && desk.leaving().is_none());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

#[test]
fn closing_waits_for_a_picture_still_being_written() {
    let (mut desk, mut engine) = desk_with_clip();
    let picture = followed(0..0).picture(true).unwrap();
    desk.ask_where_to_put(picture, &PICTURES[0]);
    assert_eq!(
        desk.take_requests(),
        [Request::AskWhereToPutPicture(&PICTURES[0], 1)]
    );
    desk.save_picture_to(1, "a.svg".into());
    // There is one for each time it was asked for.
    desk.save_picture_to(1, "b.svg".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    let is_picture = |job: &&Job| matches!(job, Job::SavePicture { .. });
    assert_eq!(engine.jobs.iter().filter(is_picture).count(), 1);
    desk.quit();
    assert!(desk.is_waiting_to_leave() && desk.take_requests().is_empty());
    engine.news.push_back(News::PictureSaved("a.svg".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

#[test]
fn leaving_right_after_saving_waits_and_does_not_ask() {
    for to in [Leaving::Quit, Leaving::Sample] {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        desk.leave(to.clone());
        assert!(desk.is_waiting_to_leave());
        desk.exchange(&mut engine, &mut Pictures::default());
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.leaving().is_none(), "{to:?}");
        let left = match to {
            Leaving::Quit => desk.take_requests() == [Request::Quit],
            _ => engine.jobs.last() == Some(&Job::Sample),
        };
        assert!(left, "{to:?}");
    }
}

#[test]
fn a_file_that_fails_keeps_the_window_open() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.save_to("mine.motion".into());
    desk.quit();
    engine
        .news
        .push_back(News::Failed("The disk is full.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.leaving().is_none() && desk.take_requests().is_empty());
    assert!(!desk.may_quit() && desk.problem.is_some());
}

#[test]
fn the_user_may_close_without_waiting() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.save_to("on a dead drive.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.quit();
    desk.leave_without_saving();
    assert!(desk.may_quit());
    assert_eq!(desk.take_requests(), [Request::Quit]);
    assert_eq!(desk.unsure().count(), 1, "nobody knows yet");
}

#[test]
fn closing_goes_on_once_there_is_nothing_left_to_save() {
    let (mut desk, mut engine) = desk_with_saved_file();
    desk.save();
    find_changed(&mut desk, &mut engine);
    // While the user is asked which version to keep.
    desk.quit();
    assert_eq!(desk.leaving(), Some(&Leaving::Quit));
    desk.replace_changed();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.take_requests().is_empty());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.leaving().is_none() && desk.may_quit());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

#[test]
fn a_question_about_one_clip_is_not_asked_of_the_next() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.open_file("other.mp4".into());
    desk.leave_without_saving();
    // Closing the window while the other clip is on its way, and saving after all.
    desk.quit();
    assert_eq!(desk.leaving(), Some(&Leaving::Quit));
    desk.save_and_leave();
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.leaving(), None, "the new clip has no unsaved work");
    assert!(desk.take_requests().is_empty());
    let why = desk.problem.as_deref().expect("it is said");
    assert!(why.starts_with("Not saved"), "{why}");
    // Nor does saving something later close the window.
    change(&mut desk);
    desk.save_to("new.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.take_requests().is_empty());
}

#[test]
fn a_table_being_written_does_not_stand_for_the_work() {
    for to in [Leaving::Quit, Leaving::Sample] {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_table_to("a.csv".into());
        desk.leave(to.clone());
        desk.save_and_leave();
        // The work has no name yet, so not to wait would lose it.
        assert!(!desk.is_waiting_to_leave());
        assert_eq!(desk.leaving(), Some(&to));
        desk.save_to("mine.motion".into());
        assert!(desk.is_waiting_to_leave());
        desk.leave_without_saving();
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.unsure().count(), 1, "{to:?}");
    }
}

#[test]
fn an_older_save_does_not_stand_for_the_work() {
    let (mut desk, _) = desk_with_clip();
    change(&mut desk);
    desk.save_to("mine.motion".into());
    desk.quit();
    assert!(desk.is_waiting_to_leave());
    // As following does, which goes on meanwhile.
    desk.session_mut().unwrap().set_window(15);
    assert!(!desk.is_waiting_to_leave());
    desk.save_and_leave();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    assert!(!desk.is_waiting_to_leave());
    assert_eq!(desk.leaving(), Some(&Leaving::Quit));
}

#[test]
fn a_table_does_not_keep_a_question_about_the_clip_before() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.save_table_to("a.csv".into());
    desk.open_file("other.mp4".into());
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.leaving(), None);
    assert_eq!(desk.unsure().count(), 1);
    engine.news.push_back(News::TableSaved("a.csv".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.take_requests().is_empty());
}

/// The next run and recovered work are unsaved from the start.
#[test]
fn a_save_of_the_clip_before_does_not_stand_for_the_next() {
    for recovered in [None, Some(4)] {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.save_to("mine.motion".into());
        choose_another(&mut desk, &mut engine);
        desk.leave_without_saving();
        desk.quit();
        assert!(desk.is_waiting_to_leave());
        let next = Opened {
            recovered,
            ..opened()
        };
        engine.news.push_back(News::Opened(Box::new(next)));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(!desk.is_waiting_to_leave(), "{recovered:?}");
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
        save_done(&mut engine);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.leaving(), Some(&Leaving::Quit));
        assert!(!desk.may_quit() && desk.take_requests().is_empty());
    }
}

/// Before the question is answered, or while the dialog for a file is open.
#[test]
fn a_question_still_open_goes_with_its_clip() {
    for has_answered in [false, true] {
        let (mut desk, mut engine) = desk_with_clip();
        change(&mut desk);
        desk.open_file("other.mp4".into());
        desk.leave_without_saving();
        desk.quit();
        if has_answered {
            desk.save_and_leave();
            assert_eq!(desk.take_requests(), [Request::AskWhereToSave]);
        }
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.leaving(), None, "answered: {has_answered}");
        assert!(desk.take_requests().is_empty());
    }
}

#[test]
fn closing_goes_on_if_another_clip_comes_while_the_last_is_saved() {
    let (mut desk, mut engine) = desk_with_saved_file();
    desk.open_file("other.mp4".into());
    desk.leave_without_saving();
    desk.quit();
    desk.save_and_leave();
    desk.exchange(&mut engine, &mut Pictures::default());
    engine.news.push_back(News::Opened(Box::new(opened())));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.is_waiting_to_leave());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

/// The file will hold what was undone, so what is open is in no file.
#[test]
fn work_undone_during_a_save_is_asked_about() {
    for fails in [false, true] {
        let (mut desk, mut engine) = desk_with_saved_file();
        desk.save();
        desk.exchange(&mut engine, &mut Pictures::default());
        desk.session_mut().unwrap().undo();
        assert!(desk.unsaved_work().is_some());
        desk.open_file("other.mp4".into());
        assert_eq!(desk.busy(), None);
        assert!(desk.leaving().is_some() && !desk.is_waiting_to_leave());
        desk.stay();
        if fails {
            let failed = News::Failed("The disk is full.".into());
            engine.news.push_back(failed);
        } else {
            save_done(&mut engine);
        }
        desk.exchange(&mut engine, &mut Pictures::default());
        // After a failure the file still holds what is open.
        assert_eq!(desk.unsaved_work().is_some(), !fails);
    }
}
