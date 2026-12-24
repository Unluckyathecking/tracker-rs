//! Opens the window.

// Without this Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{IconData, ViewportBuilder};
use std::cell::Cell;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use tracker_app::NAME;
use tracker_app::native::{OPENING_SIZE, Shell, ask_for_x11, what_went_wrong};

/// macOS takes the icon of the app's own bundle, if none is given here.
fn icon() -> IconData {
    if cfg!(target_os = "macos") {
        return IconData::default();
    }
    // Without its icon the program is as useful as with it.
    eframe::icon_data::from_png_bytes(include_bytes!("icon.png")).unwrap_or_default()
}

fn main() -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon())
            .with_inner_size(OPENING_SIZE)
            .with_min_inner_size([480.0, 320.0]),
        event_loop_builder: ask_for_x11(),
        ..Default::default()
    };
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    let was_open = Rc::new(Cell::new(false));
    let opened = Rc::clone(&was_open);
    let run = eframe::run_native(
        NAME,
        options,
        Box::new(move |cc| {
            opened.set(true);
            Ok(Box::new(Shell::new(&cc.egui_ctx, file)))
        }),
    );
    let Err(why) = run else {
        return ExitCode::SUCCESS;
    };
    // There may be nowhere to write to.
    let _ = writeln!(
        std::io::stderr(),
        "{}",
        what_went_wrong(was_open.get(), &why)
    );
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_can_be_read() {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("icon.png")).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
