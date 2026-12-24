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
