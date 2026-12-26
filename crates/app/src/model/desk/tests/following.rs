use super::*;

#[test]
fn a_failed_start_leaves_the_project_as_it_was() {
    let (mut desk, mut engine) = desk_with_clip();
    let session = desk.session_mut().unwrap();
    session.skip_length();
    session.track(0, circle(Point::new(9.0, 9.0)));
    engine
        .news
        .push_back(News::FollowingFailed("Nothing there.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.problem.as_deref(), Some("Nothing there."));
    let session = desk.session().unwrap();
    assert!(session.is_settled() && session.can_undo().is_none());
}

#[test]
fn a_problem_goes_away_once_tracking_works() {
    let (mut desk, mut engine) = desk_with_clip();
    desk.problem = Some("Nothing there.".into());
    let session = desk.session_mut().unwrap();
    session.skip_length();
    session.track(0, circle(Point::new(9.0, 9.0)));
    let found = step(0, Ok(tracked(0, 0, 0)));
    engine.news.push_back(News::Step(Box::new(found)));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert_eq!(desk.problem, None);
}

#[test]
fn marking_by_hand_still_works_when_nothing_can_be_followed() {
    let (mut desk, mut engine) = desk_with_clip();
    let session = desk.session_mut().unwrap();
    session.skip_length();
    session.track(0, circle(place(0)));
    engine
        .news
        .push_back(News::FollowingFailed("Nothing there.".into()));
    desk.exchange(&mut engine, &mut Pictures::default());
    let session = desk.session_mut().unwrap();
    session.use_tool(Some(Tool::Mark));
    assert_eq!(session.aim(), Aim::Object(Tool::Mark));
    session.click(0, place(0));
    session.click(2, place(2));
    assert_eq!(session.object().marks.len(), 2);
}

#[test]
fn following_stops_before_another_file_opens() {
    let (mut desk, mut engine) = desk_with_clip();
    let session = desk.session_mut().unwrap();
    session.skip_length();
    session.track(0, circle(place(0)));
    desk.open_file("other.mp4".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(engine.jobs.contains(&Job::StopFollowing));
    // Steps already on their way are not kept either.
    engine
        .news
        .push_back(News::Step(Box::new(step(0, Ok(tracked(0, 0, 0))))));
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.session().unwrap().object().marks.is_empty());
}

#[test]
fn following_stops_before_saving_and_leaving() {
    let (mut desk, mut engine) = desk_with_clip();
    let session = desk.session_mut().unwrap();
    session.skip_length();
    session.track(0, circle(place(0)));
    session.follow_step(&step(0, Ok(tracked(0, 0, 0))));
    desk.quit();
    assert!(desk.session().unwrap().is_following());
    desk.save_and_leave();
    assert!(!desk.session().unwrap().is_following());
    desk.save_to("mine.motion".into());
    desk.exchange(&mut engine, &mut Pictures::default());
    save_done(&mut engine);
    desk.exchange(&mut engine, &mut Pictures::default());
    assert!(desk.may_quit());
}
