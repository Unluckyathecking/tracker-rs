//! Counts what is worked out, and for how long, on the thread that draws. For measuring
//! only.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

type Table = BTreeMap<&'static str, (u64, Duration)>;

thread_local! {
    static TABLE: RefCell<Table> = const { RefCell::new(BTreeMap::new()) };
}

pub struct Timer(&'static str, Instant);

/// Counts once, and times until it is dropped. Times include what is inside.
pub fn time(name: &'static str) -> Timer {
    Timer(name, Instant::now())
}

pub fn add(name: &'static str, took: Duration) {
    TABLE.with_borrow_mut(|table| {
        let entry = table.entry(name).or_default();
        entry.0 += 1;
        entry.1 += took;
    });
}

pub fn take() -> Table {
    TABLE.take()
}

impl Drop for Timer {
    fn drop(&mut self) {
        add(self.0, self.1.elapsed());
    }
}

/// A line for each frame of the real program: when it began, and how long the last one took
/// in the window's own code, and in all but waiting for the screen.
pub fn frame(took: Option<f32>) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<std::fs::File>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| std::fs::File::create(std::env::var_os("LAB_FRAMES")?).ok());
    let Some(mut file) = file.as_ref() else {
        return;
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let table = take();
    let of = |name| table.get(name).map_or(0.0, |(_, took)| took.as_secs_f64());
    let ours = of("window") + of("exchange");
    let _ = writeln!(
        file,
        "{:.6} {ours:.6} {:.6}",
        now.map_or(0.0, |now| now.as_secs_f64()),
        took.unwrap_or(0.0)
    );
}
