use super::*;
use std::path::Path;
use tracker_core::export::{FORMATS, PICTURES};
use tracker_core::table::{Column, Table, Value};

#[test]
fn a_change_made_while_saving_is_still_unsaved() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.quit();
    desk.save_and_leave();
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.session_mut().unwrap().set_window(15);
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(!desk.may_quit());
    assert_eq!(desk.leaving(), Some(&Leaving::Quit));
}

#[test]
fn a_failed_save_leaves_the_work_unsaved() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.save_to("mine.motion".into());
    engine
        .news
        .push_back(News::Failed("The disk is full.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(!desk.may_quit() && desk.problem.is_some());
}

#[test]
fn a_late_save_does_not_touch_the_clip_opened_since() {
    let (mut desk, mut engine) = desk_with_clip();
    change(&mut desk);
    desk.save_to("first.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    engine.news.push_back(News::Opened(Box::new(opened())));
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    // Saving the second would otherwise write over the first.
    assert_eq!(desk.session().unwrap().file, None);
}

/// Something else has saved to the project's file. Then it is saved here, to close
/// the window.
fn desk_with_changed_file() -> (Desk, Fake) {
    let (mut desk, mut engine) = desk_with_saved_file();
    desk.quit();
    desk.save_and_leave();
    find_changed(&mut desk, &mut engine);
    (desk, engine)
}

/// Where the last save asked for goes, and whether it may replace what is there.
fn last_save(engine: &Fake) -> (&Path, bool) {
    match engine.jobs.last() {
        Some(Job::Save { to, replace, .. }) => (to, *replace),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_changed_elsewhere_is_only_replaced_if_the_user_says_so() {
    let mine = Path::new("mine.motion");
    let (mut desk, mut engine) = desk_with_changed_file();
    assert_eq!(last_save(&engine), (mine, false));
    assert_eq!(desk.changed(), Some(mine));
    assert!(!desk.may_quit() && desk.take_requests().is_empty());
    desk.replace_changed();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(last_save(&engine), (mine, true));
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    // The window was to close after that.
    assert!(desk.may_quit() && desk.changed().is_none());
    assert_eq!(desk.take_requests(), [Request::Quit]);
}

/// The dialog opens a moment after it is asked for, and then saves what is open.
#[test]
fn a_name_asked_for_one_clip_is_not_for_the_next() {
    let (mut desk, mut engine) = desk_with_clip();
    for request in [
        Request::AskWhereToSave,
        Request::AskWhereToSaveCopy,
        Request::AskWhereToPutTable(&FORMATS[0]),
        Request::AskWhereToPutPicture(&PICTURES[0], 1),
        Request::AskWhereToPutToolTable(&FORMATS[0], "spectrum", 1),
    ] {
        desk.request(Request::AskWhatToOpen);
        desk.request(request);
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(desk.take_requests(), [Request::AskWhatToOpen]);
        let why = desk.problem.take().expect("it is said");
        assert!(why.starts_with("Not saved"), "{why}");
    }
}

#[test]
fn a_copy_leaves_a_file_changed_elsewhere_alone() {
    let (mut desk, mut engine) = desk_with_changed_file();
    desk.save_copy();
    assert_eq!(desk.take_requests(), [Request::AskWhereToSaveCopy]);
    desk.save_to("copy.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(last_save(&engine).0, Path::new("copy.motion"));
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(
        desk.session().unwrap().file,
        Some("copy.motion".into()),
        "it goes on in the copy"
    );
    assert_eq!(desk.take_requests(), [Request::Quit]);

    // Without an answer nothing is saved and nothing is closed.
    let (mut desk, _) = desk_with_changed_file();
    desk.stay();
    assert!(desk.changed().is_none() && desk.leaving().is_none());
    assert!(!desk.may_quit() && desk.take_requests().is_empty());
}

/// The next clip would otherwise be saved over the project of the one before.
#[test]
fn a_question_about_one_project_never_saves_the_next() {
    let answers: [fn(&mut Desk); 2] = [Desk::replace_changed, Desk::save_copy];
    for answer in answers {
        let (mut desk, mut engine) = desk_with_changed_file();
        let before = engine.jobs.len();
        engine.news.push_back(News::Opened(Box::new(opened())));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.changed().is_none() && desk.leaving().is_none());
        let told = desk.problem.clone().unwrap();
        assert!(told.starts_with("mine.motion was not saved"), "{told}");
        answer(&mut desk);
        desk.exchange(&mut engine, &mut Pictures::default());
        assert_eq!(engine.jobs.len(), before, "{:?}", engine.jobs.last());
        assert!(desk.take_requests().is_empty());
    }
}

#[test]
fn a_clip_about_to_go_is_not_saved_by_a_key() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    desk.open_file("other.mp4".into());
    desk.save();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(engine.jobs.last(), Some(&Job::Open("other.mp4".into())));
    // Unless the user is asked about unsaved work and says so.
    desk.quit();
    desk.save_and_leave();
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(last_save(&engine), (Path::new("mine.motion"), false));
}

/// The table is as it was when the button was pressed, and goes by the name that was chosen.
#[test]
fn a_table_of_a_tool_is_asked_about_and_written() {
    let (mut desk, mut engine) = desk_with_clip();
    let table = |value: f64| {
        let values = [Value::new(value, None)];
        Table::new(vec![Column::numbers("Wavelength", "", "nm", values)]).unwrap()
    };
    for (value, name, ending) in [(1.0, "a.csv", "csv"), (2.0, "b.xlsx", "xlsx")] {
        let session = desk.session_mut().unwrap();
        session.save_tool_table("spectrum", table(value));
        desk.exchange(&mut engine, &mut Pictures::default());
        let asked = desk.take_requests();
        let [Request::AskWhereToPutToolTable(_, "spectrum", number)] = asked[..] else {
            panic!("{asked:?}");
        };
        desk.save_tool_table_to(number, name.into());
        // It has its file, and is not written a second time.
        desk.save_tool_table_to(number, "again.csv".into());
        desk.exchange(&mut engine, &mut Pictures::default());
        let Some(Job::SaveTable { table: saved, to }) = engine.jobs.last() else {
            panic!("{:?}", engine.jobs.last());
        };
        assert_eq!(
            (to.as_path(), saved.format.ending),
            (Path::new(name), ending)
        );
        assert_eq!(saved.table, table(value));
        assert!(!desk.may_quit());
        engine.news.push_back(News::TableSaved(to.clone()));
        desk.exchange(&mut engine, &mut Pictures::default());
        assert!(desk.may_quit());
    }
}
