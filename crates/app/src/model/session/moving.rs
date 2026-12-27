//! A camera that moved: what shows how, and where things that were set in one frame are in
//! another.

use super::Session;
use super::camera::WAIT;
use std::sync::Arc;
use tracker_core::calibration::{Calibration, CalibrationError, Scale};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{CameraMoves, Project};
use tracker_core::steady::Steady;

/// Make a change, and keep in mind in which frames the length and the axes were set, if the
/// camera moved. A line may have been drawn in an earlier frame than the one on show.
pub(super) fn noting_frames(
    project: &mut Project,
    (scale_in, axes_in): (usize, usize),
    change: impl FnOnce(&mut Project),
) {
    let before = project
        .camera
        .is_some()
        .then(|| project.calibration.clone());
    change(project);
    let (Some(before), Some(camera)) = (before, &mut project.camera) else {
        return;
    };
    let now = &project.calibration;
    if now.scale.is_some() && drawn(now) != drawn(&before) {
        camera.scale_set_in(scale_in, &before);
    }
    if (now.origin, now.angle) != (before.origin, before.angle) {
        camera.axes_set_in(axes_in);
    }
}

/// What a scale is on the picture. A length can be typed in any frame.
fn drawn(calibration: &Calibration) -> Vec<Point> {
    match calibration.scale {
        None => Vec::new(),
        Some(Scale::Line { a, b, .. }) => vec![a, b],
        Some(Scale::Rectangle { corners, .. }) => corners.to_vec(),
    }
}

impl Session {
    /// How the camera moved, or why that cannot be told. None if nobody said that it moved.
    pub fn camera_motion(&self) -> Option<&Result<Arc<Steady>, String>> {
        self.worked.steady.as_ref()
    }

    /// The same if it can be told.
    pub(super) fn steady(&self) -> Option<&Steady> {
        self.camera_motion()?.as_deref().ok()
    }

    /// Why something that measures on the picture itself cannot be used, if the camera moved.
    pub fn needs_still_camera(&self) -> Option<String> {
        let moves = self.project().moving_camera().is_some();
        moves.then(|| CalibrationError::CameraMoves.to_string())
    }

    /// Change what shows how the camera moved, as one step to undo. With no fixed points it
    /// stood still.
    pub fn set_camera(
        &mut self,
        label: &'static str,
        camera: Option<CameraMoves>,
    ) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let camera = camera.filter(|camera| !camera.points.is_empty());
        self.settle();
        self.edit(label, |project| project.camera = camera);
        self.settle();
        Ok(())
    }

    /// Where something that was at a place in one frame is in another one, if it stands still.
    /// None where the motion of the camera is not known. If it did not move, or nothing at all
    /// is known of that, this is the same place.
    pub fn seen_in(&self, at: Point, from: usize, to: usize) -> Option<Point> {
        let Some(Ok(steady)) = self.camera_motion() else {
            return Some(at);
        };
        if from == to {
            return Some(at);
        }
        let there = steady.place(from, at, Cov2::default())?.pixel;
        steady.seen(to, there).filter(|place| place.is_finite())
    }

    /// The ends of the line of known length as they are in this frame, and whether it was drawn
    /// in it. One that waits for its length is in the frame that it was drawn in.
    pub fn line_in(&self, frame: usize) -> Option<([Point; 2], bool)> {
        let (a, b) = self.line()?;
        let drawn_in = match (&self.project().camera, self.is_drafting()) {
            (_, true) => self.draft_in,
            (Some(camera), false) => camera.frame,
            (None, false) => frame,
        };
        let ends = [
            self.seen_in(a, drawn_in, frame)?,
            self.seen_in(b, drawn_in, frame)?,
        ];
        let is_own = self.camera_motion().is_none() || drawn_in == frame;
        Some((ends, is_own))
    }

    /// Zero and the ways of the axes as they are in this frame, and whether they can be moved
    /// in it.
    pub fn axes_in(&self, frame: usize) -> Option<(Point, [Point; 2], bool)> {
        /// Far enough to tell a direction from, in pixels.
        const REACH: f64 = 50.0;
        let project = self.project();
        let steady = self.steady();
        let (zero, ways) = (project.zero_with(steady).place, project.axes());
        let Some(camera) = &project.camera else {
            return Some((zero, ways, true));
        };
        let set_in = camera.axes_in.unwrap_or(camera.frame);
        let zero_in = match project.calibration.origin {
            Some(_) => set_in,
            None => project.zero_frame(steady).unwrap_or(set_in),
        };
        let now = self.seen_in(zero, zero_in, frame)?;
        let there = self.seen_in(zero, zero_in, set_in)?;
        let way = |way: Point| {
            let tip = self.seen_in(there + way * REACH, set_in, frame)?;
            let way = tip - now;
            (way.length() > 0.0).then(|| way * (1.0 / way.length()))
        };
        let ways = [way(ways[0])?, way(ways[1])?];
        // Once something about them is set, the rest has to go by the same frame.
        let is_unset = project.calibration.origin.is_none() && project.calibration.angle == 0.0;
        Some((now, ways, is_unset || set_in == frame))
    }
}
