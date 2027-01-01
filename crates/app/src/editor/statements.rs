//! Which statement Run would send now. The bracket shows it, and both ask here.
//!
//! Finding the statements of a long text takes longer than a key press may, so the answer comes from the runtime a
//! moment later. Until then the bracket stays at its lines and moves with them. It leaves when the cursor leaves it, or
//! when the answer takes too long: no bracket is better than one that may be wrong.

use super::text::Change;
use tandem_core::{RunTarget, TextRange};
use tandem_runtime::{StatementSpan, statement_at};

/// What Run would send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// This piece of the text.
    One(TextRange),
    Nothing,
    /// Several are selected, and a run is one statement.
    Several,
}

/// For the text and the cursor as they are on the screen.
pub(super) struct Statements {
    target: RunTarget,
    of_text: Option<Vec<StatementSpan>>,
    /// Of the selection alone. That is what a run reads, and a selection can begin inside a string or a comment.
    of_selection: Option<Vec<StatementSpan>>,
    /// The statement that had the bracket before the text or the cursor changed.
    before: Option<StatementSpan>,
}

impl Statements {
    pub fn new(target: RunTarget) -> Self {
        Self {
            target,
            of_text: None,
            of_selection: None,
            before: None,
        }
    }

    pub fn target(&self) -> RunTarget {
        self.target
    }

    /// The text has changed here. [`Self::aim`] has to follow, because the cursor has moved too.
    pub fn edited(&mut self, change: Change) {
        self.remember();
        self.before = self.before.map(|span| moved(span, change));
        self.of_text = None;
        self.of_selection = None;
    }

    /// The cursor is here now.
    pub fn aim(&mut self, target: RunTarget) {
        if target == self.target {
            return;
        }
        self.remember();
        self.target = target;
        self.of_selection = None;
        self.before = self.before.filter(|span| meets(span.reach, target));
    }

    pub fn found_in_text(&mut self, spans: Vec<StatementSpan>) {
        self.of_text = Some(spans);
    }

    /// With positions in the whole text.
    pub fn found_in_selection(&mut self, spans: Vec<StatementSpan>) {
        self.of_selection = Some(spans);
    }

    /// Every statement of the text. `None` while nobody knows.
    pub fn of_text(&self) -> Option<&[StatementSpan]> {
        self.of_text.as_deref()
    }

    /// The answer takes too long.
    pub fn forget(&mut self) {
        self.before = None;
    }

    /// `None` while nobody knows.
    pub fn found(&self) -> Option<Found> {
        match self.target {
            RunTarget::AtCursor(at) => {
                let found = statement_at(self.of_text.as_ref()?, at);
                Some(found.map_or(Found::Nothing, |span| Found::One(span.range)))
            }
            RunTarget::Selection(_) | RunTarget::All => {
                Some(match self.of_selection.as_ref()?.as_slice() {
                    [] => Found::Nothing,
                    [span] => Found::One(span.range),
                    _ => Found::Several,
                })
            }
        }
    }

    /// The text that the bracket marks.
    pub fn marked(&self) -> Option<TextRange> {
        match self.found() {
            Some(Found::One(range)) => Some(range),
            Some(Found::Nothing | Found::Several) => None,
            None => self.before.map(|span| span.range),
        }
    }

    /// Before anything that makes the answer old.
    fn remember(&mut self) {
        let Some(found) = self.found() else {
            return;
        };
        self.before = match (found, self.target) {
            (Found::One(_), RunTarget::AtCursor(at)) => self
                .of_text
                .as_ref()
                .and_then(|spans| statement_at(spans, at).copied()),
            (Found::One(range), _) => Some(StatementSpan {
                range,
                reach: range,
            }),
            (Found::Nothing | Found::Several, _) => None,
        };
    }
}

fn meets(reach: TextRange, target: RunTarget) -> bool {
    match target {
        RunTarget::AtCursor(at) => reach.touches(at),
        RunTarget::Selection(range) => range.start() <= reach.end() && reach.start() <= range.end(),
        RunTarget::All => true,
    }
}

/// Where a statement is after a change, as far as one can say without reading it. What is typed right behind it still
/// belongs to what it reaches, or the cursor would leave it with every letter.
fn moved(span: StatementSpan, change: Change) -> StatementSpan {
    let (from, to) = (change.before.start(), change.before.end());
    let behind = |at: usize| at - to + change.end;
    let first = |at: usize| if at >= to { behind(at) } else { at.min(from) };
    let last = |at: usize| match at {
        at if at >= to => behind(at),
        at if at > from => change.end,
        at => at,
    };
    let StatementSpan { range, reach } = span;
    let end = match range.end() {
        at if at <= from => at,
        at => last(at),
    };
    StatementSpan {
        range: TextRange::new(first(range.start()), end),
        reach: TextRange::new(first(reach.start()), last(reach.end())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(range: (usize, usize), reach: (usize, usize)) -> StatementSpan {
        StatementSpan {
            range: TextRange::new(range.0, range.1),
            reach: TextRange::new(reach.0, reach.1),
        }
    }

    fn change(from: usize, to: usize, end: usize) -> Change {
        Change {
            before: TextRange::new(from, to),
            end,
        }
    }

    const fn at(cursor: usize) -> RunTarget {
        RunTarget::AtCursor(cursor)
    }

    /// `SELECT 1;` and `SELECT 2;`, with an empty line between them.
    fn two() -> Statements {
        let mut statements = Statements::new(at(3));
        statements.found_in_text(vec![span((0, 8), (0, 10)), span((11, 19), (11, 20))]);
        statements
    }

    #[test]
    fn nothing_is_marked_before_the_first_answer() {
        let mut statements = Statements::new(at(3));
        assert_eq!((statements.found(), statements.marked()), (None, None));
        statements.found_in_text(Vec::new());
        assert_eq!(statements.found(), Some(Found::Nothing));
        assert_eq!(statements.marked(), None);
    }

    #[test]
    fn the_mark_follows_the_cursor_at_once() {
        let mut statements = two();
        assert_eq!(statements.marked(), Some(TextRange::new(0, 8)));
        statements.aim(at(12));
        assert_eq!(statements.marked(), Some(TextRange::new(11, 19)));
        statements.aim(at(25));
        assert_eq!(statements.found(), Some(Found::Nothing));
    }

    #[test]
    fn while_someone_types_the_mark_stays_with_its_statement() {
        let mut statements = two();
        statements.aim(at(20));
        // Behind the semicolon, where the cursor is no longer in the statement itself.
        for (from, to) in [(20, 21), (21, 22)] {
            statements.edited(change(from, from, to));
            statements.aim(at(to));
            assert_eq!(statements.found(), None);
            assert_eq!(statements.marked(), Some(TextRange::new(11, 19)));
        }
        // Inside it grows, and a change above it moves it.
        statements.edited(change(18, 18, 28));
        statements.aim(at(28));
        assert_eq!(statements.marked(), Some(TextRange::new(11, 29)));
        statements.edited(change(0, 9, 2));
        statements.aim(at(13));
        assert_eq!(statements.marked(), Some(TextRange::new(4, 22)));
    }

    #[test]
    fn the_mark_does_not_stay_where_the_cursor_is_not() {
        let mut statements = two();
        statements.edited(change(3, 3, 4));
        statements.aim(at(4));
        assert_eq!(statements.marked(), Some(TextRange::new(0, 9)));
        statements.aim(at(15));
        assert_eq!(
            statements.marked(),
            None,
            "another statement, and nobody knows which"
        );
    }

    #[test]
    fn a_mark_that_nobody_confirms_goes() {
        let mut statements = two();
        statements.edited(change(3, 3, 4));
        statements.aim(at(4));
        statements.forget();
        assert_eq!(statements.marked(), None);
    }

    #[test]
    fn a_selection_is_read_on_its_own() {
        let mut statements = two();
        let selected = RunTarget::Selection(TextRange::new(2, 19));
        statements.aim(selected);
        assert_eq!(statements.found(), None);
        assert_eq!(
            statements.marked(),
            Some(TextRange::new(0, 8)),
            "so nothing flickers"
        );
        statements.found_in_selection(vec![span((2, 8), (2, 10)), span((11, 19), (11, 19))]);
        assert_eq!(statements.found(), Some(Found::Several));
        assert_eq!(statements.marked(), None);

        statements.aim(RunTarget::Selection(TextRange::new(11, 15)));
        assert_eq!(statements.found(), None);
        statements.found_in_selection(vec![span((11, 15), (11, 15))]);
        assert_eq!(statements.marked(), Some(TextRange::new(11, 15)));
        statements.aim(at(15));
        assert_eq!(statements.marked(), Some(TextRange::new(11, 19)));
    }

    #[test]
    fn a_statement_that_is_replaced_takes_no_bytes_from_its_neighbours() {
        for (from, to, end) in [(0, 20, 1), (0, 8, 0), (5, 15, 5), (8, 11, 8)] {
            let mut statements = two();
            statements.edited(change(from, to, end));
            statements.aim(at(end));
            let length = 20 - (to - from) + (end - from);
            assert!(statements.marked().is_none_or(|mark| mark.end() <= length));
        }
    }
}
