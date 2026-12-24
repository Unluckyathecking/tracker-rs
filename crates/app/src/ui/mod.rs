pub mod theme;

use crate::model::{Desk, Engine};
use eframe::egui::{Context, Ui};

pub struct Window {
    pub desk: Desk,
    engine: Box<dyn Engine>,
}

impl Window {
    pub fn new(engine: Box<dyn Engine>) -> Self {
        Self {
            desk: Desk::default(),
            engine,
        }
    }

    pub fn exchange(&mut self, _ctx: &Context) {
        self.desk.exchange(&mut *self.engine, |_| {});
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        ui.label("");
    }
}
