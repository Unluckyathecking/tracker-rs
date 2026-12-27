//! Saving and copying the graph as a picture.

use super::plugin::GraphLine;
use super::toolbox::Toolbox;
use crate::model::{Desk, Session, Step};
use eframe::egui::{Button, ColorImage, Context, Separator, Ui};
use tracker_core::export::{NamedLine, PICTURES, Picture, PictureFormat};

/// Of the line in the menu.
pub const NAME: &str = "Save graph as picture";
/// Of the sign beside the graph. Both can be in sight.
pub const SIGN: &str = "Save or copy the graph";

#[derive(Clone, Copy)]
enum What {
    Save(&'static PictureFormat),
    Copy,
}

#[derive(Clone, Copy)]
pub struct Wish {
    what: What,
    /// Every graph, one under the other, and not only the chosen one.
    is_of_all: bool,
}

/// What can be done with the graph, or with the chosen one and with all of them.
pub fn choices(ui: &mut Ui, (has_chosen, has_several): (bool, bool)) -> Option<Wish> {
    let mut wish = None;
    for is_of_all in [false, true] {
        if is_of_all && !has_several {
            continue;
        }
        if is_of_all {
            ui.add(Separator::default().spacing(4.0));
        }
        // The others may have points enough when the chosen one has not.
        let can = is_of_all || has_chosen;
        for format in PICTURES {
            let name = match is_of_all {
                true => format!("All graphs, {}…", format.name),
                false => format!("{}…", format.name),
            };
            if ui.add_enabled(can, Button::new(name)).clicked() {
                let what = What::Save(format);
                wish = Some(Wish { what, is_of_all });
            }
        }
        let name = match is_of_all {
            true => "Copy all graphs",
            false => "Copy graph",
        };
        if ui.add_enabled(can, Button::new(name)).clicked() {
            let what = What::Copy;
            wish = Some(Wish { what, is_of_all });
        }
    }
    wish
}

pub fn is_possible(session: &Session) -> bool {
    session.step() == Step::Graph && session.has_any_graph()
}

/// What [`choices`] has to know: whether the chosen graph can be drawn, and whether there are
/// more.
pub fn there_is(session: &Session) -> (bool, bool) {
    (session.has_graph(), session.graphs().len() > 1)
}

/// Draws the graph as it is now, whatever is changed until the file has a name.
pub fn grant(wish: Wish, ctx: &Context, desk: &mut Desk, tools: &mut Toolbox) {
    let Some(session) = desk.session_mut() else {
        return;
    };
    let drawn = match wish.is_of_all {
        true => all_drawn(session, tools),
        false => drawn(session, tools),
    };
    let done = drawn.and_then(|picture| match wish.what {
        What::Save(format) => {
            desk.ask_where_to_put(picture, format);
            Ok(())
        }
        What::Copy => {
            let pixels = picture.pixels().map_err(|why| why.to_string())?;
            let size = [pixels.width, pixels.height];
            ctx.copy_image(ColorImage::from_rgba_unmultiplied(size, &pixels.rgba));
            desk.notice = Some(match wish.is_of_all {
                true => "Copied all graphs".into(),
                false => "Copied the graph".into(),
            });
            Ok(())
        }
    });
    if let Err(why) = done {
        desk.problem = Some(format!("The graph could not be drawn. {why}"));
    }
}

/// From the top as on the screen. What a tool draws is on the chosen one.
fn all_drawn(session: &Session, tools: &mut Toolbox) -> Result<Picture, String> {
    let mut graphs = session.other_pictures()?;
    if session.has_graph() || graphs.is_empty() {
        graphs.push((session.chosen_graph(), drawn(session, tools)?));
    }
    graphs.sort_by_key(|(place, _)| *place);
    let graphs = graphs.into_iter().map(|(_, picture)| picture);
    Picture::under_one_another(graphs).ok_or(session.too_few_points().into())
}

fn drawn(session: &Session, tools: &mut Toolbox) -> Result<Picture, String> {
    // The curve is put away while a tool has the graph.
    let is_taken = tools.takes_graph(session);
    let mut picture = session.picture(!is_taken)?;
    let lines = tools.graph_lines(session).into_iter();
    let lines = lines.map(|GraphLine { name, points }| NamedLine { name, points });
    picture.lines = lines.collect();
    if is_taken {
        picture.part = tools.part_of_picture(session);
    }
    Ok(picture)
}
