//! Following a clicked object through pictures as the browser decodes them.

use crate::{Clip, Layout};
use tracker_core::follow::{FollowError, Follower, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::Mark;
use tracker_core::track::Miss;
use wasm_bindgen::prelude::*;

/// An object being followed.
#[wasm_bindgen]
pub struct Follow {
    follower: Follower,
    /// What came of the last picture given.
    found: Result<Mark, Miss>,
}

impl Follow {
    fn start(image: &Yuv, time: f64, target: Target) -> Result<Self, FollowError> {
        // Whoever keeps the marks numbers the runs.
        let (follower, mark) = Follower::start(image, time, target, 0)?;
        Ok(Self {
            follower,
            found: Ok(mark),
        })
    }

    fn look(&mut self, image: Yuv, time: f64) {
        self.found = self.follower.step(image, time);
    }
}

#[wasm_bindgen]
impl Follow {
    /// Start from the picture that was clicked. Without a radius the size is judged
    /// from the picture.
    #[wasm_bindgen(constructor)]
    pub fn new(
        clip: &Clip,
        layout: &Layout,
        data: &[u8],
        time: f64,
        x: f64,
        y: f64,
        radius: Option<f64>,
    ) -> Result<Self, JsError> {
        let at = Point::new(x, y);
        let image = clip.image(layout, data)?;
        Ok(Self::start(&image, time, Target { at, radius })?)
    }

    /// Look for it in the next picture.
    pub fn step(
        &mut self,
        clip: &Clip,
        layout: &Layout,
        data: &[u8],
        time: f64,
    ) -> Result<(), JsError> {
        self.look(clip.image(layout, data)?, time);
        Ok(())
    }

    /// x, y, their variances and covariance as xx, xy, yy, then the radius. Empty if
    /// it was not found.
    #[wasm_bindgen(getter)]
    pub fn place(&self) -> Vec<f64> {
        self.found.map_or(
            Vec::new(),
            |Mark {
                 pixel, cov, radius, ..
             }| { vec![pixel.x, pixel.y, cov.xx, cov.xy, cov.yy, radius] },
        )
    }

    /// Whether it has been missing for so long that only a new click helps.
    #[wasm_bindgen(getter)]
    pub fn gave_up(&self) -> bool {
        self.follower.gave_up()
    }

    /// Why it was not found, in words for the student.
    #[wasm_bindgen(getter)]
    pub fn why(&self) -> Option<String> {
        self.found.err().map(|miss| miss.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::synth::{Pose, Scene};

    #[test]
    fn it_gives_the_place_or_says_why_there_is_none() {
        let scene = Scene::default();
        let picture = |x, y| {
            let centre = Point::new(x, y);
            scene.render(Pose { centre, angle: 0.0 }, x as u64)
        };
        let at = Point::new(100.3, 200.6);
        let target = Target { at, radius: None };
        let mut follow = Follow::start(&picture(at.x, at.y), 0.0, target).unwrap();
        // All later places share the error of the click, so the movement is what is known.
        let clicked = Point::new(follow.place()[0], follow.place()[1]);
        follow.look(picture(at.x + 7.1, at.y - 5.4), 0.1);
        let [x, y, xx, _, yy, radius] = follow.place()[..] else {
            panic!("six numbers");
        };
        let off = Point::new(x, y).distance(Point::new(clicked.x + 7.1, clicked.y - 5.4));
        assert!(off < 0.1, "off by {off}");
        assert!(xx > 0.0 && yy > 0.0 && (radius - scene.radius).abs() < 2.0);
        assert_eq!((follow.why(), follow.gave_up()), (None, false));

        follow.look(picture(-200.0, -200.0), 0.2);
        assert!(follow.place().is_empty() && follow.why().is_some());
    }
}
