//! Makes filtered pictures, in any order.

use super::{Chain, Clip, FilterError};
use crate::image::Yuv;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A picture that a filter works on or makes.
#[derive(Clone, Debug)]
pub struct Made {
    pub picture: Arc<Yuv>,
    /// Whether some that belong in it could not be had, so that it was made without them.
    pub has_gaps: bool,
}

impl From<Arc<Yuv>> for Made {
    fn from(picture: Arc<Yuv>) -> Self {
        Self {
            picture,
            has_gaps: false,
        }
    }
}

/// Runs a chain on a video. Pictures that the next frame is likely to need are
/// kept, which makes playing forwards quick but never changes a result.
pub struct Player {
    chain: Chain,
    /// Pictures by frame number: the video's own, then what each filter made. `None` for
    /// one that cannot be had.
    held: Vec<BTreeMap<usize, Option<Made>>>,
}

impl Player {
    pub fn new(chain: Chain) -> Self {
        let held = vec![BTreeMap::new(); chain.stages().len() + 1];
        Self { chain, held }
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    /// The filtered picture for frame `index`.
    ///
    /// `fetch` gives the video's own picture for a frame number. It is asked only
    /// for frames not already held. When playing forwards that is one new frame at
    /// a time; after a jump it may be a run of earlier ones, in rising order. It may
    /// give an `Arc` of a picture that is held elsewhere too.
    pub fn picture<E: From<FilterError>, P: Into<Arc<Yuv>>>(
        &mut self,
        index: usize,
        mut fetch: impl FnMut(usize) -> Result<P, E>,
    ) -> Result<Arc<Yuv>, E> {
        let made = self.picture_with_gaps(index, |i| {
            fetch(i).map(|picture| Some(Made::from(picture.into())))
        })?;
        Ok(made.ok_or(FilterError::NoFrame)?.picture)
    }

    /// The same for a video with frames that cannot be read, for which `fetch` gives
    /// `None`. Filters that combine frames leave those out. `None` comes back where that
    /// leaves nothing to show.
    ///
    /// What `fetch` says of a frame must always be the same, as it is not asked again. For
    /// one that may still come, it has to give an error.
    pub fn picture_with_gaps<E: From<FilterError>>(
        &mut self,
        index: usize,
        mut fetch: impl FnMut(usize) -> Result<Option<Made>, E>,
    ) -> Result<Option<Made>, E> {
        if index >= self.chain.source().frames {
            return Err(FilterError::NoFrame.into());
        }
        let last = self.chain.stages().len();
        self.held[last].retain(|i, _| *i == index);
        self.make(last, index, &mut fetch)
    }

    /// Frame `index` after the first `depth` filters.
    fn make<E: From<FilterError>>(
        &mut self,
        depth: usize,
        index: usize,
        fetch: &mut dyn FnMut(usize) -> Result<Option<Made>, E>,
    ) -> Result<Option<Made>, E> {
        if let Some(ready) = self.held[depth].get(&index) {
            return Ok(ready.clone());
        }
        let made = if depth == 0 {
            let made = fetch(index)?;
            if let Some(made) = &made {
                self.check_size(&made.picture)?;
            }
            made
        } else {
            let step = &self.chain.stages()[depth - 1].step;
            let needs = step.needs(index);
            debug_assert!(needs.len() <= step.most_needed());
            self.held[depth - 1].retain(|i, _| needs.contains(i));
            let mut rising = needs.clone();
            rising.sort_unstable();
            for i in rising {
                self.make(depth - 1, i, fetch)?;
            }
            let before = &self.held[depth - 1];
            let is_whole = |made: &Option<Made>| made.as_ref().is_some_and(|m| !m.has_gaps);
            let has_gaps = !needs.iter().all(|i| is_whole(&before[i]));
            let from = needs.iter().map(|i| before[i].as_ref());
            let from = from.map(|made| made.map(|m| m.picture.clone())).collect();
            let stage = &self.chain.stages()[depth - 1];
            stage.step.fill_gaps(from).map(|from| Made {
                picture: Arc::new(stage.apply(&from)),
                has_gaps,
            })
        };
        self.held[depth].insert(index, made.clone());
        Ok(made)
    }

    fn check_size(&self, picture: &Yuv) -> Result<(), FilterError> {
        let Clip {
            width: w,
            height: h,
            ..
        } = self.chain.source();
        let right = picture.width == w && picture.height == h;
        if right && picture.data.len() == Yuv::byte_len(w, h) {
            return Ok(());
        }
        Err(FilterError::WrongSize {
            width: picture.width,
            height: picture.height,
        })
    }
}
