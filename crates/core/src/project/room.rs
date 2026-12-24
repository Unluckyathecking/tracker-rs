//! How much the tools of the window can keep in a project, all of them together.
//!
//! What a tool keeps can have any shape, and once read its pieces take far more memory
//! than their text did. So they are counted while a file is read, and reading stops at
//! the first piece too many.

use super::check::{check_text, need};
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde::ser::Serializer;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// What each tool keeps, by its key. Copies of a project share it.
pub type Parts = BTreeMap<String, Arc<Value>>;

/// For all tools, in numbers: a list of a million fits, or forty thousand points with
/// names for `x` and `y`. It takes some 70 MB at most.
const ROOM: usize = 1 << 20;

/// What a list takes besides the pieces in it. Space for the first few comes with it.
const LIST: usize = 4;

/// What pieces with names take besides the pieces, for the same reason.
const GROUP: usize = 20;

/// Tools that can keep something.
const MOST_TOOLS: usize = 200;

/// Lists within lists that a tool can keep.
const DEEPEST: usize = 32;

/// A number that a tool keeps, either way from zero.
const LARGEST: f64 = 1e18;

pub(super) const TOO_MUCH: &str = "The tools keep too much in this project.";

/// What is still free, in numbers.
struct Room(usize);

impl Room {
    fn take(&mut self, numbers: usize) -> Result<(), String> {
        self.0 = self.0.checked_sub(numbers).ok_or(TOO_MUCH)?;
        Ok(())
    }
}

/// Whether what the tools keep can be saved and read again, whatever it means.
pub(super) fn check(parts: &Parts) -> Result<(), String> {
    need(parts.len() <= MOST_TOOLS, TOO_MUCH)?;
    let mut room = Room(ROOM);
    parts.iter().try_for_each(|(key, part)| {
        check_text(key, "The key of a tool")?;
        check_piece(part, DEEPEST, &mut room)
    })
}

/// It has to count as [`Piece`] does.
fn check_piece(piece: &Value, deeper: usize, room: &mut Room) -> Result<(), String> {
    need(deeper > 0, TOO_MUCH)?;
    room.take(1)?;
    match piece {
        Value::Null | Value::Bool(_) => Ok(()),
        Value::Number(number) => need(
            number.as_f64().is_some_and(|n| n.abs() <= LARGEST),
            "A number that a tool keeps is impossible.",
        ),
        Value::String(text) => check_text(text, "A text that a tool keeps"),
        Value::Array(all) => {
            room.take(LIST)?;
            all.iter()
                .try_for_each(|piece| check_piece(piece, deeper - 1, room))
        }
        Value::Object(all) => {
            room.take(GROUP)?;
            all.iter().try_for_each(|(name, piece)| {
                room.take(1)?;
                check_text(name, "A name that a tool keeps")?;
                check_piece(piece, deeper - 1, room)
            })
        }
    }
}

pub(super) fn serialize<S: Serializer>(parts: &Parts, to: S) -> Result<S::Ok, S::Error> {
    to.collect_map(parts.iter().map(|(key, part)| (key, &**part)))
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Parts, D::Error> {
    from.deserialize_map(All)
}

/// Reads what all the tools keep.
struct All;

impl<'de> Visitor<'de> for All {
    type Value = Parts;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("what each tool keeps")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<Parts, A::Error> {
        let mut room = Room(ROOM);
        let mut parts = Parts::new();
        while let Some(key) = from.next_key()? {
            if parts.len() == MOST_TOOLS {
                return Err(A::Error::custom(TOO_MUCH));
            }
            let part = from.next_value_seed(Piece {
                room: &mut room,
                deeper: DEEPEST,
            })?;
            parts.insert(key, Arc::new(part));
        }
        Ok(parts)
    }
}

/// Reads one piece and all that is in it, as long as there is room.
struct Piece<'a> {
    room: &'a mut Room,
    deeper: usize,
}

impl Piece<'_> {
    fn inside(&mut self) -> Piece<'_> {
        Piece {
            room: &mut *self.room,
            deeper: self.deeper - 1,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Piece<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<Value, D::Error> {
        need(self.deeper > 0, TOO_MUCH).map_err(D::Error::custom)?;
        self.room.take(1).map_err(D::Error::custom)?;
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Piece<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("something that a tool keeps")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, is: bool) -> Result<Value, E> {
        Ok(is.into())
    }

    fn visit_i64<E>(self, number: i64) -> Result<Value, E> {
        Ok(number.into())
    }

    fn visit_u64<E>(self, number: u64) -> Result<Value, E> {
        Ok(number.into())
    }

    fn visit_f64<E>(self, number: f64) -> Result<Value, E> {
        Ok(number.into())
    }

    fn visit_str<E>(self, text: &str) -> Result<Value, E> {
        Ok(text.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut from: A) -> Result<Value, A::Error> {
        self.room.take(LIST).map_err(A::Error::custom)?;
        let mut all = Vec::new();
        while let Some(piece) = from.next_element_seed(self.inside())? {
            all.push(piece);
        }
        Ok(Value::Array(all))
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut from: A) -> Result<Value, A::Error> {
        self.room.take(GROUP).map_err(A::Error::custom)?;
        let mut all = Map::new();
        while let Some(name) = from.next_key::<String>()? {
            self.room.take(1).map_err(A::Error::custom)?;
            let piece = from.next_value_seed(self.inside())?;
            all.insert(name, piece);
        }
        Ok(Value::Object(all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(text: &str) -> Result<Parts, String> {
        let mut from = serde_json::Deserializer::from_str(text);
        deserialize(&mut from).map_err(|why| why.to_string())
    }

    /// These texts break off, which only a reader that goes on to the end can tell.
    #[test]
    fn reading_stops_at_the_first_piece_too_many() {
        let part = format!("[{}0],", "0,".repeat(ROOM / 100));
        let tools = |parts: usize, part: &str| -> String {
            (0..parts).map(|k| format!("\"t{k}\":{part}")).collect()
        };
        for text in [
            format!("\"a\":[{}", "0,".repeat(ROOM)),
            format!("\"a\":[{}", "[],".repeat(ROOM / LIST)),
            format!("\"a\":[{}", "{\"a\":0},".repeat(ROOM / GROUP)),
            format!("\"a\":{{{}", "\"a\":0,".repeat(ROOM / 2)),
            tools(100, &part),
            tools(MOST_TOOLS + 1, "0,"),
            format!("\"a\":{}", "[".repeat(DEEPEST + 1)),
        ] {
            let why = read(&format!("{{{text}")).unwrap_err();
            assert!(why.starts_with(TOO_MUCH), "{why}: {text:.40}");
        }
    }

    /// Or a project could be saved and then not be opened.
    #[test]
    fn what_can_be_saved_can_be_read() {
        let fits = |part: Value| {
            let parts = Parts::from([("a".to_owned(), Arc::new(part))]);
            let text = serde_json::to_string(&BTreeMap::from([("a", &*parts["a"])])).unwrap();
            let read = read(&text);
            assert_eq!(check(&parts).is_ok(), read.is_ok());
            let fits = read.is_ok();
            assert!(!fits || read == Ok(parts));
            fits
        };
        let group = json!({"x": -1.5, "y": [true, null, "z", 7]});
        // What one of them takes, in a list of them.
        let each = 1 + GROUP + 2 + 1 + LIST + 5;
        let most = (ROOM - 1 - LIST) / each;
        assert!(fits(vec![group.clone(); most].into()));
        assert!(!fits(vec![group; most + 1].into()));
        assert!(fits(vec![0; ROOM - 1 - LIST].into()));
        assert!(!fits(vec![0; ROOM - LIST].into()));
    }
}
