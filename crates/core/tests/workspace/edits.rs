//! Several edits in one command all speak of the text before any of them.

use proptest::prelude::*;
use tandem_core::*;

use crate::desk::{Desk, edit, edit_tab, work};

/// "Đối soát giao dịch", with each letter as one character, and with its marks as characters of their own.
const COMPOSED: &str = "-- Đối soát giao dịch\nSELECT 1;";
const DECOMPOSED: &str = "-- Đo\u{302}\u{301}i soa\u{301}t giao di\u{323}ch\nSELECT 1;";

/// What the tab holds after the edits, or why it took none of them.
fn edited(text: &str, edits: Vec<TextEdit>) -> Result<String, Rejection> {
    let (mut desk, tab) = Desk::with_tab(text);
    desk.human(edit_tab(tab, Revision::FIRST, edits))?;
    Ok(desk.text(tab))
}

#[test]
fn a_typed_character_arrives_and_raises_the_revision() {
    let (mut desk, tab) = Desk::with_tab("SELECT ");
    let applied = desk
        .human(edit_tab(tab, Revision::FIRST, vec![edit(7, 7, "ế")]))
        .unwrap();
    let revision = Revision::new(2);
    assert_eq!(applied.reply, Reply::Edited { revision });
    assert_eq!(applied.events, [Event::TabEdited { tab, revision }]);
    assert_eq!(work(&applied), []);
    assert_eq!(desk.text(tab), "SELECT ế");
    assert_eq!(desk.tab(tab).unwrap().revision, revision);
}

#[test]
fn the_order_in_which_edits_are_listed_does_not_matter() {
    let forwards = vec![edit(0, 1, "one"), edit(2, 3, "two"), edit(4, 5, "three")];
    let backwards = forwards.iter().rev().cloned().collect();
    assert_eq!(edited("a b c", forwards).unwrap(), "one two three");
    assert_eq!(edited("a b c", backwards).unwrap(), "one two three");
}

#[test]
fn edits_may_touch_each_other() {
    let edits = vec![edit(0, 2, "x"), edit(2, 4, "y"), edit(4, 4, "z")];
    assert_eq!(edited("aabb", edits).unwrap(), "xyz");
}

#[test]
fn insertions_at_one_place_keep_the_order_of_the_sender() {
    let edits = vec![edit(1, 1, "1"), edit(1, 1, "2"), edit(1, 1, "3")];
    assert_eq!(edited("ab", edits).unwrap(), "a123b");
}

/// The editor does it this way too, and both texts must stay equal.
#[test]
fn an_insertion_goes_before_what_is_replaced_at_the_same_place() {
    let edits = vec![edit(1, 2, "new"), edit(1, 1, "before ")];
    assert_eq!(edited("abc", edits).unwrap(), "abefore newc");
}

#[test]
fn edits_that_overlap_are_refused_together() {
    for edits in [
        vec![edit(0, 3, "x"), edit(2, 4, "y")],
        vec![edit(0, 3, "x"), edit(0, 3, "x")],
        vec![edit(0, 4, "x"), edit(2, 2, "inside")],
    ] {
        assert_eq!(edited("abcd", edits), Err(Rejection::OutsideText));
    }
}

#[test]
fn a_position_behind_the_end_is_refused_and_the_end_is_not() {
    assert_eq!(edited("ab", vec![edit(2, 2, "c")]).unwrap(), "abc");
    assert_eq!(edited("", vec![edit(0, 0, "a")]).unwrap(), "a");
    for (start, end) in [(3, 3), (0, 3), (70, 90), (usize::MAX, usize::MAX)] {
        let edits = vec![edit(0, 0, "fine"), edit(start, end, "x")];
        assert_eq!(edited("ab", edits), Err(Rejection::OutsideText));
    }
}

#[test]
fn a_position_in_the_middle_of_a_character_is_refused() {
    let start = COMPOSED.find('ố').unwrap();
    for inside in [start + 1, start + 2] {
        for (start, end) in [(inside, inside), (0, inside), (inside, COMPOSED.len())] {
            let edits = vec![edit(start, end, "x")];
            assert_eq!(edited(COMPOSED, edits), Err(Rejection::OutsideText));
        }
    }
}

/// Nobody may turn one into the other on the way, or the positions of the editor and ours drift apart.
#[test]
fn composed_and_decomposed_vietnamese_both_keep_their_bytes() {
    for (text, old, new) in [
        (COMPOSED, "Đối", "đối"),
        (COMPOSED, "dịch", "di\u{323}ch"),
        (DECOMPOSED, "di\u{323}ch", "dịch"),
        (DECOMPOSED, "\u{301}", "\u{300}"),
    ] {
        let start = text.find(old).unwrap();
        let edits = vec![edit(start, start + old.len(), new)];
        assert_eq!(edited(text, edits).unwrap(), text.replacen(old, new, 1));
    }
}

#[test]
fn backspace_may_take_one_mark_and_leave_its_letter() {
    let mark = DECOMPOSED.find('\u{301}').unwrap();
    let text = edited(
        DECOMPOSED,
        vec![edit(mark, mark + '\u{301}'.len_utf8(), "")],
    )
    .unwrap();
    assert!(text.starts_with("-- Đo\u{302}i soa\u{301}t"), "{text}");
}

#[test]
fn an_edit_that_changes_nothing_leaves_the_revision() {
    let (mut desk, tab) = Desk::with_tab("SELECT 1");
    for edits in [vec![], vec![edit(3, 3, "")], vec![edit(0, 6, "SELECT")]] {
        let applied = desk.human(edit_tab(tab, Revision::FIRST, edits)).unwrap();
        let revision = Revision::FIRST;
        assert_eq!(applied.reply, Reply::Edited { revision });
        assert_eq!(applied.events, []);
    }
    assert_eq!(desk.tab(tab).unwrap().revision, Revision::FIRST);
}

#[test]
fn an_edit_of_an_older_text_is_refused_with_the_text_of_now() {
    let (mut desk, tab) = Desk::with_tab("a");
    desk.human(edit_tab(tab, Revision::FIRST, vec![edit(1, 1, "b")]))
        .unwrap();
    for base in [1, 3] {
        let late = edit_tab(tab, Revision::new(base), vec![edit(0, 0, "x")]);
        let current = Revision::new(2);
        let text = "ab".into();
        assert_eq!(
            desk.human(late),
            Err(Rejection::OldRevision { current, text })
        );
    }
}

/// Slow and obvious: the kept pieces and the new ones, one after the other.
fn by_hand(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut edits: Vec<_> = edits.iter().collect();
    edits.sort_by_key(|edit| (edit.range.start(), edit.range.end()));
    let (mut new, mut kept_to) = (String::new(), 0);
    for edit in edits {
        new += text.get(kept_to..edit.range.start())?;
        text.get(edit.range.start()..edit.range.end())?;
        new += &edit.text;
        kept_to = edit.range.end();
    }
    Some(new + &text[kept_to..])
}

const PIECES: [&str; 12] = [
    "SELECT ",
    "Đối soát",
    "Đo\u{302}\u{301}i",
    "\u{323}",
    "ệ",
    "🦀",
    "\n",
    "\r\n",
    "\r",
    ";",
    "a",
    " ",
];

fn text(pieces: impl Into<prop::collection::SizeRange>) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(&PIECES[..]), pieces)
        .prop_map(|pieces| pieces.concat())
}

/// Where an edit starts and how many bytes it covers. Mostly between two characters, sometimes anywhere, also behind
/// the end. Mostly short, because long ones overlap all the time.
#[derive(Clone, Debug)]
struct Place {
    start: prop::sample::Index,
    length: usize,
    proper: bool,
}

fn place() -> impl Strategy<Value = Place> {
    (
        any::<prop::sample::Index>(),
        prop_oneof![6 => Just(0), 12 => 1..20_usize, 1 => 20..9_000_usize],
        prop::bool::weighted(0.97),
    )
        .prop_map(|(start, length, proper)| Place {
            start,
            length,
            proper,
        })
}

impl Place {
    fn in_text(&self, text: &str) -> (usize, usize) {
        let start = self
            .start
            .index(text.len() + 1 + usize::from(!self.proper) * 3);
        let end = start + self.length;
        if self.proper {
            (
                text.floor_char_boundary(start),
                text.floor_char_boundary(end),
            )
        } else {
            (start, end)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Long enough for several leaves of the rope, because its borders are where things go wrong.
    #[test]
    fn edits_do_what_they_would_do_by_hand(
        text in prop_oneof![text(0..12), text(400..800)],
        edits in prop::collection::vec((place(), text(0..4)), 0..5),
    ) {
        let edits: Vec<_> = edits
            .into_iter()
            .map(|(place, new)| {
                let (start, end) = place.in_text(&text);
                edit(start, end, &new)
            })
            .collect();
        match (by_hand(&text, &edits), edited(&text, edits)) {
            (Some(expected), got) => prop_assert_eq!(got, Ok(expected)),
            (None, got) => prop_assert_eq!(got, Err(Rejection::OutsideText)),
        }
    }
}
