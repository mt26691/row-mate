use ropey::Rope;

use crate::{Rejection, TextEdit};

/// `text` after all `edits`, each of which speaks of `text` as it is now. `None` if they change nothing.
///
/// The order is the one of the editor's `replace_ranges`, because both texts must stay equal: by position, an insertion
/// before what is replaced at the same place, and insertions at one place as they were listed.
pub(crate) fn edited(text: &Rope, mut edits: Vec<TextEdit>) -> Result<Option<Rope>, Rejection> {
    edits.sort_by_key(|edit| edit.range);
    let apart = edits
        .windows(2)
        .all(|pair| pair[0].range.end() <= pair[1].range.start());
    if !apart || !edits.iter().all(|edit| edit.range.fits(text)) {
        return Err(Rejection::OutsideText);
    }
    edits.retain(|edit| text.slice(edit.range) != edit.text.as_str());
    if edits.is_empty() {
        return Ok(None);
    }
    let mut text = text.clone();
    // From the back, so that the positions of the rest stay true.
    for edit in edits.iter().rev() {
        text.remove(edit.range);
        text.insert(edit.range.start(), &edit.text);
    }
    Ok(Some(text))
}
