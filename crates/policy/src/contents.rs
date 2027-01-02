//! Looks into a value, whatever its column is called. Nothing switches this off.
//!
//! Two things are looked for: sensitive keys in JSON, and what [gives itself away](find), such as a card number in a
//! sentence. Both can be packed: JSON inside a text inside JSON, or a whole message in base64 or as bytes.
//!
//! Most texts can be read in more than one way: `no"` can end a text in quotes or begin one, and `%40` can be an `@` or
//! three signs. Nobody knows which is meant. So each way to read is a search of its own, it answers with places in the text
//! as it is written, and everything that any of them finds is masked. Whoever adds a way to read can then uncover nothing.
//! Only JSON that can be read to its end is read in one way, because its standard leaves no choice.

mod find;
mod json;
mod view;

use std::collections::BTreeSet;
use std::ops::Range;

use find::{Header, Names};
use json::{Json, Said};
use tandem_core::NameRule;
use view::View;

/// For a value that is masked as a whole, without saying what it was.
pub(crate) const MASKED: &str = "[masked]";

/// How often something may be packed into something else. What is packed deeper is not looked into, and is masked.
const DEEPEST: usize = 8;

/// How often a value may be read from its beginning to its end, with all ways to read and all that is packed in it. What
/// people write needs a few, and at most 18 for each time that it is packed. Whoever packs something so that each way to
/// read shows another text, and each of those too, gets a mask, and no answer that takes for ever.
const MOST_READ: usize = 64;

/// The shortest text with something in it is `pin=1`.
const SHORTEST: usize = 5;

pub(crate) fn mask(what: &str) -> String {
    format!("[masked:{what}]")
}

/// A part of the text, and what takes its place.
type Change = (Range<usize>, String);

/// The value with everything replaced that must not leave. `None` if there is nothing, which is the usual case.
pub(crate) fn cleaned(value: &str, names: &NameRule) -> Option<String> {
    let mut search = Search {
        names: Names::new(names),
        left: value.len().saturating_mul(MOST_READ),
    };
    let changes = search.changes(value, 0);
    with(value, changes)
}

/// Whether this looks like JSON, an array or a record, and is not one piece of JSON that can be read.
pub(crate) fn is_broken_json(value: &str, names: &NameRule) -> bool {
    let start = json::behind_gap(value.as_bytes(), 0);
    let first = value.as_bytes().get(start);
    let is_whole = || json::read(value, start, names).is_ok_and(|piece| is_all(value, &piece.at));
    matches!(first, Some(b'{' | b'[' | b'(')) && !is_whole()
}

struct Search<'n> {
    names: Names<'n>,
    /// How many signs may still be read.
    left: usize,
}

impl Search<'_> {
    fn may_read(&mut self, text: &str) -> bool {
        let left = self.left.checked_sub(text.len());
        self.left = left.unwrap_or(0);
        left.is_some()
    }

    /// What must not leave, by every way to read this text. In no order, and some can overlap.
    fn changes(&mut self, text: &str, packed: usize) -> Vec<Change> {
        let all = || vec![(0..text.len(), MASKED.to_owned())];
        if text.len() < SHORTEST {
            return Vec::new();
        }
        if packed > DEEPEST || !self.may_read(text) {
            return all();
        }
        if let Some(at) = only_a_text(text) {
            return self.in_json(text, at, None, packed);
        }

        let pieces = pieces(text, self.names.rule);
        let is_whole = matches!(&*pieces, [piece] if is_all(text, &piece.at));
        let places: Vec<_> = pieces.iter().map(|piece| piece.at.clone()).collect();
        let mut changes = Vec::new();
        for piece in pieces {
            let hidden = piece.hidden.into_iter();
            changes.extend(hidden.map(|(at, word)| (at, json::write(&mask(word)))));
            for (at, header) in piece.open {
                changes.extend(self.in_json(text, at, header, packed));
            }
        }
        if is_whole {
            return changes;
        }
        // Most ways to read have most of these in common.
        let mut seen = BTreeSet::new();
        for view in View::all(text, &places) {
            if !self.may_read(text) || !look(&view, &mut self.names, &mut changes) {
                return all();
            }
            // A line can be a part of something, and it can be something by itself, such as one key of a list.
            let lines = find::encoded_lines(&view.signs);
            for (run, said) in find::encoded(&view.signs).chain(lines) {
                let at = view.range(run);
                let one = (at.start, at.end, said);
                if seen.contains(&one) {
                    continue;
                }
                if !self.changes(&one.2, packed + 1).is_empty() {
                    changes.push((at, MASKED.into()));
                }
                seen.insert(one);
            }
        }
        changes
    }

    /// The same for a key, a text or a number in a piece of JSON.
    fn in_json(
        &mut self,
        text: &str,
        at: Range<usize>,
        header: Option<Header>,
        packed: usize,
    ) -> Vec<Change> {
        let said = Said::of(text, at.clone());
        let mut changes = self.changes(&said.text, packed + 1);
        for view in header.iter().flat_map(|_| View::all(&said.text, &[])) {
            let found = header.and_then(|header| find::behind_header(&view.signs, header));
            changes.extend(found.map(|(at, what)| (view.range(at), mask(what))));
        }
        if said.is_text {
            let changes = changes.into_iter();
            let written = changes.map(|(part, mask)| (said.written(part), json::escaped(&mask)));
            return written.collect();
        }
        // A number with a mask in it is none any more.
        let cleaned = with(&said.text, changes).map(|cleaned| (at, json::write(&cleaned)));
        cleaned.into_iter().collect()
    }
}

/// The place of the only thing in this text, if that is a text in quotes.
fn only_a_text(text: &str) -> Option<Range<usize>> {
    let start = json::behind_gap(text.as_bytes(), 0);
    if text.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    let at = start..json::end_of_text(text.as_bytes(), start)?;
    is_all(text, &at).then_some(at)
}

fn is_all(text: &str, part: &Range<usize>) -> bool {
    let is_gap = |part: Option<&str>| part.is_some_and(|part| part.trim().is_empty());
    is_gap(text.get(..part.start)) && is_gap(text.get(part.end..))
}

/// The objects and arrays in the text, in order. None is inside another. Goes on where it stopped to understand, so it
/// reads each sign once.
fn pieces<'n>(text: &str, names: &'n NameRule) -> Vec<Json<'n>> {
    let mut pieces = Vec::new();
    let mut from = 0;
    while let Some(next) = text.get(from..).and_then(|rest| rest.find(['{', '['])) {
        let start = from + next;
        from = match json::read(text, start, names) {
            Ok(piece) => {
                let end = piece.at.end;
                pieces.push(piece);
                end
            }
            Err(place) => place.max(start + 1),
        };
    }
    pieces
}

/// Notes everything that gives itself away. `false` if the text has to be masked as a whole.
fn look(view: &View<'_>, names: &mut Names<'_>, changes: &mut Vec<Change>) -> bool {
    let signs = &view.signs;
    let mut finds = Vec::new();
    if find::named(signs, names, |at| view.element(at), &mut finds) {
        return false;
    }
    let passwords = find::passwords_in_addresses(signs, &mut finds);
    find::emails(signs, &passwords, &mut finds);
    find::cards(signs, &mut finds);
    find::keys(signs, &mut finds);
    find::jwts(signs, &mut finds);
    find::private_keys(signs, &mut finds);
    find::logins(signs, &mut finds);
    find::headers(signs, &mut finds);
    find::passwords_in_sql(signs, &mut finds);
    find::hashes(signs, &mut finds);
    let finds = finds.into_iter();
    changes.extend(finds.map(|(at, what)| (view.range(at), mask(what))));
    true
}

/// Where two changes overlap, one mask takes the place of both.
fn with(text: &str, mut changes: Vec<Change>) -> Option<String> {
    changes.sort_by_key(|(at, _)| (at.start, std::cmp::Reverse(at.end)));
    let mut merged: Vec<Change> = Vec::with_capacity(changes.len());
    for (at, mask) in changes {
        match merged.last_mut() {
            Some((before, _)) if at.start < before.end => before.end = before.end.max(at.end),
            _ => merged.push((at, mask)),
        }
    }
    if merged.is_empty() {
        return None;
    }
    Some(replaced(text, merged).unwrap_or_else(|| MASKED.into()))
}

/// `None` if a change begins or ends inside a character. No search does that, and if one did, nothing may leave.
fn replaced(text: &str, changes: Vec<Change>) -> Option<String> {
    let mut replaced = String::with_capacity(text.len());
    let mut from = 0;
    for (at, mask) in changes {
        replaced.push_str(text.get(from..at.start)?);
        replaced.push_str(&mask);
        from = at.end;
    }
    replaced.push_str(text.get(from..)?);
    Some(replaced)
}
