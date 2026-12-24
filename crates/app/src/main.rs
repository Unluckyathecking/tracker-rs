//! Opens the window.

// Without this Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::ViewportBuilder;
use std::path::PathBuf;
use tracker_app::{NAME, native::Shell};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1200.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        NAME,
        options,
        Box::new(|cc| Ok(Box::new(Shell::new(&cc.egui_ctx, file)))),
    )
}
