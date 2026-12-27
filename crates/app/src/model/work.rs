//! Slow work that a tool asks for.

use std::any::Any;
use std::fmt;
use std::sync::Arc;
use tracker_core::video::Video;

/// What work has come to. Only the tool that asked knows what is in it:
/// `answer.downcast_ref::<Found>()`.
pub type Answer = Arc<dyn Any + Send + Sync>;

/// The bytes of a file that [`Session::ask_for_table`](super::Session::ask_for_table) asked
/// for, or why it could not be read. No more of a large one than its reader has to see to
/// refuse it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableFile(pub Result<Vec<u8>, String>);

type Run = dyn Fn(&Video, &dyn Fn() -> bool) -> Result<Answer, String> + Send + Sync;

/// Something to do with the open clip, away from the thread that draws.
#[derive(Clone)]
pub struct Work {
    /// The key of the tool that asks.
    pub tool: &'static str,
    run: Arc<Run>,
}

impl Work {
    /// `run` is given the clip, and a question to ask at least once for each picture
    /// that it decodes: whether anybody still wants the answer. If not, it should
    /// return at once, with anything. An error is a sentence to show.
    pub fn new<T: Any + Send + Sync>(
        tool: &'static str,
        run: impl Fn(&Video, &dyn Fn() -> bool) -> Result<T, String> + Send + Sync + 'static,
    ) -> Self {
        let run = move |video: &Video, is_wanted: &dyn Fn() -> bool| {
            run(video, is_wanted).map(|found| Arc::new(found) as Answer)
        };
        Self {
            tool,
            run: Arc::new(run),
        }
    }

    pub fn run(&self, video: &Video, is_wanted: &dyn Fn() -> bool) -> Result<Answer, String> {
        (self.run)(video, is_wanted)
    }
}

impl fmt::Debug for Work {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Work").field(&self.tool).finish()
    }
}

/// The very same work, not only work that does the same.
impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        self.tool == other.tool && Arc::ptr_eq(&self.run, &other.run)
    }
}
