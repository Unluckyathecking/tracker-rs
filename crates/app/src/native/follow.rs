//! Follows the object and tells each step.

use super::engine::Teller;
use crate::model::News;
use tracker_core::follow::{FollowError, Run, Target};
use tracker_core::video::Video;

pub fn run(video: &Video, start: usize, target: Target, tell: &Teller) {
    if let Err(why) = follow(video, start, target, tell) {
        tell.tell(News::FollowingFailed(why.to_string()));
    }
}

fn follow(video: &Video, start: usize, target: Target, tell: &Teller) -> Result<(), FollowError> {
    let (steps, mark) = Run::start(video, start, usize::MAX, target)?;
    if !tell.tell(News::Following { frame: start, mark }) {
        return Ok(());
    }
    for step in steps {
        if !tell.tell(News::Step(step?)) {
            return Ok(());
        }
    }
    tell.tell(News::FollowingEnded);
    Ok(())
}
