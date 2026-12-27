//! Regions followed through the clip: what has been read of them, and reading the rest.

use super::model::{KEY, Patch, encoding};
use crate::model::{Session, Work};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tracker_core::light::{Encoding, Reading, brightness};
use tracker_core::video::{Picture, Video};

/// Regions whose readings are kept, those last read. Undoing a change then needs no second
/// reading.
const KEPT: usize = 24;

type Frames = BTreeMap<usize, Reading>;

/// What has been read so far, by frame.
#[derive(Default)]
pub struct Readings {
    done: Vec<(Patch, Frames)>,
    /// Frames whose pictures cannot be decoded.
    missing: BTreeSet<usize>,
    going: Option<Going>,
    /// The table has not been told of the last readings yet.
    is_new: bool,
}

/// Reading that goes on in the background.
struct Going {
    regions: Vec<Patch>,
    /// How many frames there are to read.
    all: usize,
    so_far: Arc<SoFar>,
}

#[derive(Default)]
struct SoFar {
    /// A frame, and a reading for each of the regions.
    read: Mutex<Vec<(usize, Vec<Reading>)>>,
    /// Stop, and keep what there is.
    is_enough: AtomicBool,
}

impl SoFar {
    fn with<T>(&self, look: impl FnOnce(&mut Vec<(usize, Vec<Reading>)>) -> T) -> T {
        look(&mut self.read.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What reading came to.
pub struct Ended {
    /// Which reading it was.
    so_far: Arc<SoFar>,
    /// Frames that should have had a picture and had none.
    missing: BTreeSet<usize>,
}

/// The same place on the picture, whatever its number.
fn is_same(a: &Patch, b: &Patch) -> bool {
    (a.shape, a.a, a.b) == (b.shape, b.a, b.b)
}

/// The frames that count, as in the graph and the table.
pub fn used(session: &Session) -> Vec<usize> {
    let (first, last) = session.used_part();
    (first..=last)
        .filter(|frame| session.uses(*frame))
        .collect()
}

impl Readings {
    fn finished(&self, region: &Patch) -> Option<&Frames> {
        let found = self.done.iter().find(|(of, _)| is_same(of, region));
        found.map(|(_, frames)| frames)
    }

    /// Only what is there for good. More may be coming.
    pub fn in_frame(&self, region: &Patch, frame: usize) -> Option<Reading> {
        self.finished(region)?.get(&frame).copied()
    }

    /// In the frames that count, with what is still coming.
    pub fn of(&self, session: &Session, region: &Patch) -> Vec<(usize, Reading)> {
        let mut frames = self.finished(region).cloned().unwrap_or_default();
        if let Some(going) = &self.going
            && let Some(k) = going.regions.iter().position(|of| is_same(of, region))
        {
            let add = |read: &mut Vec<(usize, Vec<Reading>)>| {
                frames.extend(read.iter().map(|(frame, of)| (*frame, of[k])));
            };
            going.so_far.with(add);
        }
        frames.retain(|frame, _| session.is_in_part(*frame) && session.uses(*frame));
        frames.into_iter().collect()
    }

    /// The frames that have not been read for one of these.
    fn to_read(&self, session: &Session, regions: &[Patch]) -> BTreeSet<usize> {
        let mut frames = used(session);
        frames.retain(|frame| {
            let has = |region| self.in_frame(region, *frame).is_some();
            !self.missing.contains(frame) && !regions.iter().all(has)
        });
        frames.into_iter().collect()
    }

    pub fn is_whole(&self, session: &Session, regions: &[Patch]) -> bool {
        self.to_read(session, regions).is_empty()
    }

    /// How many of how many frames have been read, if that is going on.
    pub fn progress(&self) -> Option<(usize, usize)> {
        let going = self.going.as_ref()?;
        Some((going.so_far.with(|read| read.len()), going.all))
    }

    /// Read what is missing. It takes the place of any reading that is going on, and keeps
    /// what that has found.
    pub fn start(&mut self, session: &mut Session, regions: &[Patch]) {
        self.keep();
        let unread = |region: &&Patch| !self.is_whole(session, &[**region]);
        let regions: Vec<Patch> = regions.iter().filter(unread).copied().collect();
        let frames = self.to_read(session, &regions);
        if frames.is_empty() {
            return;
        }
        let so_far = Arc::new(SoFar::default());
        self.going = Some(Going {
            regions: regions.clone(),
            all: frames.len(),
            so_far: so_far.clone(),
        });
        let encoding = encoding(session);
        session.start_work(Work::new(KEY, move |video, is_wanted| {
            let missing = read(video, encoding, &regions, &frames, is_wanted, &so_far)?;
            let so_far = so_far.clone();
            Ok(Ended { so_far, missing })
        }));
    }

    /// Ask it to stop. It ends as if it were done, and what it has read is kept.
    pub fn stop(&self) {
        if let Some(going) = &self.going {
            going.so_far.is_enough.store(true, Ordering::Relaxed);
        }
    }

    /// Reading has ended, or something else takes its place.
    fn keep(&mut self) {
        let Some(going) = self.going.take() else {
            return;
        };
        let read = going.so_far.with(std::mem::take);
        for (k, region) in going.regions.iter().enumerate() {
            let at = self.done.iter().position(|(of, _)| is_same(of, region));
            let mut frames = at.map_or_else(Frames::new, |at| self.done.remove(at).1);
            frames.extend(read.iter().map(|(frame, of)| (*frame, of[k])));
            self.done.push((*region, frames));
        }
        let old = self.done.len().saturating_sub(KEPT);
        self.done.drain(..old);
    }

    /// Reading has come to its end. False if this was an earlier one, whose place the one
    /// that is going on has taken. The session then hears no more of that.
    pub fn end(&mut self, ended: &Ended) -> bool {
        let is_this = |going: &Going| Arc::ptr_eq(&going.so_far, &ended.so_far);
        let is_last = self.going.as_ref().is_some_and(is_this);
        self.keep();
        self.missing.extend(&ended.missing);
        is_last
    }

    /// Reading failed. What there was until then is kept.
    pub fn fail(&mut self) {
        self.keep();
    }

    /// Another tool has the clip now. Returns whether that stopped anything. What there was
    /// until then is kept.
    pub fn was_stopped(&mut self, session: &Session) -> bool {
        let is_stopped = self.going.is_some() && !session.is_working(KEY);
        if is_stopped {
            self.keep();
            self.is_new = true;
        }
        is_stopped
    }

    /// Stop if none of the regions that are being read is still there. They may come back
    /// with an undo, so what there was until then is kept.
    pub fn give_up_unless(&mut self, session: &mut Session, there: &[Patch]) {
        let is_there = |region: &Patch| there.iter().any(|other| is_same(region, other));
        let going = self.going.as_ref();
        if going.is_some_and(|going| !going.regions.iter().any(is_there)) {
            session.stop_work(KEY);
            self.keep();
            self.is_new = true;
        }
    }

    /// Whether the table has something to hear, once.
    pub fn take_new(&mut self) -> bool {
        std::mem::take(&mut self.is_new)
    }
}

#[cfg(test)]
impl Readings {
    /// As if this frame had been read just now.
    pub fn pretend_to_read(&self, frame: usize) {
        let going = self.going.as_ref().unwrap();
        let light = tracker_core::light::Light {
            red: 1.0,
            green: 1.0,
            blue: 1.0,
            overall: 1.0,
        };
        let reading = Reading {
            mean: light,
            spread: light,
            pixels: 1,
            clipped: 0,
            black: 0,
            cut_off: false,
        };
        let of = vec![reading; going.regions.len()];
        going.so_far.with(|read| read.push((frame, of)));
    }
}

/// Returns the frames that should have had a picture and had none.
fn read(
    video: &Video,
    encoding: Encoding,
    regions: &[Patch],
    frames: &BTreeSet<usize>,
    is_wanted: &dyn Fn() -> bool,
    so_far: &SoFar,
) -> Result<BTreeSet<usize>, String> {
    let shapes: Vec<_> = regions.iter().map(Patch::region).collect();
    let mut missing = frames.clone();
    let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
        return Ok(missing);
    };
    let failed = |why: &dyn std::fmt::Display| format!("The clip could not be read: {why}");
    let pictures = video.frames(*first, Picture::Yuv);
    for picture in pictures.map_err(|why| failed(&why))? {
        if !is_wanted() || so_far.is_enough.load(Ordering::Relaxed) {
            return Ok(BTreeSet::new());
        }
        let picture = picture.map_err(|why| failed(&why))?;
        let frame = picture.index;
        if frame > *last {
            break;
        }
        if !missing.remove(&frame) {
            continue;
        }
        let image = picture.into_yuv();
        let image = image.ok_or_else(|| failed(&"a picture has another size."))?;
        let mut found = Vec::with_capacity(shapes.len());
        for shape in &shapes {
            found.push(brightness(&image, encoding, shape).map_err(|why| why.to_string())?);
        }
        so_far.with(|read| read.push((frame, found)));
    }
    Ok(missing)
}
