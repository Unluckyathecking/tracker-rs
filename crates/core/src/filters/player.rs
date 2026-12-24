//! Makes filtered pictures, in any order.

use super::{Chain, Clip, FilterError};
use crate::image::Yuv;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Runs a chain on a video. Pictures that the next frame is likely to need are
/// kept, which makes playing forwards quick but never changes a result.
pub struct Player {
    chain: Chain,
    /// Pictures by frame number: the video's own, then what each filter made.
    held: Vec<BTreeMap<usize, Arc<Yuv>>>,
    threads: usize,
}

impl Player {
    pub fn new(chain: Chain) -> Self {
        let held = vec![BTreeMap::new(); chain.stages().len() + 1];
        Self {
            chain,
            held,
            threads: 1,
        }
    }

    /// Work on each picture with this many threads instead of one. The pictures
    /// come out the same. Do not use it in a browser.
    pub fn with_threads(self, threads: usize) -> Self {
        Self { threads, ..self }
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    /// The filtered picture for frame `index`.
    ///
    /// `fetch` gives the video's own picture for a frame number. It is asked only
    /// for frames not already held. When playing forwards that is one new frame at
    /// a time; after a jump it may be a run of earlier ones, in rising order.
    pub fn picture<E: From<FilterError>>(
        &mut self,
        index: usize,
        mut fetch: impl FnMut(usize) -> Result<Yuv, E>,
    ) -> Result<Arc<Yuv>, E> {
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
        fetch: &mut dyn FnMut(usize) -> Result<Yuv, E>,
    ) -> Result<Arc<Yuv>, E> {
        if let Some(ready) = self.held[depth].get(&index) {
            return Ok(ready.clone());
        }
        let made = if depth == 0 {
            self.sized(fetch(index)?)?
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
            let from: Vec<_> = needs.iter().map(|i| before[i].clone()).collect();
            self.chain.stages()[depth - 1].apply(&from, self.threads)
        };
        let made = Arc::new(made);
        self.held[depth].insert(index, made.clone());
        Ok(made)
    }

    fn sized(&self, picture: Yuv) -> Result<Yuv, FilterError> {
        let Clip {
            width: w,
            height: h,
            ..
        } = self.chain.source();
        let right = picture.width == w && picture.height == h;
        if right && picture.data.len() == Yuv::byte_len(w, h) {
            return Ok(picture);
        }
        Err(FilterError::WrongSize {
            width: picture.width,
            height: picture.height,
        })
    }
}
