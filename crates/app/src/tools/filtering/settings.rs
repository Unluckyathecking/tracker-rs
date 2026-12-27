//! The words for each filter, and what can be set.

use crate::model::Session;
use crate::ui::say;
use eframe::egui::{Response, Slider, SliderClamping, Ui};
use eframe::emath::{Numeric, format_with_decimals_in_range};
use std::cell::RefCell;
use std::ops::RangeInclusive;
use tracker_core::filters::{
    Average, Background, Combine, Deinterlace, Field, Filter, Greyscale, Levels, Negative, Object,
    Shades, Strobe, Trails,
};

use tracker_core::notation::{self, written};

/// The most frames that a filter can combine.
const MOST_FRAMES: usize = 50;

/// Its name, and what it does.
pub fn words(filter: &Filter) -> (&'static str, &'static str) {
    match filter {
        Filter::Levels(_) => (
            "Brightness and contrast",
            "Makes the picture brighter or darker, and differences stronger or weaker.",
        ),
        Filter::Greyscale(_) => ("Without colour", "Leaves only the brightness."),
        Filter::Negative(_) => ("Negative", "Swaps light and dark."),
        Filter::Shades(_) => (
            "Shadows and highlights",
            "Changes the dark and the light parts separately. Nothing turns full black or white.",
        ),
        Filter::Background(_) => (
            "Take away the background",
            "What looks as it does in one chosen frame turns black. Choose a frame without the object.",
        ),
        Filter::Average(_) => (
            "Combine frames",
            "Averages each frame with those before it against noise, or adds them up if the clip is very dark.",
        ),
        Filter::Trails(_) => (
            "Trails",
            "Shows where the object has just been, fading with time.",
        ),
        Filter::Strobe(_) => (
            "Strobe",
            "Shows the object at its places in every so many frames.",
        ),
        Filter::Deinterlace(_) => (
            "Take away stripes",
            "For video from older cameras, where a moving object looks like a comb.",
        ),
    }
}

/// One of each, with settings that show what it does.
pub fn beginnings(session: &Session) -> Vec<Filter> {
    let object = Object::Light;
    vec![
        Filter::Levels(Levels {
            brightness: 0.0,
            contrast: 1.5,
        }),
        Filter::Shades(Shades {
            shadows: 0.5,
            highlights: 0.0,
        }),
        Filter::Greyscale(Greyscale {}),
        Filter::Negative(Negative {}),
        Filter::Background(Background {
            frame: session.frame(),
            object,
        }),
        Filter::Average(Average {
            frames: 3,
            combine: Combine::Mean,
        }),
        Filter::Trails(Trails { frames: 10, object }),
        Filter::Strobe(Strobe {
            every: 5,
            flashes: 10,
            object,
        }),
        Filter::Deinterlace(Deinterlace { keep: Field::Top }),
    ]
}

/// The settings of the filter with this number. Returns what has been done to them.
pub fn show(ui: &mut Ui, session: &Session, number: usize, filter: &mut Filter) -> Done {
    let mut row = Row {
        ui,
        number,
        done: Done::default(),
    };
    match filter {
        Filter::Greyscale(_) | Filter::Negative(_) => {}
        Filter::Levels(set) => {
            row.slide("Brightness", &mut set.brightness, -128.0..=128.0, |s| {
                s.step_by(1.0).fixed_decimals(0)
            });
            row.slide("Contrast", &mut set.contrast, 0.1..=10.0, |s| {
                s.logarithmic(true).fixed_decimals(2)
            });
        }
        Filter::Shades(set) => {
            row.slide("Shadows", &mut set.shadows, -1.0..=1.0, |s| {
                s.fixed_decimals(2)
            });
            row.slide("Highlights", &mut set.highlights, -1.0..=1.0, |s| {
                s.fixed_decimals(2)
            });
        }
        Filter::Background(set) => {
            background(&mut row, session, set);
            row.object(&mut set.object);
        }
        Filter::Average(set) => {
            row.slide("Frames", &mut set.frames, 2..=MOST_FRAMES, |s| s);
            let ways = [(Combine::Mean, "Average"), (Combine::Sum, "Add up")];
            row.choose(&mut set.combine, &ways);
        }
        Filter::Trails(set) => {
            row.slide("Frames", &mut set.frames, 2..=MOST_FRAMES, |s| s);
            row.object(&mut set.object);
        }
        Filter::Strobe(set) => {
            // Further apart than the clip is long, none would show.
            let most = session.clip.last().clamp(1, 10_000).max(set.every);
            row.slide("Every so many frames", &mut set.every, 1..=most, |s| {
                s.logarithmic(true)
            });
            row.slide("Flashes", &mut set.flashes, 1..=MOST_FRAMES, |s| s);
            row.object(&mut set.object);
        }
        Filter::Deinterlace(set) => {
            let lines = [(Field::Top, "Odd lines"), (Field::Bottom, "Even lines")];
            row.choose(&mut set.keep, &lines);
        }
    }
    row.done
}

fn background(row: &mut Row<'_>, session: &Session, set: &mut Background) {
    let time = session.clock(set.frame);
    let (ui, number) = (&mut *row.ui, row.number);
    ui.label(format!("Takes away the frame at {time}."));
    let is_same = session.frame() == set.frame;
    if is_same {
        say(ui, "That frame is on show, so all of it is black.", true);
    }
    let button = ui.button("Use the frame on show");
    let button = button.accessible_name(format!("{number}. Use the frame on show"));
    if button.clicked() && !is_same {
        set.frame = session.frame();
        row.done.is_over = true;
    }
}

struct Row<'a> {
    ui: &'a mut Ui,
    /// Of the filter, to tell its settings from those of another of the same kind.
    number: usize,
    done: Done,
}

#[derive(Default)]
pub struct Done {
    /// Whether a change has come to its end.
    pub is_over: bool,
    /// If a number was typed, what is wrong with it.
    pub typed: Option<Option<String>>,
}

impl Row<'_> {
    fn name(&self, response: Response, name: &str) -> Response {
        response.accessible_name(format!("{}. {name}", self.number))
    }

    fn slide<N: Numeric>(
        &mut self,
        name: &str,
        value: &mut N,
        range: RangeInclusive<N>,
        more: impl FnOnce(Slider<'_>) -> Slider<'_>,
    ) {
        let typed = RefCell::new(None);
        let slider = Slider::new(value, range)
            // Or "1" would count on the way to "15".
            .update_while_editing(false)
            .clamping(SliderClamping::Always)
            .custom_formatter(|value, places| {
                written(&format_with_decimals_in_range(value, places))
            })
            .custom_parser(|text| {
                let read = notation::number(text);
                typed.replace(Some(read.clone().err()));
                read.ok()
            })
            .text(name);
        let slider = self.ui.add(more(slider));
        self.done.typed = typed.take().or(self.done.typed.take());
        self.done.is_over |= slider.drag_stopped() || slider.lost_focus();
        self.name(slider, name);
    }

    fn choose<T: Copy + PartialEq>(&mut self, value: &mut T, ways: &[(T, &str)]) {
        for (way, name) in ways {
            let radio = self.ui.radio(*value == *way, *name);
            if self.name(radio, name).clicked() && *value != *way {
                *value = *way;
                self.done.is_over = true;
            }
        }
    }

    fn object(&mut self, object: &mut Object) {
        let ways = [
            (Object::Light, "Object lighter than behind it"),
            (Object::Dark, "Object darker than behind it"),
        ];
        self.choose(object, &ways);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;
    use tracker_core::filters::{Chain, Clip};

    /// The compiler asks for the words of a new filter, but not for its place in the menu.
    #[test]
    fn every_filter_can_be_added_and_works() {
        let session = session();
        let clip = Clip {
            width: session.clip.width,
            height: session.clip.height,
            frames: session.clip.times.len(),
        };
        let names = |filters: Vec<Filter>| {
            let mut names: Vec<_> = filters.iter().map(|filter| words(filter).0).collect();
            names.sort_unstable();
            names
        };
        assert_eq!(names(beginnings(&session)), names(Filter::examples(clip)));
        for filter in beginnings(&session) {
            assert!(Chain::new(&[filter], clip).is_ok());
        }
    }
}
