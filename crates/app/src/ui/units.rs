//! Choosing a unit of length.

use crate::model::{Session, Unit};
use eframe::egui::{ComboBox, Rect, Response, Ui, UiBuilder, vec2};

/// Counts as changed once one was chosen, even if it is the same as before.
pub fn menu(ui: &mut Ui, name: &str, width: f32, chosen: &mut Unit) -> Response {
    let mut is_chosen = false;
    let combo = ComboBox::from_id_salt(name)
        .width(width)
        .selected_text(chosen.symbol());
    let combo = combo.show_ui(ui, |ui| {
        ui.set_min_size(vec2(width, 0.0));
        for unit in Unit::ALL {
            is_chosen |= ui.selectable_value(chosen, unit, unit.symbol()).clicked();
        }
    });
    let mut menu = combo.response.accessible_name(name);
    if is_chosen {
        menu.mark_changed();
    }
    menu
}

/// The unit of everything that is measured, in the empty corner where the two axes
/// of the graph meet. One that is not on the menu came with the project, and cannot
/// be changed here.
pub fn beside_axes(ui: &mut Ui, session: &mut Session, graph: Rect) {
    let Some(mut unit) = session.unit() else {
        return;
    };
    let corner = Rect::from_two_pos(ui.max_rect().left_bottom(), graph.left_bottom()).shrink(2.0);
    ui.scope_builder(UiBuilder::new().max_rect(corner), |ui| {
        if !session.is_settled() {
            ui.disable();
        }
        ui.spacing_mut().button_padding.x = 4.0;
        ui.spacing_mut().icon_width = 9.0;
        let menu = menu(ui, "Unit of the graph", corner.width(), &mut unit);
        menu.on_hover_text("Show every length in another unit. What you marked stays the same.");
    });
    session.change_unit(unit);
}
