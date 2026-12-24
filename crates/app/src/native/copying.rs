//! Hands text to the system's clipboard. The window could do so by itself, but never
//! hears whether it worked.

use crate::model::News;
use arboard::{Clipboard, Error};

/// Open from the first copy on, because on Linux it is this program that hands the text
/// over when it is pasted.
#[derive(Default)]
pub struct Copying(Option<Clipboard>);

impl Copying {
    pub fn copy(&mut self, text: String) -> News {
        News::Copied(self.put(text).map_err(|why| {
            format!("Nothing was copied. Try again, or export a file instead. ({why})")
        }))
    }

    fn put(&mut self, text: String) -> Result<(), Error> {
        let clipboard = match &mut self.0 {
            Some(open) => open,
            closed => closed.insert(Clipboard::new()?),
        };
        clipboard.set_text(text)
    }
}
