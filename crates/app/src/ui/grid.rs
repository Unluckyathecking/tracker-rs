//! A faint grid over the picture.

use super::canvas::Canvas;
use super::overlay::plate;
use super::view::View;
use crate::model::{Session, Step, axes};
use eframe::egui::{Color32, Shape, Stroke, Ui, vec2};

/// Lines are at least this many points apart.
const APART: f64 = 45.0;

pub fn show(ui: &Ui, session: &Session, view: View) {
    let in_hand = session.in_hand() == Some(axes::KEY);
    if !session.axes_look().grid || !(in_hand || session.step() == Step::Graph) {
        return;
    }
    let Some(grid) = session.grid(APART / f64::from(view.scale)) else {
        return;
    };
    let painter = ui.painter().with_clip_rect(view.rect);
    // Light with dark edges, so that it shows on any picture and hides little of it.
    let strokes = [
        Stroke::new(2.5, Color32::from_black_alpha(60)),
        Stroke::new(1.0, Color32::from_white_alpha(110)),
    ];
    for stroke in strokes {
        for line in &grid.lines {
            let points = line.iter().map(|p| view.to_screen(*p)).collect();
            painter.add(Shape::line(points, stroke));
        }
    }
    // Kept inside the picture, so this is its corner.
    let text = format!("Each square is {}", grid.step);
    plate(
        &painter,
        view.rect,
        view.rect.left_top() + vec2(8.0, 8.0),
        &text,
    );
}

impl Canvas<'_> {
    /// How far it is from one line of the grid to the next, with the unit.
    pub fn grid_step(&self, session: &Session) -> Option<String> {
        let grid = session.grid(APART / f64::from(self.view.scale))?;
        Some(grid.step)
    }
}
