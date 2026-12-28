//! Does what a person does, with the same events, and writes it down.

pub mod sample;

use eframe::egui::{
    DroppedFile, Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, UiBuilder, Vec2, pos2,
    vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::model::{Engine, Session, Step};
use tracker_app::native::{Native, Question};
use tracker_app::tools;
use tracker_app::ui::{Window, theme};
use tracker_core::geom::Point;

/// A 1366 by 768 screen where everything is twice the size.
pub const LAPTOP_AT_200: Vec2 = vec2(683.0, 384.0);
pub const LAPTOP: Vec2 = vec2(1366.0, 768.0);
/// No window can be made smaller.
pub const SMALLEST: Vec2 = vec2(480.0, 320.0);

pub struct Person<'a> {
    pub window: Harness<'a, Window>,
    /// Everything done so far, one action to a line, with places in points.
    pub did: Vec<String>,
}

/// A file as the system hands it over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|why| why.to_string())
    }
}

/// Unlike what is printed, this is not held back when the test passes.
pub fn tell(line: &str) {
    let line = format!("{line}\n");
    std::io::stderr().write_all(line.as_bytes()).unwrap();
}

fn starts(node: &AccessKitNode<'_>, name: &str) -> bool {
    node.label().is_some_and(|label| label.starts_with(name))
}

impl Person<'_> {
    pub fn at(size: Vec2) -> Self {
        Self::with(size, Box::new(Native::new(Arc::new(|| {}))))
    }

    pub fn with(size: Vec2, engine: Box<dyn Engine>) -> Self {
        Self::in_steps(0.25, size, engine)
    }

    /// With this many seconds from one drawing to the next.
    pub fn in_steps(seconds: f32, size: Vec2, engine: Box<dyn Engine>) -> Self {
        Self::at_window(seconds, size, Window::with_tools(engine, tools::all))
    }

    /// At a window made in another way, such as one with other tools.
    pub fn at_window(seconds: f32, size: Vec2, window: Window) -> Self {
        let window = Harness::builder()
            .with_size(size)
            .with_step_dt(seconds)
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, window: &mut Window| {
                    window.exchange(ui.ctx());
                    // The harness keeps a margin that the real window has not.
                    let all = ui.ctx().content_rect();
                    ui.set_clip_rect(all);
                    window.ui(&mut ui.new_child(UiBuilder::new().max_rect(all)));
                },
                window,
            );
        let did = Vec::new();
        let mut person = Self { window, did };
        person.look();
        person
    }

    /// Say how many actions it took so far, also when the test passes: a limit that holds
    /// only because the program did not ask must not go unseen.
    pub fn tell_actions(&self, what: &str, has_asked: bool) {
        let asked = if has_asked { "asked" } else { "did not ask" };
        tell(&format!("ACTIONS {what}: {}, {asked}", self.did.len()));
    }

    /// Let a few frames pass. The window may keep repainting while it works.
    pub fn look(&mut self) {
        self.window.run_steps(4);
    }

    pub fn session(&self) -> &Session {
        let desk = &self.window.state().desk;
        desk.session().expect("a clip is open")
    }

    pub fn wait(&mut self, what: &str, until: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !until(self) {
            let late = start.elapsed() > Duration::from_secs(60);
            assert!(!late, "waited for {what} after {:#?}", self.did);
            sleep(Duration::from_millis(5));
            self.window.step();
        }
        self.look();
    }

    pub fn shows_video(&self) -> bool {
        let window = self.window.state();
        window.desk.session().is_some() && window.is_showing_picture()
    }

    pub fn is_tracked(&self) -> bool {
        self.session().step() == Step::Graph && self.session().is_settled()
    }

    /// Click a control by the name on it, which must be inside the window.
    pub fn click(&mut self, name: &str) {
        let at = self.find(name);
        self.click_at(at);
    }

    pub fn find(&self, name: &str) -> Pos2 {
        let node = self.window.get_by_label(name);
        assert!(!node.accesskit_node().is_disabled(), "{name} is greyed out");
        let rect = node.rect();
        let all = self.window.ctx.content_rect();
        assert!(all.contains_rect(rect), "{name} is cut off: {rect:?}");
        rect.center()
    }

    /// Height of the graph itself, without the numbers around it.
    pub fn graph_height(&self) -> f32 {
        let is_graph = |node: &AccessKitNode<'_>| starts(node, "Graph of");
        self.window.get_by(is_graph).rect().height()
    }

    pub fn click_at(&mut self, at: Pos2) {
        self.did.push(format!("click {} {}", at.x, at.y));
        self.press_at(at);
        self.button(at, false);
        self.look();
    }

    /// Two clicks as fast as a hand makes them.
    pub fn double_click(&mut self, at: Pos2) {
        self.did.push(format!("double click {} {}", at.x, at.y));
        self.window.event(Event::PointerMoved(at));
        self.window.step();
        for _ in 0..2 {
            // In one frame, as each would take a quarter of a second here.
            let click = [true, false].map(|pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.window.input_mut().events.extend(click);
            self.window.step();
        }
        self.look();
    }

    /// Press a key, and let go of it two seconds later.
    pub fn hold(&mut self, key: Key) {
        self.did.push(format!("hold {key:?}"));
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for _ in 0..8 {
            self.window.event(event(true));
            self.window.step();
        }
        self.window.event(event(false));
        self.look();
    }

    pub fn click_on_video(&mut self, at: Point) {
        let at = self.on_screen(at);
        self.click_at(at);
    }

    /// Rest the pointer on the middle of the object and click it. If the program is not
    /// sure it asks, and a second click says yes. That one is made only if the circle on
    /// show is round the object, as nobody would say yes to another. Returns whether it
    /// asked.
    pub fn click_the_circle_at(&mut self, at: Point) -> bool {
        let on_screen = self.on_screen(at);
        self.window.event(Event::PointerMoved(on_screen));
        self.window.step();
        self.wait("a look there", |p| p.session().guess_here().is_some());
        let is_sure = self.session().found_here().is_some();
        let graph = self.graph_rect();
        self.click_at(on_screen);
        if is_sure {
            return false;
        }
        // Or the second click would be on something else.
        let now = (self.on_screen(at), self.graph_rect());
        assert_eq!(now, (on_screen, graph));
        self.say_yes_at(at);
        // Where several outlines hold the click, that one only chooses between them.
        if self.session().is_chosen() {
            self.say_yes_at(at);
        }
        true
    }

    /// Click the middle of the object right after typing the length, without Enter. That
    /// takes the length and shows a circle, and a second click says yes to it. That one is
    /// made only as in [`Self::click_the_circle_at`].
    pub fn click_twice_after_the_length(&mut self, at: Point) {
        let first = self.on_screen(at);
        self.click_at(first);
        self.wait("the question", |p| p.session().is_asking());
        assert!(self.session().object().marks.is_empty(), "nobody said yes");
        assert_eq!(self.on_screen(at), first, "the video moved under the hand");
        self.say_yes_at(at);
    }

    fn say_yes_at(&mut self, at: Point) {
        let shown = self.session().offered().expect("a circle to say yes to");
        let off = shown.centre.distance(at);
        let is_round_it = off < 0.25 * shown.radius;
        assert!(is_round_it, "{off} from the middle: {shown:?}");
        self.click_on_video(at);
    }

    fn graph_rect(&self) -> Option<Rect> {
        let is_graph = |node: &AccessKitNode<'_>| starts(node, "Graph of");
        self.window.query_by(is_graph).map(|graph| graph.rect())
    }

    pub fn drag_on_video(&mut self, from: Point, to: Point) {
        let (from, to) = (self.on_screen(from), self.on_screen(to));
        self.drag(from, to);
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        let line = format!("drag {} {} {} {}", from.x, from.y, to.x, to.y);
        self.did.push(line);
        self.press_at(from);
        for part in [0.3, 0.7, 1.0] {
            self.window.event(Event::PointerMoved(from.lerp(to, part)));
            self.window.step();
        }
        self.button(to, false);
        self.look();
    }

    /// As a slow computer hears of it: the last movement comes with the release.
    pub fn drag_heard_late(&mut self, from: Pos2, to: Pos2) {
        self.did
            .push(format!("drag {} {} {} {}", from.x, from.y, to.x, to.y));
        self.press_at(from);
        self.window.event(Event::PointerMoved(from.lerp(to, 0.5)));
        self.window.step();
        let let_go = Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        // Events that are queued would each get a frame of their own.
        let events = &mut self.window.input_mut().events;
        events.extend([Event::PointerMoved(to), let_go]);
        self.window.step();
        self.look();
    }

    /// As a careful hand does, moving a little from one frame to the next.
    pub fn drag_slowly(&mut self, from: Pos2, to: Pos2) {
        self.did
            .push(format!("drag {} {} {} {}", from.x, from.y, to.x, to.y));
        self.press_at(from);
        let steps = (from.distance(to) / 2.0).ceil() as usize;
        for step in 1..=steps {
            let at = from.lerp(to, step as f32 / steps as f32);
            self.window.event(Event::PointerMoved(at));
            self.window.step();
        }
        self.button(to, false);
        self.look();
    }

    /// The file dialog that the window has asked for.
    pub fn question(&mut self) -> Question {
        let desk = &mut self.window.state_mut().desk;
        let asked = desk.take_requests();
        assert_eq!(asked.len(), 1, "{asked:?} after {:#?}", self.did);
        Question::new(asked[0], desk)
    }

    pub fn answer(&mut self, question: Question, path: &Path) {
        self.did.push("choose a file".into());
        question.answer(&mut self.window.state_mut().desk, Some(path.into()));
        self.look();
    }

    /// Whether a text is on show that has this in it.
    pub fn sees(&self, text: &str) -> bool {
        let has = |node: &AccessKitNode<'_>| {
            node.role() == Role::Label && node.value().is_some_and(|value| value.contains(text))
        };
        self.window.query_all_by(has).next().is_some()
    }

    pub fn drop_file(&mut self, path: &Path) {
        self.drop_files(&[path.to_owned()]);
    }

    /// Several at once.
    pub fn drop_files(&mut self, paths: &[PathBuf]) {
        self.did.push("drop files".into());
        for path in paths {
            let file = Arc::new(Dropped(path.clone()));
            self.window.input_mut().dropped_files.push(file);
        }
        self.look();
    }

    pub fn type_text(&mut self, text: &str) {
        self.did.push(format!("type {text}"));
        self.window.event(Event::Text(text.into()));
        self.look();
    }

    pub fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
    }

    pub fn press_with(&mut self, held: Modifiers, key: Key) {
        self.did.push(format!("key {key:?}"));
        self.window.key_press_modifiers(held, key);
        self.look();
    }

    /// Move the keyboard to the control whose name starts like this.
    pub fn tab_to(&mut self, name: &str) {
        let here = |node: &AccessKitNode<'_>| node.is_focused() && starts(node, name);
        for _ in 0..60 {
            self.press(Key::Tab);
            if self.window.query_by(here).is_some() {
                return;
            }
        }
        panic!("the keyboard never reached {name}");
    }

    /// Where a point of the video is on the screen.
    pub fn on_screen(&self, at: Point) -> Pos2 {
        let video = self
            .window
            .get_by(|node| node.role() == Role::Canvas && starts(node, "Video"));
        let (rect, clip) = (video.rect(), &self.session().clip);
        let part = |at: f64, all: usize| at as f32 / all as f32;
        let (x, y) = (part(at.x, clip.width), part(at.y, clip.height));
        pos2(
            rect.min.x + x * rect.width(),
            rect.min.y + y * rect.height(),
        )
    }

    fn press_at(&mut self, at: Pos2) {
        self.window.event(Event::PointerMoved(at));
        self.window.step();
        self.button(at, true);
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.window.step();
    }
}
