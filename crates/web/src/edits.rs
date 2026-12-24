//! Which part of an MP4 or MOV file is meant to be shown.
//!
//! A phone that trims a clip keeps the pictures cut off and adds an edit list saying
//! where to start and stop. Browsers and their libraries do not pass that on in full,
//! so it is read here, by the rules ffmpeg follows.

use std::ops::Range;
use thiserror::Error;

/// Times shown, in ticks of the track, counted from the start of its first edit.
pub type Shown = Range<i64>;

/// A file without edits shows everything.
pub const ALL: Shown = i64::MIN..i64::MAX;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    #[error(
        "This clip is joined from several pieces or has its speed changed, which the browser version cannot time exactly. Use the original clip, or open this one in the desktop version."
    )]
    Several,
    #[error("The description of this clip inside its file is damaged.")]
    Damaged,
}

/// What is shown of the first video track, from the contents of the file's `moov` box.
/// The page passes over a track that does not describe its pictures, so this must too.
pub fn shown(moov: &[u8]) -> Result<Shown, EditError> {
    let trak = boxes(moov, b"trak")
        .find(|trak| {
            let kind = find(trak, &[b"mdia", b"hdlr"]).and_then(|body| body.get(8..12));
            let described = find(trak, &[b"mdia", b"minf", b"stbl", b"stsd"]);
            let count = described.and_then(|body| u32_at(body, 4)).unwrap_or(0);
            kind == Some(b"vide") && count > 0
        })
        .ok_or(EditError::Damaged)?;
    let Some(list) = find(trak, &[b"edts", b"elst"]) else {
        return Ok(ALL);
    };
    // Files written in fragments list no frames here. Edits do not hide any of theirs.
    let listed = find(trak, &[b"mdia", b"minf", b"stbl", b"stts"]).and_then(|b| u32_at(b, 4));
    if listed.is_none_or(|count| count == 0) {
        return Ok(ALL);
    }
    let film = find(moov, &[b"mvhd"]).and_then(after_dates);
    let ticks = find(trak, &[b"mdia", b"mdhd"]).and_then(after_dates);
    let (Some(film @ 1..), Some(ticks @ 1..)) = (film, ticks) else {
        return Err(EditError::Damaged);
    };
    let convert = |time: f64| (time / film as f64 * ticks as f64).round() as i64;
    let edits = edits(list).ok_or(EditError::Damaged)?;
    let waits = edits.iter().take_while(|edit| edit.from == -1).count();
    let wait = edits[..waits].iter().map(|edit| edit.length as f64).sum();
    match &edits[waits..] {
        [] if waits == 0 => Ok(ALL),
        [edit] if edit.normal_speed && edit.from >= 0 => {
            let start = convert(wait);
            Ok(start..start.saturating_add(convert(edit.length as f64)))
        }
        _ => Err(EditError::Several),
    }
}

struct Edit {
    /// In units of the whole film.
    length: i64,
    /// In ticks of the track, or -1 for a wait with nothing shown.
    from: i64,
    normal_speed: bool,
}

fn edits(list: &[u8]) -> Option<Vec<Edit>> {
    const ONE: u32 = 1 << 16;
    let long = *list.first()? == 1;
    let count = u32_at(list, 4)? as usize;
    let entries = list.get(8..)?.chunks_exact(if long { 20 } else { 12 });
    let edits = entries.take(count).map(|entry| {
        let (length, from, speed) = if long {
            (i64_at(entry, 0)?, i64_at(entry, 8)?, 16)
        } else {
            let from = u32_at(entry, 4)?.cast_signed();
            (u32_at(entry, 0)?.into(), from.into(), 8)
        };
        Some(Edit {
            length: (0..1 << 48).contains(&length).then_some(length)?,
            from,
            normal_speed: u32_at(entry, speed)? == ONE,
        })
    });
    edits.collect()
}

/// The number that follows the two dates in `mvhd` and `mdhd`: ticks a second.
fn after_dates(body: &[u8]) -> Option<u32> {
    u32_at(body, if *body.first()? == 1 { 20 } else { 12 })
}

/// The first box at the end of a path of names.
fn find<'a>(body: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter()
        .try_fold(body, |body, name| boxes(body, name).next())
}

/// Contents of each box of this name directly inside another.
fn boxes<'a>(mut rest: &'a [u8], name: &[u8; 4]) -> impl Iterator<Item = &'a [u8]> + use<'a> {
    let name = *name;
    std::iter::from_fn(move || {
        loop {
            let (head, size) = match u32_at(rest, 0)? {
                0 => (8, rest.len()),
                1 => (16, usize::try_from(i64_at(rest, 8)?).ok()?),
                size => (8, size as usize),
            };
            let found = rest.get(4..8)? == name;
            let body = rest.get(head..size)?;
            rest = &rest[size..];
            if found {
                return Some(body);
            }
        }
    })
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes))
}

fn i64_at(bytes: &[u8], at: usize) -> Option<i64> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(i64::from_be_bytes(*bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
        let body = parts.concat();
        let size = (body.len() as u32 + 8).to_be_bytes();
        [&size, name.as_slice(), &body].concat()
    }

    fn numbers(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    /// Video at 15360 ticks a second in a film of 1000. Before it are sound and a video
    /// without a description, after it another video, all with edits of their own.
    fn moov(edits: Option<&[u8]>, frames: u32) -> Vec<u8> {
        let track = |kind: &[u8; 4], described: u32, edits: Option<&[u8]>| {
            let kinds = make(b"stsd", &[&numbers(&[0, described])]);
            let times = make(b"stts", &[&numbers(&[0, frames])]);
            let table = make(b"minf", &[&make(b"stbl", &[&kinds, &times])]);
            let clock = make(b"mdhd", &[&numbers(&[0, 0, 0, 15_360, 0])]);
            let edits = edits.map(|list| make(b"edts", &[&make(b"elst", &[list])]));
            let handler = make(b"hdlr", &[&numbers(&[0, 0]), kind, &numbers(&[0, 0, 0])]);
            let media = make(b"mdia", &[&clock, &handler, &table]);
            make(b"trak", &[&edits.unwrap_or_default(), &media])
        };
        let clock = make(b"mvhd", &[&numbers(&[0, 0, 0, 1000, 0])]);
        let other = list(&[[500, 7]], NORMAL);
        let other = |kind, described| track(kind, described, Some(&other));
        let (sound, blank) = (other(b"soun", 1), other(b"vide", 0));
        [
            clock,
            sound,
            blank,
            track(b"vide", 1, edits),
            other(b"vide", 1),
        ]
        .concat()
    }

    fn list(edits: &[[i32; 2]], speed: u32) -> Vec<u8> {
        let mut list = numbers(&[0, edits.len() as u32]);
        for [length, from] in edits {
            list.extend(numbers(&[
                length.cast_unsigned(),
                from.cast_unsigned(),
                speed,
            ]));
        }
        list
    }

    const NORMAL: u32 = 0x1_0000;

    #[test]
    fn only_the_part_inside_the_edit_is_shown() {
        let shown = |edits: Option<&[u8]>| shown(&moov(edits, 90));
        assert_eq!(shown(None), Ok(ALL));
        // Two seconds from tick 1024, which is where counting starts.
        assert_eq!(shown(Some(&list(&[[2000, 1024]], NORMAL))), Ok(0..30_720));
        // The same after waiting a quarter of a second.
        let late = list(&[[250, -1], [2000, 1024]], NORMAL);
        assert_eq!(shown(Some(&late)), Ok(3840..34_560));
        // 1001 thousandths is 15375.36 ticks.
        assert_eq!(shown(Some(&list(&[[1001, 0]], NORMAL))), Ok(0..15_375));
    }

    #[test]
    fn long_numbers_are_read_too() {
        let mut long = numbers(&[1 << 24, 1]);
        long.extend(2000_i64.to_be_bytes());
        long.extend(1024_i64.to_be_bytes());
        long.extend(NORMAL.to_be_bytes());
        assert_eq!(shown(&moov(Some(&long), 90)), Ok(0..30_720));
    }

    #[test]
    fn edits_that_would_be_timed_wrongly_are_refused() {
        let shown = |list: &[u8]| shown(&moov(Some(list), 90));
        let joined = list(&[[500, 0], [500, 30_720]], NORMAL);
        assert_eq!(shown(&joined), Err(EditError::Several));
        let slowed = list(&[[2000, 0]], NORMAL / 2);
        assert_eq!(shown(&slowed), Err(EditError::Several));
    }

    #[test]
    fn edits_hide_nothing_in_a_file_of_fragments() {
        let edited = list(&[[0, 1024]], NORMAL);
        assert_eq!(shown(&moov(Some(&edited), 0)), Ok(ALL));
    }

    #[test]
    fn damaged_files_are_refused_without_a_crash() {
        let whole = moov(Some(&list(&[[2000, 1024]], NORMAL)), 90);
        let silent = make(b"trak", &[]);
        assert_eq!(shown(&silent), Err(EditError::Damaged));
        for end in 0..whole.len() {
            let _ = shown(&whole[..end]);
        }
        // Every byte in turn made as large as it goes.
        for at in 0..whole.len() {
            let mut file = whole.clone();
            file[at] = 0xff;
            let _ = shown(&file);
        }
    }
}
