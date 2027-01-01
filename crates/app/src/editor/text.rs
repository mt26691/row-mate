//! Keeps the workspace's text equal to the one on the screen.
//!
//! The kit's editor changes its own text first and reports afterwards, and while a syllable is being composed it
//! reports nothing at all. So its reports are only a reason to look: what changed is always read from the two texts.
//! Composed letters go to the workspace like all others, because a person who presses Run means what is on the screen.

use crate::desk::Desk;
use gpui_kit::{App, Entity};
use std::ptr;
use tandem_core::{Command, Rejection, Reply, Revision, Rope, TabId, TextEdit, TextRange};

/// What the editor and the workspace agree on.
pub(super) struct Agreed {
    desk: Entity<Desk>,
    tab: TabId,
    /// The editor's own copy and not the workspace's. Two versions of one copy share their memory, which
    /// [`difference`] sees at a glance.
    text: Rope,
    /// The workspace's name for the same text.
    revision: Revision,
    /// The newest one that the person has seen or typed.
    seen: Revision,
}

/// Which bytes were replaced, and where the new ones end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub before: TextRange,
    pub end: usize,
}

impl Change {
    pub fn of(edit: &TextEdit) -> Self {
        Self {
            before: edit.range,
            end: edit.range.start() + edit.text.len(),
        }
    }

    /// Where a position in the old text is in the new one. What was replaced under it leaves it at the beginning.
    pub fn moves(self, at: usize) -> usize {
        match at {
            at if at >= self.before.end() => at - self.before.end() + self.end,
            at => at.min(self.before.start()),
        }
    }
}

impl Agreed {
    /// `shown` is what the editor made of the text of `tab` at this `revision`.
    pub fn new(desk: Entity<Desk>, tab: TabId, revision: Revision, shown: &Rope) -> Self {
        Self {
            desk,
            tab,
            text: shown.clone(),
            revision,
            seen: revision,
        }
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The revision to send with everything that refers to what the person sees.
    pub fn seen(&self) -> Revision {
        self.seen
    }

    /// Call it when the text is drawn.
    pub fn is_shown(&mut self) {
        self.seen = self.revision;
    }

    /// Takes over what the person did to the text, if anything.
    pub fn typed(&mut self, shown: &Rope, cx: &mut App) -> Option<Change> {
        let edit = difference(&self.text, shown)?;
        let change = Change::of(&edit);
        match self.send(self.revision, edit, cx) {
            Ok(revision) => self.reached(revision),
            // Somebody else's edit is on its way to this editor, and none may be while a person types. What is on the
            // screen wins: a person has the priority, and nobody may lose letters.
            Err(rejection) => {
                tracing::warn!(tab = self.tab.number(), ?rejection, "typed over an edit");
                self.overrule(shown, cx);
            }
        }
        self.text = shown.clone();
        debug_assert!(self.is_same(shown, cx), "the texts have drifted apart");
        Some(change)
    }

    /// What has to be done to the editor's text after somebody else has changed the workspace's. Afterwards, call
    /// [`Self::followed`].
    pub fn behind(&self, cx: &App) -> Option<TextEdit> {
        let tab = self.desk.read(cx).workspace().tab(self.tab)?;
        if tab.revision == self.revision {
            return None;
        }
        difference(&self.text, &tab.text)
    }

    pub fn followed(&mut self, shown: &Rope, cx: &App) {
        if let Some(tab) = self.desk.read(cx).workspace().tab(self.tab) {
            self.revision = tab.revision;
            self.text = shown.clone();
        }
    }

    /// Compares both texts byte by byte and repairs the workspace's. They never differ, and a run is too important to
    /// take that for granted.
    pub fn make_sure(&mut self, shown: &Rope, cx: &mut App) {
        if !self.is_same(shown, cx) {
            tracing::error!(tab = self.tab.number(), "the texts had drifted apart");
            self.overrule(shown, cx);
        }
    }

    fn is_same(&self, shown: &Rope, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        workspace.tab(self.tab).is_none_or(|tab| {
            // An edit of somebody else that has not been followed yet is no fault.
            tab.revision != self.revision || *tab.text == *shown
        })
    }

    fn overrule(&mut self, shown: &Rope, cx: &mut App) {
        let Some(tab) = self.desk.read(cx).workspace().tab(self.tab).cloned() else {
            return;
        };
        let sent = match difference(&tab.text, shown) {
            Some(edit) => self.send(tab.revision, edit, cx),
            None => Ok(tab.revision),
        };
        match sent {
            Ok(revision) => self.reached(revision),
            Err(rejection) => {
                tracing::error!(tab = self.tab.number(), ?rejection, "an edit was refused");
            }
        }
    }

    fn reached(&mut self, revision: Revision) {
        if self.seen == self.revision {
            self.seen = revision;
        }
        self.revision = revision;
    }

    fn send(&self, base: Revision, edit: TextEdit, cx: &mut App) -> Result<Revision, Rejection> {
        let command = Command::EditTab {
            tab: self.tab,
            base_revision: base,
            edits: vec![edit],
        };
        match self.desk.update(cx, |desk, cx| desk.send(command, cx))? {
            Reply::Edited { revision } => Ok(revision),
            _ => Ok(base),
        }
    }
}

/// The smallest piece that has to be replaced to get from one text to the other.
///
/// Of two versions of one text it reads only about a kilobyte around the change. The rest is the same memory, and only
/// its address is compared.
pub(super) fn difference(before: &Rope, after: &Rope) -> Option<TextEdit> {
    let start = same(before.chunks(), after.chunks(), End::Start);
    if start == before.len() && start == after.len() {
        return None;
    }
    // Both texts are the same up to here, so this is inside a character in both or in neither.
    let start = before.floor_char_boundary(start);
    let most = before.len().min(after.len()) - start;
    let end = same(backwards(before), backwards(after), End::Back).min(most);
    let old_end = before.ceil_char_boundary(before.len() - end);
    let new_end = after.len() - (before.len() - old_end);
    Some(TextEdit {
        range: TextRange::new(start, old_end),
        text: after.slice(start..new_end).to_string().into(),
    })
}

fn backwards(text: &Rope) -> impl Iterator<Item = &str> {
    text.chunks_at(text.len()).0.reversed()
}

/// The end of a text from which it is read.
#[derive(Clone, Copy)]
enum End {
    Start,
    Back,
}

impl End {
    /// The first `len` bytes seen from here, and the others.
    fn cut(self, piece: &[u8], len: usize) -> (&[u8], &[u8]) {
        match self {
            Self::Start => piece.split_at(len),
            Self::Back => {
                let (others, first) = piece.split_at(piece.len() - len);
                (first, others)
            }
        }
    }

    fn same(self, one: &[u8], other: &[u8]) -> usize {
        let both = || one.iter().zip(other);
        match self {
            Self::Start => both().take_while(|(a, b)| a == b).count(),
            Self::Back => both().rev().take_while(|(a, b)| a == b).count(),
        }
    }
}

/// How many bytes two texts have in common.
fn same<'a>(
    mut ones: impl Iterator<Item = &'a str>,
    mut others: impl Iterator<Item = &'a str>,
    from: End,
) -> usize {
    let (mut one, mut other): (&[u8], &[u8]) = (&[], &[]);
    let mut same = 0;
    loop {
        while one.is_empty() {
            let Some(next) = ones.next() else {
                return same;
            };
            one = next.as_bytes();
        }
        while other.is_empty() {
            let Some(next) = others.next() else {
                return same;
            };
            other = next.as_bytes();
        }
        let len = one.len().min(other.len());
        let ((a, one_left), (b, other_left)) = (from.cut(one, len), from.cut(other, len));
        if !ptr::eq(a, b) && a != b {
            return same + from.same(a, b);
        }
        same += len;
        (one, other) = (one_left, other_left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(before: &Rope, edit: &TextEdit) -> Rope {
        let mut text = before.clone();
        text.remove(edit.range);
        text.insert(edit.range.start(), &edit.text);
        text
    }

    /// From the first text to the second: the replaced bytes and what stands there now.
    #[track_caller]
    fn changed(before: &str, after: &str, range: (usize, usize), text: &str) {
        let (before, after) = (Rope::from(before), Rope::from(after));
        let edit = difference(&before, &after).unwrap();
        let expected = (TextRange::new(range.0, range.1), text);
        assert_eq!((edit.range, edit.text.as_str()), expected);
        assert_eq!(apply(&before, &edit), after);
    }

    #[test]
    fn only_what_changed_is_replaced() {
        assert!(difference(&Rope::from("same"), &Rope::from("same")).is_none());
        assert!(difference(&Rope::from(""), &Rope::from("")).is_none());
        changed("", "a", (0, 0), "a");
        changed("a", "", (0, 1), "");
        changed("SELECT 1", "SELECT 12", (8, 8), "2");
        changed("SELECT 1; x", "SELECT 2; x", (7, 8), "2");
        // The same letter again could be either of them. It must not be counted from both ends.
        changed("aa", "aaa", (2, 2), "a");
        changed("aaa", "aa", (2, 3), "");
        changed("abab", "ab", (2, 4), "");
        changed("a\r\nb", "a\nb", (1, 2), "");
    }

    #[test]
    fn no_character_is_cut_in_two() {
        // Their first byte is the same, and in the second pair the last one.
        changed("é", "è", (0, 2), "è");
        changed("aéb", "aĩb", (1, 3), "ĩ");
        changed("🦀", "🦁", (0, 4), "🦁");
        // "ế" in one piece and with two marks of its own.
        changed("tiếng", "tie\u{302}\u{301}ng", (2, 5), "e\u{302}\u{301}");
        changed("e\u{302}", "e\u{302}\u{301}", (3, 3), "\u{301}");
    }

    #[test]
    fn long_texts_that_share_memory_differ_in_one_place() {
        let line = "SELECT id, full_name FROM customers WHERE id = 42; -- ghi chú\n";
        let mut before = Rope::from(line.repeat(5_000).as_str());
        for at in [0, 70_000, before.len()] {
            let at = before.floor_char_boundary(at);
            let mut after = before.clone();
            after.insert(at, "ộ");
            let edit = difference(&before, &after).unwrap();
            assert_eq!(edit.text.len(), "ộ".len());
            assert!(apply(&before, &edit) == after);
            before = after;
        }
    }
}
