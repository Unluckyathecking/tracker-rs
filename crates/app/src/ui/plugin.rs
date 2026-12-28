//! What a tool can do. Only the first three have to be written.

use super::{Canvas, GraphCanvas};
use crate::model::{Answer, Effect, Estimates, Session};
use eframe::egui::Ui;
use tracker_core::drawing::Drawing;
use tracker_core::export::Part;
use tracker_core::geom::Point;
use tracker_core::table::Column;
use tracker_core::trail::Trail;

/// Something done to the picture with the pointer or the keyboard, in the video's
/// pixels. `frame` is the one that was on the screen, which may not be the one asked
/// for. Nothing comes while there is no picture to see.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Click {
        frame: usize,
        at: Point,
    },
    /// The button is still down.
    Drag {
        frame: usize,
        from: Point,
        to: Point,
    },
    /// It has been let go. Every drag ends with this or with [`Plugin::leave`].
    Drop {
        frame: usize,
        from: Point,
        to: Point,
    },
}

/// A line on the graph for something that nobody measured, such as what a person expects.
/// The graph draws it dashed, in the colour of its text and with its name beside it, so that
/// it cannot be taken for points or for the best-fit curve.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphLine {
    pub name: String,
    /// Times and values, in the units of the graph.
    pub points: Vec<[f64; 2]>,
}

/// What becomes of something that is pasted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pasted {
    /// The box that has the keyboard takes it, unless it is too long for most.
    Usual,
    /// That box takes it however long it is.
    ToBox,
    /// The tool has dealt with it, and no box gets it.
    Taken,
}

/// A button beside what to do next that takes a tool up again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallBack {
    pub name: &'static str,
    pub hint: &'static str,
    /// Whether it is the obvious next thing to press.
    pub is_next: bool,
}

/// A tool. It is made anew for each clip, so its own fields are for what may be
/// forgotten, such as half a line. What has to be saved and undone goes into the
/// project with [`Session::set_part`].
pub trait Plugin {
    /// Names its part of a project file, so it can never change. The name of its
    /// folder.
    fn key(&self) -> &'static str;

    /// As on the button that starts it.
    fn name(&self) -> &'static str;

    /// One short sentence on what it is for.
    fn about(&self) -> &'static str;

    /// Other words that someone might look for it with, with spaces between them.
    fn search(&self) -> &'static str {
        ""
    }

    /// Whether it shows nothing itself, and only sets how other things look. Then it gives way
    /// to the others when somebody looks for a tool.
    fn is_setting(&self) -> bool {
        false
    }

    /// Why it cannot be used now, in one sentence that says what to do about it. It
    /// gets no touches and shows no panel meanwhile. Give the error of
    /// [`Session::part`] here.
    fn why_not(&self, _session: &Session) -> Option<String> {
        None
    }

    /// It has just been given the clicks.
    fn enter(&mut self, _session: &mut Session) {}

    /// Something else has the clicks now. Forget anything half done.
    fn leave(&mut self, _session: &mut Session) {}

    /// Another tool goes on to the next clip of the same experiment. That starts with nothing
    /// that a tool keeps, except what is given to [`Session::take_along`] here. Do that with
    /// all that belongs to more than this clip, such as a list of runs. `is_instead` says
    /// that this clip is no use and counts for nothing.
    fn go_along(&self, _session: &mut Session, _is_instead: bool) {}

    /// For a tool that sends the user elsewhere to do something, and waits for them to come
    /// back. Asked while no tool is in use.
    fn calls_back(&self, _session: &Session) -> Option<CallBack> {
        None
    }

    /// What to do next, shown above the video while it is in use.
    fn hint(&self, _session: &Session) -> String {
        self.about().into()
    }

    /// Whether [`Self::touch`] does anything. If not, there is no cross to aim with.
    fn takes_touches(&self) -> bool {
        false
    }

    fn touch(&mut self, _session: &mut Session, _touch: Touch) {}

    /// Something is pasted while the tool is in use. `is_typing` says whether any box has the
    /// keyboard, which may not be one of its own.
    fn paste(&mut self, _session: &mut Session, _text: &str, _is_typing: bool) -> Pasted {
        Pasted::Usual
    }

    /// Draw on the video. Every tool is asked to, in use or not; see
    /// [`Canvas::is_active`].
    fn paint(&mut self, _canvas: &Canvas<'_>, _session: &mut Session) {}

    /// Whether [`Self::panel`] shows anything.
    fn has_panel(&self) -> bool {
        false
    }

    /// What stands beside the video while the tool is in use, in the place of the
    /// graph. It scrolls if it is long. The name of the tool is above the video.
    fn panel(&mut self, _ui: &mut Ui, _session: &mut Session) {}

    /// Whether it has the graph while it is in use. The best-fit curve, its handles and its
    /// numbers are put away meanwhile, and the next three are asked for. A tool with a
    /// [`Self::panel`] cannot have it too, as that stands in its place.
    fn takes_graph(&self) -> bool {
        false
    }

    /// The pointer has been dragged along the graph, from the point of one frame to that of
    /// another. It comes again with every movement, and nothing tells when the button is let
    /// go. The clip goes along with the pointer as well.
    fn drag_graph(&mut self, _session: &mut Session, _from: usize, _to: usize) {}

    /// Draw on the graph, over its points. Not asked while there are fewer than two.
    fn paint_graph(&mut self, _canvas: &GraphCanvas<'_>, _session: &mut Session) {}

    /// Lines for what is on the graph now. Every tool is asked for them at every look, in use
    /// or not, so keep what takes long. The graph makes room for them up to as far again as
    /// the points reach, and what is outside of that is cut off. A saved picture of the graph
    /// has them too.
    fn graph_lines(&self, _session: &Session) -> Vec<GraphLine> {
        Vec::new()
    }

    /// What it reads from the graph. It stands under the graph, or under the video if the
    /// window is short. It scrolls if it is long.
    fn readings(&mut self, _ui: &mut Ui, _session: &mut Session) {}

    /// The part of the graph that [`Self::readings`] is about, and its numbers, for a picture
    /// of the graph. [`Session::part_of_picture`] makes it. Asked only of the tool that has
    /// the graph.
    fn part_of_picture(&mut self, _session: &Session) -> Option<Part> {
        None
    }

    /// What it makes of the picture on show, in use or not. Those of several tools work one
    /// after another, in the order of their names. The window makes the pictures in the
    /// background, says that they are changed, and shows the original at a press. Nothing
    /// but the eye sees them: tracking, tools and saved videos go by the video itself. Asked
    /// for when the columns are, so keep what takes long.
    fn effect(&self, _session: &Session) -> Option<Effect> {
        None
    }

    /// Columns for the table, with an entry for each row of [`Session::analysis`],
    /// in that order. Asked for when the project has changed or an answer has come.
    /// Two of all the tools' columns must not have the same name.
    fn columns(&self, _session: &Session) -> Vec<Column> {
        Vec::new()
    }

    /// Whether [`Self::columns`] has something new for another reason than those. Asked
    /// before every frame, and true only once for each.
    fn has_new_columns(&mut self) -> bool {
        false
    }

    /// Places of the chosen object that were worked out for frames without a point. The
    /// saved table has them in rows and columns of their own that say so. Nothing else
    /// sees them. Asked for when the columns are.
    fn estimates(&self, _session: &Session) -> Option<Estimates> {
        None
    }

    /// What a person has drawn on the clip, for a video that is saved from it. The tool draws
    /// it in the window itself, in [`Self::paint`]. Asked for when the columns are.
    fn drawings(&self, _session: &Session) -> Vec<Drawing> {
        Vec::new()
    }

    /// How to draw the tracks of these objects, by [`Listed::number`]. The video and what is
    /// saved from it follow this. They draw the others as they always do. If two tools speak
    /// of one object, the one whose name comes first counts. Asked for when the columns are.
    ///
    /// [`Listed::number`]: crate::model::Listed::number
    fn trails(&self, _session: &Session) -> Vec<(u32, Trail)> {
        Vec::new()
    }

    /// What [`Session::start_work`] came to, or a sentence on why it came to nothing.
    /// Nothing comes of work that was stopped.
    fn hear(&mut self, _session: &mut Session, _answer: Result<Answer, String>) {}
}
