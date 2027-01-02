//! Looks into a value, whatever its column is called. Nothing switches this off.
//!
//! Two things are looked for: sensitive keys in JSON, and what [gives itself away](find), such as a card number in a
//! sentence. Both can be packed: JSON inside a text inside JSON, or a whole message in base64.

mod find;
mod json;
mod view;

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

fn clean(text: &str, names: &NameRule, packed: usize) -> Option<String> {
    if text.len() < SHORTEST {
        return None;
    }
    if packed > DEEPEST {
        return Some(MASKED.into());
    }
    // PostgreSQL writes bytes like this.
    if let Some(bytes) = text.strip_prefix("\\x").and_then(bytes) {
        let text = String::from_utf8(bytes).ok()?;
        return clean(&text, names, packed + 1).map(|_| MASKED.into());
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
        for view in [Some(&as_written), View::unwritten(text, &places).as_ref()].into_iter().flatten() {
            if !look(view, names, &mut changes) {
                return Some(MASKED.into());
            }
        }
        for run in find::encoded(&as_written.signs) {
            let said = as_written.signs.get(run.clone()).and_then(find::decoded);
            if said.is_some_and(|said| clean(&said, names, packed + 1).is_some()) {
                changes.push((as_written.range(run), MASKED.into()));
            }
        }
    }
    with(text, changes)
}
