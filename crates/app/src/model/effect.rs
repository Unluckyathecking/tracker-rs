//! What a tool makes of the pictures on show. The video, its marks and what follows an
//! object in it never see that.

use std::fmt;
use std::sync::Arc;
use tracker_core::filters::{FilterError, Made};

/// Why there is no picture of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPicture {
    /// It cannot be read or made, now or later. One made of several can do without it, but
    /// has to say so in [`Made::has_gaps`].
    Never,
    /// Nobody waits for it any more, or too much has failed. It may come another time, so
    /// nothing may be made without it: that could be kept, and shown later as if it were
    /// whole.
    NotNow,
}

impl From<FilterError> for NoPicture {
    fn from(_: FilterError) -> Self {
        Self::Never
    }
}

/// Gives the picture of a frame as it was before.
pub type Before<'a> = dyn FnMut(usize) -> Result<Made, NoPicture> + 'a;

/// Makes the picture of a frame. It is kept from one to the next, so it can hold what the
/// next one is likely to need.
pub type Maker = Box<dyn FnMut(usize, &mut Before<'_>) -> Result<Made, NoPicture> + Send>;

type Begin = dyn Fn() -> Maker + Send + Sync;

/// A change to the pictures on show, from [`crate::ui::Plugin::effect`]. It is made away from
/// the thread that draws.
///
/// What comes out for a frame may depend on nothing but its number and the settings. It has
/// the size of the video, and everything in it stands where it stood, because clicks and
/// marks go by the places in the video.
#[derive(Clone)]
pub struct Effect {
    /// The key of the tool that asks.
    pub tool: &'static str,
    settings: String,
    /// What to know before trusting a place that was marked on such a picture.
    pub cautions: Vec<String>,
    begin: Arc<Begin>,
}

impl Effect {
    /// Two effects of a tool with the same `settings` are the same, and the pictures made
    /// for one serve for the other. So everything that `begin` uses has to be in there.
    pub fn new(
        tool: &'static str,
        settings: &impl fmt::Debug,
        begin: impl Fn() -> Maker + Send + Sync + 'static,
    ) -> Self {
        Self {
            tool,
            // It writes every number out in full.
            settings: format!("{settings:?}"),
            cautions: Vec::new(),
            begin: Arc::new(begin),
        }
    }

    pub fn with_cautions(self, cautions: Vec<String>) -> Self {
        Self { cautions, ..self }
    }
}

impl PartialEq for Effect {
    fn eq(&self, other: &Self) -> bool {
        self.tool == other.tool && self.settings == other.settings
    }
}

impl fmt::Debug for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut told = f.debug_tuple("Effect");
        told.field(&self.tool).field(&self.settings).finish()
    }
}

/// Effects at work, each on what the one before it makes.
pub struct Makers(Vec<Maker>);

impl Makers {
    pub fn new(effects: &[Effect]) -> Self {
        Self(effects.iter().map(|effect| (effect.begin)()).collect())
    }

    /// `video` gives the video's own pictures.
    pub fn picture(&mut self, frame: usize, video: &mut Before<'_>) -> Result<Made, NoPicture> {
        make(&mut self.0, frame, video)
    }
}

fn make(makers: &mut [Maker], frame: usize, video: &mut Before<'_>) -> Result<Made, NoPicture> {
    match makers.split_last_mut() {
        None => video(frame),
        Some((last, before)) => last(frame, &mut |frame| make(before, frame, video)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::image::Yuv;

    /// Adds the brightness of the frame before, and then `more`.
    fn adding(more: u8) -> Effect {
        Effect::new("lamp", &more, move || {
            Box::new(move |frame, before| {
                let last = before(frame.saturating_sub(1))?;
                let mut now = (*before(frame)?.picture).clone();
                now.data[0] += last.picture.data[0] + more;
                Ok(Arc::new(now).into())
            })
        })
    }

    #[test]
    fn effects_work_on_what_the_ones_before_them_make() {
        let mut video = |frame: usize| {
            let data = vec![frame as u8, 0, 0, 0, 0, 0];
            if frame >= 5 {
                return Err(NoPicture::Never);
            }
            Ok(Made::from(Arc::new(Yuv::new(2, 2, data).unwrap())))
        };
        let mut makers = Makers::new(&[adding(10), adding(0)]);
        // Frames 2 and 3 become 1 + 2 + 10 and 2 + 3 + 10.
        let made = makers.picture(3, &mut video).unwrap();
        assert_eq!(made.picture.data[0], 13 + 15);
        assert_eq!(makers.picture(5, &mut video).unwrap_err(), NoPicture::Never);
        let same = Makers::new(&[]).picture(4, &mut video).unwrap();
        assert_eq!(same.picture, video(4).unwrap().picture);
    }

    #[test]
    fn effects_are_the_same_if_their_settings_are() {
        assert_eq!(adding(1), adding(1));
        assert_ne!(adding(1), adding(2));
        let close = [0.1 + 0.2, 0.3].map(|v: f64| Effect::new("lamp", &v, || unreachable!()));
        assert_ne!(close[0], close[1]);
    }
}
