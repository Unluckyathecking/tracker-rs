//! Reading a part of the graph: its gradient, the area under it and its average. All of it
//! happens at the graph, in `ui/reading.rs`.

use super::Plugin;
use crate::model::{Session, Step};

pub const KEY: &str = "gradient";

#[derive(Default)]
pub struct Gradient;

impl Plugin for Gradient {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Gradient and area"
    }

    fn about(&self) -> &'static str {
        "Read the gradient of a part of the graph, and the area under it."
    }

    fn search(&self) -> &'static str {
        "slope integral displacement change velocity acceleration between two times"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        (session.step() != Step::Graph).then(|| "Go to the graph first.".into())
    }

    fn hint(&self, _session: &Session) -> String {
        "Drag across the graph to choose a part, or move an end of it.".into()
    }
}
