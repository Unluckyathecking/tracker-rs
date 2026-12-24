//! Learning when the graphics have drawn a picture.

use eframe::egui::{PaintCallback, Painter, Rect, Vec2};
use eframe::egui_glow::CallbackFn;
use std::sync::Arc;

/// OpenGL returns from drawing before it is done. Reading one pixel waits for all of
/// it.
pub fn by_opengl(painter: &Painter, done: Box<dyn Fn() + Send + Sync>) {
    let read = CallbackFn::new(move |_, painter| {
        painter.read_screen_rgba([1, 1]);
        done();
    });
    painter.add(PaintCallback {
        rect: Rect::from_min_size(painter.clip_rect().min, Vec2::splat(1.0)),
        callback: Arc::new(read),
    });
}
