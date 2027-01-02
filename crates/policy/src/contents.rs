//! Looks into a value, whatever its column is called. Nothing switches this off.
//!
//! Two things are looked for: sensitive keys in JSON, and what [gives itself away](find), such as a card number in a
//! sentence. Both can be packed: JSON inside a text inside JSON, or a whole message in base64 or as bytes.

mod find;
mod json;
mod view;

use std::collections::BTreeSet;
use std::ops::Range;

use json::Json;
use tandem_core::NameRule;
use view::View;

/// For a value that is masked as a whole, without saying what it was.
pub(crate) const MASKED: &str = "[masked]";

/// How often something may be packed into something else. What is packed deeper is not looked into, and is masked.
const DEEPEST: usize = 8;

/// The shortest text with something in it is `pin=1`.
const SHORTEST: usize = 5;

pub(crate) fn mask(what: &str) -> String {
    format!("[masked:{what}]")
}

/// A part of the text, and what takes its place.
type Change = (Range<usize>, String);

/// The value with everything replaced that must not leave. `None` if there is nothing, which is the usual case.
pub(crate) fn cleaned(value: &str, names: &NameRule) -> Option<String> {
    clean(value, names, 0)
}

/// Whether this looks like JSON, an array or a record, and is not one piece of JSON that can be read.
pub(crate) fn is_broken_json(value: &str, names: &NameRule) -> bool {
    let start = json::behind_gap(value.as_bytes(), 0);
    let first = value.as_bytes().get(start);
    let is_whole = || json::read(value, start, names).is_ok_and(|piece| is_all(value, &piece.at));
    matches!(first, Some(b'{' | b'[' | b'(')) && !is_whole()
}

fn clean(text: &str, names: &NameRule, packed: usize) -> Option<String> {
    if text.len() < SHORTEST {
        return None;
    }
    if packed > DEEPEST {
        return Some(MASKED.into());
    }
    if let Some(said) = only_a_text(text) {
        let cleaned = clean(&said, names, packed + 1)?;
        return Some(json::write(&cleaned));
    }

    let pieces = pieces(text, names);
    let is_whole = matches!(&*pieces, [piece] if is_all(text, &piece.at));
    let places: Vec<_> = pieces.iter().map(|piece| piece.at.clone()).collect();
    let mut changes = Vec::new();
    for piece in pieces {
        let hidden = piece.hidden.into_iter();
        changes.extend(hidden.map(|(at, word)| (at, json::write(&mask(word)))));
        changes.extend(piece.open.into_iter().filter_map(|at| {
            let cleaned = clean(&json::written_in(text, at.clone()), names, packed + 1)?;
            Some((at, json::write(&cleaned)))
        }));
    }
    if !is_whole {
        let as_written = View::of(text, &places);
        let unwritten = View::unwritten(text, &places);
        let mut seen = BTreeSet::new();
        for view in [Some(&as_written), unwritten.as_ref()]
            .into_iter()
            .flatten()
        {
            if !look(view, names, &mut changes) {
                return Some(MASKED.into());
            }
            let lines = find::encoded_lines(&view.signs);
            // A line can also be something by itself, such as one key of a list. What is packed deeper is not that, and
            // looked into both ways at each level, a small text could take long.
            let is_line = |run: &Range<usize>| {
                let at = lines.partition_point(|(lines, _)| lines.start <= run.start);
                let lines = at.checked_sub(1).and_then(|at| lines.get(at));
                packed > 1 && lines.is_some_and(|(lines, _)| run.end <= lines.end)
            };
            let single = find::encoded(&view.signs).filter(|(run, _)| !is_line(run));
            for (run, said) in single.chain(lines.iter().cloned()) {
                // Both views have most of them, and the same holds there.
                let at = view.range(run);
                if seen.insert((at.start, at.end)) && clean(&said, names, packed + 1).is_some() {
                    changes.push((at, MASKED.into()));
                }
            }
        }
    }
    with(text, changes)
}

/// What a text says that is JSON and nothing but a text.
fn only_a_text(text: &str) -> Option<String> {
    let start = json::behind_gap(text.as_bytes(), 0);
    if text.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    let at = start..json::end_of_text(text.as_bytes(), start)?;
    is_all(text, &at).then(|| json::written_in(text, at).into_owned())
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
fn look(view: &View<'_>, names: &NameRule, changes: &mut Vec<Change>) -> bool {
    let signs = &view.signs;
    let mut finds = Vec::new();
    if find::named(signs, names, &mut finds) {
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
