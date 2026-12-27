#[allow(dead_code)]
mod person;
use person::{LAPTOP, Person};
use eframe::egui::Key;
use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};
const RATE: f64 = 60.0; const HIT: f64 = 28.4 / RATE; const METRE: f64 = 260.0; const G: f64 = 9.81;
fn place(t: f64) -> Point {
    let h = if t < HIT { G*(HIT*HIT-t*t)/2.0 } else { let s=t-HIT; 0.8*G*HIT*s - G*s*s/2.0 };
    Point::new(200.0+0.5*METRE*t, 420.0-METRE*h)
}
#[test]
fn margin() {
    for q in [2u8, 3, 5] { for seed in [0u64, 1000, 2000] {
        let dir = tempfile::tempdir().unwrap(); let path = dir.path().join("b.mp4");
        let scene = Scene::default();
        let pics = (0..60usize).map(|f| scene.render(Pose{centre: place(f as f64/RATE), angle: 0.3}, f as u64+seed));
        encode(&path, RATE, Codec::Mpeg4{quality:q.into()}, None, pics).unwrap();
        let mut p = Person::at(LAPTOP);
        p.drop_file(&path); p.wait("open", |p| p.shows_video());
        p.drag_on_video(Point::new(100.0,450.0), Point::new(360.0,450.0)); p.type_text("1"); p.press(Key::Enter);
        let on = p.on_screen(place(0.0));
        p.window.event(eframe::egui::Event::PointerMoved(on)); p.window.step();
        p.wait("a look", |p| p.session().guess_here().is_some());
        eprintln!("GUESS q{q} seed{seed} {:?}", p.session().guess_here());
        let asked = p.click_the_circle_at(place(0.0));
        for _ in 0..3000 { if p.session().is_settled() && (p.is_tracked() || p.session().trouble().is_some()) { break; } std::thread::sleep(std::time::Duration::from_millis(5)); p.window.step(); }
        let s = p.session();
        eprintln!("MARGIN q{q} seed{seed} asked={asked} tracked={} marks={} frame={} asking={} trouble={}", p.is_tracked(), s.object().marks.len(), s.frame(), s.is_asking(), s.trouble().map_or(String::new(), |t| format!("{t:?}")));
    }}
}
