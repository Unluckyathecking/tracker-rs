//! What has to be true of every tool in the list.

use super::*;
use crate::model::Session;
use crate::model::testing::{opened, place};
use std::collections::BTreeSet;
use tracker_core::project::{Mark, TrackedObject};
use tracker_core::table::Column;

/// A clip with a few points, and this in the part of every tool.
fn session(part: Option<&str>) -> Session {
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    for frame in 0..5 {
        let mark = Mark::by_hand(opened.clip.time(frame), place(frame), 12.0);
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    if let Some(part) = part {
        for tool in all() {
            let part = part.to_owned().into();
            opened.project.tools.insert(tool.key().into(), part);
        }
    }
    Session::new(opened)
}

#[test]
fn every_tool_has_a_key_and_a_name_of_its_own() {
    let tools = all();
    let keys: BTreeSet<_> = tools.iter().map(|tool| tool.key()).collect();
    let names: BTreeSet<_> = tools.iter().map(|tool| tool.name()).collect();
    assert_eq!((keys.len(), names.len()), (tools.len(), tools.len()));
    for tool in &tools {
        let folder = format!("{}/src/tools/{}", env!("CARGO_MANIFEST_DIR"), tool.key());
        assert!(std::path::Path::new(&folder).is_dir(), "{folder}");
        assert!(tool.about().ends_with('.'), "{}", tool.name());
    }
}

#[test]
fn columns_fit_the_rows() {
    let session = session(None);
    assert_eq!(session.analysis().rows.len(), 5);
    for tool in all() {
        for column in tool.columns(&session) {
            assert_eq!(column.len(), 5, "{}", column.name);
        }
    }
}

/// A file may come from anybody. A tool that saves nothing has nothing to say.
#[test]
fn a_part_that_makes_no_sense_is_named_and_kept() {
    let mut session = session(Some("nonsense"));
    let before = session.project().clone();
    for mut tool in all() {
        let uneven = |column: &Column| column.len() != 5;
        assert!(
            !tool.columns(&session).iter().any(uneven),
            "{}",
            tool.name()
        );
        let why = tool.why_not(&session);
        assert!(why.is_none_or(|why| why.ends_with('.')), "{}", tool.name());
        tool.enter(&mut session);
        tool.leave(&mut session);
    }
    assert_eq!(session.project(), &before);
}
