//! Saving and copying the graph as a picture.

use super::plugin::GraphLine;
use super::toolbox::Toolbox;
use crate::model::{Desk, Session, Step};
use eframe::egui::{ColorImage, Context, Ui};
use tracker_core::export::{NamedLine, PICTURES, Picture, PictureFormat};

/// Of the line in the menu.
pub const NAME: &str = "Save graph as picture";
/// Of the sign beside the graph. Both can be in sight.
pub const SIGN: &str = "Save or copy the graph";

#[derive(Clone, Copy)]
pub enum Wish {
    Save(&'static PictureFormat),
    Copy,
}

/// What can be done with the graph.
pub fn choices(ui: &mut Ui) -> Option<Wish> {
    let mut wish = None;
    for format in PICTURES {
        if ui.button(format!("{}…", format.name)).clicked() {
            wish = Some(Wish::Save(format));
        }
    }
    if ui.button("Copy graph").clicked() {
        wish = Some(Wish::Copy);
    }
    wish
}

pub fn is_possible(session: &Session) -> bool {
    session.step() == Step::Graph && session.has_graph()
}

/// Draws the graph as it is now, whatever is changed until the file has a name.
pub fn grant(wish: Wish, ctx: &Context, desk: &mut Desk, tools: &mut Toolbox) {
    let Some(session) = desk.session_mut() else {
        return;
    };
    let done = drawn(session, tools).and_then(|picture| match wish {
        Wish::Save(format) => {
            desk.ask_where_to_put(picture, format);
            Ok(())
        }
        Wish::Copy => {
            let pixels = picture.pixels().map_err(|why| why.to_string())?;
            let size = [pixels.width, pixels.height];
            ctx.copy_image(ColorImage::from_rgba_unmultiplied(size, &pixels.rgba));
            desk.notice = Some("Copied the graph".into());
            Ok(())
        }
    });
    if let Err(why) = done {
        desk.problem = Some(format!("The graph could not be drawn. {why}"));
    }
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
