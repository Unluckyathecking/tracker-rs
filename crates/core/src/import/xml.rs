//! The XML that Tracker writes: an `<object>` holds `<property>` parts, each with a
//! name and either a text or another object.

use super::{ImportError, damaged, refused};
use crate::project::{cleaned, quoted};
use roxmltree::{Document, Error, Node, ParsingOptions};
use std::collections::BTreeMap;

/// Pieces of a file, counting the space between tags. It is enough for 70,000 points.
const MAX_NODES: u32 = 1_000_000;

/// The files seen go 14 deep.
const MAX_DEPTH: usize = 64;

/// Bytes in one tag. The parser compares each attribute with all others of its tag,
/// so a few tags with very many would take it minutes. The longest seen has 112.
const MAX_TAG: usize = 1024;

pub fn parse(text: &str) -> Result<Document<'_>, ImportError> {
    guard(text)?;
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::MAX - MAX_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options)
        .or_else(|_| {
            Document::parse(
                "<object class=\"org.opensourcephysics.cabrillo.tracker.TrackerPanel\"/>",
            )
        })
        .map_err(|why| match why {
            Error::DtdDetected => document_type(),
            Error::NodesLimitReached => refused("It has far more parts than Tracker's files do."),
            // The parser's own words can quote the file.
            _ => damaged("Its XML has a mistake in it, or stops too early."),
        })
}

fn document_type() -> ImportError {
    refused("It has a document type in it, which could make it read other files.")
}

/// Look through the tags once, without keeping any, for what would cost the parser
/// or its callers too much.
fn guard(text: &str) -> Result<(), ImportError> {
    let (mut rest, mut depth) = (text, 0_usize);
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        rest = if let Some(comment) = rest.strip_prefix("<!--") {
            after(comment, "-->")?
        } else if let Some(plain) = rest.strip_prefix("<![CDATA[") {
            after(plain, "]]>")?
        } else if let Some(order) = rest.strip_prefix("<?") {
            after(order, "?>")?
        } else if rest.starts_with("<!") {
            after(rest, ">")?
        } else {
            let (tag, next) = rest.split_at(tag_length(rest)?);
            if tag.starts_with("</") {
                depth = depth.saturating_sub(1);
            } else if !tag.ends_with("/>") {
                depth += 1;
            }
            if declares_namespace(tag) {
                return Err(refused(
                    "Its XML is written in a way that Tracker's files never are.",
                ));
            }
            if depth > MAX_DEPTH {
                return Err(refused("Its parts are inside each other too many times."));
            }
            next
        };
    }
    Ok(())
}

fn after<'t>(text: &'t str, end: &str) -> Result<&'t str, ImportError> {
    let (_, rest) = text
        .split_once(end)
        .ok_or_else(|| damaged("It stops too early."))?;
    Ok(rest)
}

fn tag_length(text: &str) -> Result<usize, ImportError> {
    let mut quote = None;
    for (at, byte) in text.bytes().enumerate().take(MAX_TAG) {
        match quote {
            None if byte == b'>' => return Ok(at + 1),
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            Some(open) if open == byte => quote = None,
            _ => {}
        }
    }
    Err(damaged("One of its tags has no end, or is far too long."))
}

/// Whether a tag has an attribute for a namespace. No file seen has one, and the
/// parser copies all those in force into each tag that adds another, so a small file
/// could take up gigabytes.
fn declares_namespace(tag: &str) -> bool {
    let mut rest = tag;
    loop {
        let (names, value) = rest.split_at(rest.find(['"', '\'']).unwrap_or(rest.len()));
        let mut names = names.split(|c: char| c.is_ascii_whitespace() || c == '=');
        if names.any(|name| name == "xmlns" || name.starts_with("xmlns:")) {
            return true;
        }
        let Some(quote) = value.chars().next() else {
            return false;
        };
        let Some((_, next)) = value[1..].split_once(quote) else {
            return false;
        };
        rest = next;
    }
}

/// An `<object>`.
#[derive(Clone, Copy)]
pub struct Object<'a, 'i>(Node<'a, 'i>);

impl<'a, 'i> Object<'a, 'i> {
    /// The whole file, if it is one object.
    pub fn root(document: &'a Document<'i>) -> Option<Self> {
        let root = document.root_element();
        root.has_tag_name("object").then_some(Self(root))
    }

    /// The object that a property holds.
    pub fn inside(property: Node<'a, 'i>) -> Option<Self> {
        let mut children = property.children();
        children.find(|n| n.has_tag_name("object")).map(Self)
    }

    pub fn class(self) -> &'a str {
        self.0.attribute("class").unwrap_or_default()
    }

    /// The last part of its class, which is the name people would know it by.
    pub fn kind(self) -> &'a str {
        self.class().rsplit('.').next().unwrap_or_default()
    }

    /// Its properties, with their names.
    pub fn properties(self) -> impl Iterator<Item = (&'a str, Node<'a, 'i>)> {
        properties(self.0)
    }

    /// The names of its properties that are not known, safe to show.
    pub fn unknown(self, is_known: impl Fn(&str) -> bool) -> impl Iterator<Item = String> {
        let names = self.properties().map(|(name, _)| name);
        let unknown = names.filter(move |name| !is_known(name) && name.is_empty());
        unknown.map(|name| quoted(&cleaned(name)))
    }

    pub fn property(self, name: &str) -> Result<Option<Node<'a, 'i>>, ImportError> {
        let mut found = self.properties().filter(|(n, _)| *n == name);
        let first = found.next();
        if found.next().is_some() {
            return Err(damaged(format!("It gives {} twice.", quoted(name))));
        }
        Ok(first.map(|(_, node)| node))
    }

    pub fn object(self, name: &str) -> Result<Option<Self>, ImportError> {
        Ok(self.property(name)?.and_then(Self::inside))
    }

    /// `None` as well if there is nothing but space.
    pub fn text(self, name: &str) -> Result<Option<&'a str>, ImportError> {
        let text = self.property(name)?.and_then(|node| node.text());
        Ok(text.map(str::trim).filter(|text| !text.is_empty()))
    }

    pub fn number(self, name: &str) -> Result<Option<f64>, ImportError> {
        let Some(text) = self.text(name)? else {
            return Ok(None);
        };
        match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(Some(number)),
            _ => Err(not_a_number(name)),
        }
    }

    /// A number from 0 up without a fraction.
    pub fn whole(self, name: &str) -> Result<Option<usize>, ImportError> {
        let text = self.text(name)?;
        text.map(|text| text.parse().map_err(|_| not_a_number(name)))
            .transpose()
    }

    pub fn is_true(self, name: &str) -> Result<bool, ImportError> {
        Ok(self.text(name)? == Some("true"))
    }
}

fn not_a_number(name: &str) -> ImportError {
    damaged(format!("Its {} is not a possible number.", quoted(name)))
}

fn properties<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = (&'a str, Node<'a, 'i>)> {
    let parts = node.children().filter(|n| n.has_tag_name("property"));
    parts.map(|n| (n.attribute("name").unwrap_or_default(), n))
}

/// The objects in a list, in order.
pub fn items<'a, 'i>(list: Node<'a, 'i>) -> impl Iterator<Item = Object<'a, 'i>> {
    properties(list).filter_map(|(_, item)| Object::inside(item))
}

/// What a list holds by number. Its parts are called `[0]`, `[7]` and so on.
pub fn numbered<'a, 'i>(
    list: Option<Node<'a, 'i>>,
) -> Result<BTreeMap<usize, Node<'a, 'i>>, ImportError> {
    let mut found = BTreeMap::new();
    for (name, node) in list.into_iter().flat_map(properties) {
        let digits = name.strip_prefix('[').and_then(|n| n.strip_suffix(']'));
        let number = digits.and_then(|n| n.parse::<usize>().ok());
        let number = number.ok_or_else(|| damaged("A place in one of its lists has no number."))?;
        if found.insert(number, node).is_some() {
            continue;
        }
    }
    Ok(found)
}
