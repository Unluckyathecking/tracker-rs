//! What a tool that takes over the graph draws with there, and the drags that it hears.

use super::theme::palette;
use super::widgets::{handle, within};
use crate::model::Graph;
use eframe::egui::{Color32, Id, Painter, Pos2, Response, Ui, pos2};
use egui_plot::{PlotPoint, PlotResponse, PlotTransform};

/// The graph on show, for a tool to draw on.
pub struct GraphCanvas<'a> {
    pub(super) ui: &'a Ui,
    pub(super) transform: PlotTransform,
    pub graph: &'a Graph,
}

impl GraphCanvas<'_> {
    /// Where a time and a value are on the screen.
    pub fn to_screen(&self, time: f64, value: f64) -> Pos2 {
        let at = PlotPoint::new(time, value);
        self.transform.position_from_point(&at)
    }

    /// It works in points on the screen and draws nothing outside the axes. Its
    /// [`Painter::clip_rect`] is all that is inside them.
    pub fn painter(&self) -> Painter {
        self.ui.painter_at(*self.transform.frame())
    }

    /// The colour for what a tool draws.
    pub fn colour(&self) -> Color32 {
        palette(self.ui).now
    }

    /// Something at the point in this frame to drag along the graph, or to move with the
    /// arrow keys. Returns the frame of the point that it has been moved to. No two may
    /// have the same name. `hint` shows when the pointer rests on it.
    pub fn handle(&self, name: &str, hint: &str, frame: usize) -> Option<usize> {
        let time = self.graph.time_of(frame)?;
        // At the top, clear of the numbers on the axis.
        let bounds = *self.transform.frame();
        let at = pos2(self.to_screen(time, 0.0).x, bounds.top() + 10.0);
        let at = within(self.ui, name, at, bounds)?;
        let handle = handle(self.ui, at, name, 1.0);
        handle.paint(self.ui, at, self.colour());
        let to = match handle.moved {
            // The handle itself only goes from point to point, so a small movement from
            // there would be lost.
            Some(_) if handle.by_pointer => {
                let pointer = handle.response.interact_pointer_pos();
                pointer.and_then(|at| nearest(self.graph, &self.transform, at))
            }
            Some(by) => self.graph.along(frame, (by.x - by.y) as isize),
            None => None,
        };
        handle.response.on_hover_text(hint);
        to
    }
}

/// The frame of the point nearest to a place on the screen, by its time.
fn nearest(graph: &Graph, transform: &PlotTransform, at: Pos2) -> Option<usize> {
    graph.nearest(transform.value_from_position(at).x)
}

/// The frames of the points that a drag goes from and to, if they are not the same.
/// `pressed` keeps where the button went down.
pub fn dragged(
    ui: &Ui,
    pressed: &mut Option<Pos2>,
    graph: &Graph,
    plot: &PlotResponse<()>,
) -> Option<(usize, usize)> {
    let (from, to) = pointer(ui, pressed, &plot.response)?;
    let [from, to] = [from, to].map(|at| nearest(graph, &plot.transform, at));
    from.zip(to).filter(|(from, to)| from != to)
}

/// Whether the pointer means a point or a time. The other buttons and two fingers move the
/// graph. After two fingers the last one still means nothing. Call this for every drawing.
pub fn is_pointing(ui: &Ui) -> bool {
    let (is_main, are_two, is_over) = ui.input(|i| {
        let is_released = i.pointer.primary_released();
        (
            i.pointer.primary_down() || is_released,
            i.multi_touch().is_some(),
            !i.any_touches() && !i.pointer.any_down() && !is_released,
        )
    });
    let id = Id::unique("two fingers on the graph");
    let were_two = ui.data_mut(|data| {
        let were_two = data.get_temp_mut_or_default::<bool>(id);
        *were_two = are_two || (*were_two && !is_over);
        *were_two
    });
    is_main && !were_two
}

/// From where to where the pointer has been dragged, unless it was only a click.
fn pointer(ui: &Ui, pressed: &mut Option<Pos2>, graph: &Response) -> Option<(Pos2, Pos2)> {
    const SLIP: f32 = 6.0;
    if !is_pointing(ui) {
        return None;
    }
    if graph.is_pointer_button_down_on() {
        // It is no longer known once the button is let go.
        *pressed = ui.input(|i| i.pointer.press_origin());
    }
    // On a slow computer the last movement comes together with the release.
    let is_dragged = graph.dragged() || graph.drag_stopped();
    let ends = pressed.zip(graph.interact_pointer_pos());
    ends.filter(|(from, to)| is_dragged && from.distance(*to) > SLIP)
}
