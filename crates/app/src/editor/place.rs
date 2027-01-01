//! Where the newest run went wrong, in the text as it is now.
//!
//! The server names a byte of the statement that it got, and until its answer comes the person goes on typing. So every
//! change since the run is kept, and the line with the error is led through them. It is the line that counts: as long
//! as it says the same, the mark is right, wherever the line has moved to. Once it says something else the mark goes
//! for good, because what stands there now may be right.

use super::text::{Change, difference};
use gpui_kit::component::input::RopeExt;
use std::ops::Range;
use tandem_core::{Rope, Run, RunEnd, RunError, RunId, RunState, RunTarget, TextRange};

/// What "Go to the error" can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Place {
    /// Nothing went wrong, or the server did not say where.
    #[default]
    Unknown,
    /// Its line has changed since.
    Changed,
    Here {
        /// What a person has to see underlined. Never empty, and on one line.
        word: TextRange,
        /// Where the cursor has to go. In the word or at one of its ends.
        at: usize,
    },
}

/// Leads what is known about the newest run through the changes of the text.
#[derive(Default)]
pub(super) struct Trail {
    run: Option<RunId>,
    /// Since the run began, and only until it ends. Before that nobody knows which place counts.
    changes: Vec<Change>,
    is_over: bool,
    place: Place,
    line: Option<Line>,
    /// What was run, for as long as nobody has changed it.
    ran: Option<TextRange>,
}

impl Trail {
    /// The newest run of the tab has come further. `shown` is the text as it is now.
    pub fn follow(&mut self, run: Option<&Run>, shown: &Rope) {
        let Some(run) = run else {
            *self = Self::default();
            return;
        };
        if self.run != Some(run.id) {
            *self = Self {
                run: Some(run.id),
                // Somebody may have typed already, or another person's run may be of an older text.
                changes: difference(&run.text, shown)
                    .iter()
                    .map(Change::of)
                    .collect(),
                ..Self::default()
            };
        }
        let (RunState::Finished(end), false) = (&run.state, self.is_over) else {
            return;
        };
        self.is_over = true;
        let changes = std::mem::take(&mut self.changes);
        let Some(statement) = run.statement else {
            return;
        };
        self.ran = changes.iter().try_fold(statement, untouched);
        let RunEnd::Failed(RunError::Database(error)) = end else {
            return;
        };
        let found = error
            .position
            .and_then(|position| find(&run.text, statement, position));
        if let Some((word, at)) = found {
            self.line = Line::around(&run.text, word, at).led(&changes, shown);
            self.look();
        }
    }

    /// The person or somebody else has changed the text, and `shown` is what came of it.
    pub fn edited(&mut self, change: Change, shown: &Rope) {
        if self.run.is_some() && !self.is_over {
            self.changes.push(change);
        }
        self.ran = self.ran.and_then(|ran| untouched(ran, &change));
        if let Some(line) = self.line.take() {
            self.line = line.led(&[change], shown);
            self.look();
        }
    }

    pub fn place(&self) -> Place {
        self.place
    }

    /// What "Run again" has to send. `None` if it is not what it was: then only Run knows where it ends now.
    pub fn again(&self) -> Option<RunTarget> {
        self.ran.map(RunTarget::Selection)
    }

    fn look(&mut self) {
        self.place = match &self.line {
            None => Place::Changed,
            Some(line) => Place::Here {
                word: TextRange::new(line.start + line.word.start(), line.start + line.word.end()),
                at: line.start + line.at,
            },
        };
    }
}

/// Where a piece of the text is after a change, if that did not touch it. What is written right at one of its ends may
/// belong to it.
fn untouched(piece: TextRange, change: &Change) -> Option<TextRange> {
    let (start, end) = (piece.start(), piece.end());
    match () {
        () if change.before.end() < start => {
            Some(TextRange::new(change.moves(start), change.moves(end)))
        }
        () if change.before.start() > end => Some(piece),
        () => None,
    }
}

/// The line with the error.
struct Line {
    /// The text of the run, and where the line stands in it.
    text: Rope,
    was: TextRange,
    /// Where it begins now.
    start: usize,
    /// Counted from its beginning, like `at`.
    word: TextRange,
    at: usize,
}

impl Line {
    fn around(text: &Rope, word: TextRange, at: usize) -> Self {
        let was = line_at(text, word.start());
        Self {
            text: text.clone(),
            was,
            start: was.start(),
            word: TextRange::new(word.start() - was.start(), word.end() - was.start()),
            at: at - was.start(),
        }
    }

    /// `None` if the line does not say the same any more.
    fn led(mut self, changes: &[Change], shown: &Rope) -> Option<Self> {
        let length = self.was.end() - self.was.start();
        let led = changes.iter().try_fold(self.start, |start, change| {
            if change.before.start() >= start + length {
                return Some(start);
            }
            (change.before.end() <= start).then(|| change.moves(start))
        });
        let led = led.filter(|start| {
            let line = line_at(shown, *start);
            line.start() == *start && self.is_in(shown, line)
        });
        // One replacement can reach over the line and put it back as it was. That happens with a cursor above and one
        // below it. If there was only one such line and is only one, it is this.
        self.start = led.or_else(|| {
            self.only_one(&self.text)?;
            self.only_one(shown)
        })?;
        Some(self)
    }

    fn is_in(&self, text: &Rope, line: TextRange) -> bool {
        line.end() - line.start() == self.was.end() - self.was.start()
            && text.slice(line) == self.text.slice(self.was)
    }

    fn only_one(&self, text: &Rope) -> Option<usize> {
        let lines = (0..text.lines_len()).map(|row| line(text, row));
        let mut same = lines.filter(|line| self.is_in(text, *line));
        let one = same.next()?;
        same.next().is_none().then(|| one.start())
    }
}

/// Without its line break, which is two characters in a file from Windows.
fn line(text: &Rope, row: usize) -> TextRange {
    let (start, end) = (text.line_start_offset(row), text.line_end_offset(row));
    let returns = end > start && text.byte(end - 1) == b'\r';
    TextRange::new(start, end - usize::from(returns))
}

fn line_at(text: &Rope, at: usize) -> TextRange {
    line(text, text.offset_to_point(at).row)
}

/// The word that the server means, and where in it the cursor goes. `None` if the statement has nothing to see.
fn find(text: &Rope, statement: TextRange, position: usize) -> Option<(TextRange, usize)> {
    let (start, end) = (statement.start(), statement.end());
    let at = text.floor_char_boundary(start.saturating_add(position).min(end));
    let first = |from: usize, to: usize| {
        let mut characters = text.slice(from..to).char_indices();
        characters
            .find(|(_, c)| is_seen(*c))
            .map(|(byte, _)| from + byte)
    };
    let last = |to: usize| {
        let before = text.slice(start..to).chars_at(to - start).reversed();
        let mut back = to;
        for c in before {
            back -= c.len_utf8();
            if is_seen(c) {
                return Some(back);
            }
        }
        None
    };
    // At the end of the statement something is missing, and then the last word is where a person has to look.
    let seen = first(at, line_at(text, at).end().clamp(at, end))
        .or_else(|| last(at))
        .or_else(|| first(at, end))?;
    let around = line_at(text, seen);
    let (from, to) = (around.start().max(start), around.end().min(end));
    let word = word(&text.slice(from..to).to_string(), seen - from);
    let word = TextRange::new(from + word.start, from + word.end);
    Some((word, at.clamp(word.start(), word.end())))
}

fn is_seen(c: char) -> bool {
    !c.is_ascii_whitespace()
}

/// What belongs together around the character at `at`, in the rules of SQL: a name with its schema and its quotes, a
/// string, an operator, or one sign.
fn word(line: &str, at: usize) -> Range<usize> {
    let next = |from: usize| line[from..].chars().next();
    let run = |from: usize, belongs: fn(char) -> bool| {
        let rest = line[from..].find(|c| !belongs(c));
        rest.map_or(line.len(), |length| from + length)
    };
    // To the quote that closes it. A doubled one does not.
    let quoted = |from: usize, quote: char| {
        let mut rest = line[from + 1..].char_indices().peekable();
        while let Some((byte, c)) = rest.next() {
            if c == quote && rest.next_if(|(_, c)| *c == quote).is_none() {
                return from + 1 + byte + 1;
            }
        }
        line.len()
    };
    match next(at) {
        None => at..at,
        Some('\'') => at..quoted(at, '\''),
        Some(c) if is_name(c) || c == '"' => {
            let before = line[..at].rfind(|c| !is_name(c));
            let start = match before {
                _ if c == '"' => at,
                None => 0,
                Some(byte) => byte + next(byte).map_or(0, char::len_utf8),
            };
            let mut end = at;
            loop {
                end = match next(end) {
                    Some('"') => quoted(end, '"'),
                    _ => run(end, is_name),
                };
                // Such as `E'…'`.
                if next(end) == Some('\'') {
                    return start..quoted(end, '\'');
                }
                let goes_on = |c| is_name(c) || matches!(c, '"' | '*');
                match line[end..].strip_prefix('.') {
                    Some(rest) if rest.starts_with('*') => return start..end + 2,
                    Some(rest) if rest.starts_with(goes_on) => end += 1,
                    _ => return start..end,
                }
            }
        }
        Some(c) if is_operator(c) => at..run(at, is_operator),
        Some(c) => at..at + c.len_utf8(),
    }
}

/// As PostgreSQL has it, every character beyond ASCII belongs to a name. That includes a space that only looks like
/// one, which came with text from a web page, and then it is right to have it underlined.
fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$') || !c.is_ascii()
}

fn is_operator(c: char) -> bool {
    "+-*/<>=~!@#%^&|`?:".contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tandem_core::{
        Actor, DatabaseError, Extent, Revision, RunLimits, SourceId, TabId, TabText, Tally,
        TextEdit, Timestamp,
    };
    use tandem_testkit::database_error;

    /// A text with signs in it: `{` and `}` around the statement, `¦` where the server says that the error is, `⟦` and
    /// `⟧` around what is to be marked, and `‸` where the cursor goes if that is not its beginning.
    struct Drawn {
        text: Rope,
        statement: TextRange,
        position: Option<usize>,
        place: Place,
    }

    fn read(drawing: &str) -> Drawn {
        let mut text = String::new();
        let mut at = |sign: char| {
            let (before, _) = drawing.split_once(sign)?;
            Some(
                before
                    .chars()
                    .filter(|c| !"{}¦⟦⟧‸".contains(*c))
                    .map(char::len_utf8)
                    .sum(),
            )
        };
        let [open, close, error, from, to, cursor]: [Option<usize>; 6] =
            ['{', '}', '¦', '⟦', '⟧', '‸'].map(&mut at);
        text.extend(drawing.chars().filter(|c| !"{}¦⟦⟧‸".contains(*c)));
        let statement = TextRange::new(open.unwrap_or(0), close.unwrap_or(text.len()));
        let word = from.zip(to).map(|(from, to)| TextRange::new(from, to));
        Drawn {
            position: error.map(|at| at - statement.start()),
            place: word.map_or(Place::Changed, |word| Place::Here {
                word,
                at: cursor.unwrap_or(word.start()),
            }),
            statement,
            text: text.as_str().into(),
        }
    }

    fn run(text: &Rope, statement: TextRange, state: RunState) -> Run {
        Run {
            id: RunId::new(1),
            tab: TabId::new(1),
            source: SourceId::new(1),
            actor: Actor::Human,
            revision: Revision::FIRST,
            text: TabText::from(text.to_string().as_str()),
            target: RunTarget::AtCursor(statement.start()),
            statement: Some(statement),
            limits: RunLimits::default(),
            reason: None,
            state,
            tally: Tally::default(),
            evicted: false,
            created_at: Timestamp::from_micros(0),
            started_at: None,
            finished_at: None,
        }
    }

    fn failed(text: &Rope, statement: TextRange, position: Option<usize>) -> Run {
        let error = DatabaseError {
            position,
            ..database_error("42703", "column does not exist")
        };
        run(
            text,
            statement,
            RunState::Finished(RunEnd::Failed(error.into())),
        )
    }

    /// Replaces the only place with `old` in it.
    fn replace(trail: &mut Trail, text: &mut Rope, old: &str, new: &str) {
        let whole = text.to_string();
        let found: Vec<_> = whole.match_indices(old).collect();
        let &[(start, _)] = &found[..] else {
            panic!("{old:?} is {} times in {whole:?}", found.len());
        };
        set(trail, text, &whole.replacen(old, new, 1));
        assert_eq!(text.to_string()[start..].get(..new.len()), Some(new));
    }

    /// As if the person had made this of the text at once.
    fn set(trail: &mut Trail, text: &mut Rope, new: &str) {
        let edit: TextEdit = difference(text, &Rope::from(new)).unwrap();
        text.remove(edit.range);
        text.insert(edit.range.start(), &edit.text);
        trail.edited(Change::of(&edit), text);
    }

    #[test]
    fn the_word_that_the_server_means_is_found() {
        for drawing in [
            "{SELECT ¦⟦amont⟧ FROM orders}",
            // Before it: Vietnamese in both forms, emoji, a tab and line breaks from Windows.
            "-- Đối soát hoá đơn 🧾\r\n{SELECT 'tie\u{302}\u{301}ng 👩‍💻',\r\n\t¦⟦amont⟧\r\nFROM orders}",
            "SELECT 1;\n\n-- ghi chú: đã trả\nSELECT 2;\n{SELECT ¦⟦số_tiền⟧ FROM orders};\nSELECT 4;\nSELECT 5",
            "{SELECT ¦⟦e\u{302}\u{301}m⟧ FROM orders}",
            // A name is marked with its schema and its quotes, in the middle of it too.
            "{SELECT * FROM ¦⟦billing.payouts⟧ p}",
            "{SELECT ¦⟦\"Số tiền\".\"a\"\"b\"⟧, c}",
            "{SELECT ¦⟦p.*⟧ FROM orders}",
            "{SELECT ⟦amo¦‸nt⟧}",
            "{SELECT ⟦¦1.5x⟧}",
            "{SELECT ¦⟦'it''s \"x\"'⟧::int}",
            "{SELECT ¦⟦E'a b'⟧::int}",
            // A string that goes on in the next line, or never ends.
            "{SELECT ¦⟦'a b⟧\nc'}",
            "{SELECT ¦⟦'a b⟧}",
            // Operators and single signs.
            "{SELECT a ¦⟦->>⟧ b}",
            "{SELECT a¦⟦,⟧, b}",
            "{SELECT ¦⟦)⟧}",
            // Spaces that only look like some belong to the name, as the server reads it.
            "{¦⟦SELECT\u{a0}amount⟧ FROM orders}",
            "{SELECT ¦⟦\u{200b}⟧ + 1}",
            "{SELECT ¦⟦\0⟧}",
        ] {
            finds(drawing);
        }
    }

    #[test]
    fn a_place_with_nothing_to_see_marks_what_is_next_to_it() {
        for drawing in [
            // Something is missing at the end, so the cursor goes there.
            "{SELECT * ⟦FROM‸⟧¦}",
            "{SELECT * ⟦FROM‸⟧¦};\nSELECT 2",
            "{SELECT * ⟦FROM‸⟧\n\n  ¦}",
            "{SELECT count⟦(‸⟧¦}",
            "{SELECT¦ ⟦amont⟧}",
            "{SELECT \t¦ ⟦amont⟧}",
            "{⟦SELECT‸⟧ ¦ \r\namont}",
            "{¦\n ⟦SELECT⟧}",
        ] {
            finds(drawing);
        }
        // Behind the end, or inside a character: no connector does that, and it ends here.
        let drawn = read("{SELECT 'ế⟦'‸⟧}");
        for position in [drawn.text.len() + 5, usize::MAX] {
            assert!(find(&drawn.text, drawn.statement, position).is_some());
        }
        assert!(find(&Rope::from("é"), TextRange::new(0, 2), 1).is_some());
        assert_eq!(find(&Rope::from(" \n "), TextRange::new(0, 3), 1), None);
        assert_eq!(find(&Rope::from(""), TextRange::new(0, 0), 0), None);
    }

    #[track_caller]
    fn finds(drawing: &str) {
        let drawn = read(drawing);
        let mut trail = Trail::default();
        let failed = failed(&drawn.text, drawn.statement, drawn.position);
        trail.follow(Some(&failed), &drawn.text);
        assert_eq!(trail.place(), drawn.place, "{drawing}");
    }

    const TEXT: &str = "SELECT 1;\n{SELECT id,\n  ¦⟦amont⟧,\n  name\nFROM orders};\nSELECT 2;";

    /// Edits a text while the run is still going, or after it has failed.
    fn after_edits(during: bool, edits: &[(&str, &str)]) -> (String, Place) {
        let drawn = read(TEXT);
        let mut text = drawn.text.clone();
        let mut trail = Trail::default();
        let going = run(&drawn.text, drawn.statement, RunState::Running);
        let over = failed(&drawn.text, drawn.statement, drawn.position);
        trail.follow(Some(if during { &going } else { &over }), &text);
        for (old, new) in edits {
            replace(&mut trail, &mut text, old, new);
        }
        trail.follow(Some(&over), &text);
        (text.to_string(), trail.place())
    }

    #[test]
    fn the_mark_moves_with_its_line() {
        let cases: [(&[(&str, &str)], &str); 8] = [
            (&[("SELECT 1;", "-- ghi chú\nSELECT 1;")], "above"),
            (&[("SELECT 1;\n", "")], "a line above goes"),
            (
                &[("SELECT id,\n", "SELECT id,\n\n")],
                "an empty line right above",
            ),
            (&[("amont,", "amont,\n  more,")], "a line right below"),
            (&[("FROM orders", "FROM orders o")], "below"),
            (
                &[("SELECT 1", "SELECT 11"), ("name", "n"), ("SELECT 11", "S")],
                "above and below",
            ),
            (
                &[("SELECT id,\n  amont,\n  name", "SELECT i,\n  amont,\n  nam")],
                "both at once",
            ),
            (
                &[("\n  amont,", ""), ("SELECT 2;", "SELECT 2;\n  amont,")],
                "somewhere else",
            ),
        ];
        for (edits, why) in cases {
            for during in [true, false] {
                let (text, place) = after_edits(during, edits);
                let Place::Here { word, at } = place else {
                    // Gone is gone: a mark that is seen does not come back.
                    assert!(why == "somewhere else" && !during, "{why}, {during}");
                    continue;
                };
                assert_eq!(&text[Range::from(word)], "amont", "{why}, {during}");
                assert_eq!(at, word.start());
            }
        }
    }

    #[test]
    fn the_mark_goes_when_its_line_changes() {
        for (old, new) in [
            ("amont", "amount"),
            ("  amont", " amont"),
            ("amont,", "amont, "),
            ("amont,", "amont"),
            ("SELECT id,\n  amont", "SELECT id, amont"),
            ("amont,\n  name", "amont, name"),
            ("  amont,\n", ""),
            (TEXT_WITHOUT_SIGNS, "SELECT 3"),
        ] {
            for during in [true, false] {
                let (text, place) = after_edits(during, &[(old, new)]);
                assert_eq!(place, Place::Changed, "{old:?} to {new:?} gives {text:?}");
            }
        }
        // Not when it is put back, either.
        let edits = [("amont", "amount"), ("amount", "amont")];
        assert_eq!(after_edits(false, &edits).1, Place::Changed);
    }

    const TEXT_WITHOUT_SIGNS: &str =
        "SELECT 1;\nSELECT id,\n  amont,\n  name\nFROM orders;\nSELECT 2;";

    #[test]
    fn a_second_line_that_says_the_same_is_not_mistaken_for_it() {
        let drawn = read("SELECT a\nFROM t;\n{SELECT b\nFROM ¦⟦t⟧}");
        let over = failed(&drawn.text, drawn.statement, drawn.position);
        let (mut text, mut trail) = (drawn.text.clone(), Trail::default());
        trail.follow(Some(&over), &text);
        replace(&mut trail, &mut text, "SELECT a", "SELECT aa");
        let found = read("SELECT aa\nFROM t;\nSELECT b\nFROM ⟦t⟧").place;
        assert_eq!(trail.place(), found);
        set(&mut trail, &mut text, "SELECT aa\nFROM t;\nSELECT b\n");
        assert_eq!(trail.place(), Place::Changed);
    }

    #[test]
    fn a_change_of_the_line_breaks_alone_changes_no_line() {
        let (_, place) = after_edits(false, &[("amont,\n", "amont,\r\n")]);
        assert!(matches!(place, Place::Here { .. }));
    }

    #[test]
    fn only_an_error_with_a_position_has_a_place() {
        let drawn = read(TEXT);
        let run = |state| run(&drawn.text, drawn.statement, state);
        let ends = [
            run(RunState::Running),
            run(RunState::Finished(RunEnd::Succeeded(Extent::All))),
            run(RunState::Finished(RunEnd::Failed(RunError::ConnectionLost))),
            failed(&drawn.text, drawn.statement, None),
        ];
        for run in ends {
            let mut trail = Trail::default();
            trail.follow(Some(&run), &drawn.text);
            assert_eq!(trail.place(), Place::Unknown);
        }
    }

    #[test]
    fn the_next_run_takes_the_error_away() {
        let drawn = read(TEXT);
        let mut trail = Trail::default();
        let over = failed(&drawn.text, drawn.statement, drawn.position);
        trail.follow(Some(&over), &drawn.text);
        assert_eq!(trail.place(), drawn.place);
        let next = Run {
            id: RunId::new(2),
            ..run(&drawn.text, drawn.statement, RunState::Queued)
        };
        trail.follow(Some(&next), &drawn.text);
        assert_eq!((trail.place(), trail.again()), (Place::Unknown, None));
        trail.follow(Some(&over), &drawn.text);
        trail.follow(None, &drawn.text);
        assert_eq!(trail.place(), Place::Unknown);
    }

    #[test]
    fn run_again_sends_what_was_run_or_nothing() {
        let text = Rope::from("SELECT 1;\nSELECT 2;\nSELECT 3");
        let statement = TextRange::new(10, 18);
        let (going, over) = (
            run(&text, statement, RunState::Running),
            failed(&text, statement, None),
        );
        let same = Some("SELECT 2");
        for (old, new, sends) in [
            ("SELECT 1;", "SELECT 1, 1;", same),
            ("SELECT 1;\n", "", None),
            ("SELECT 3", "SELECT 33", same),
            ("SELECT 2;", "SELECT 2 ;", None),
            ("SELECT 2", "SELECT 22", None),
            // The smallest difference leaves `SELECT ` standing, which now belongs to its neighbour.
            ("SELECT 2;\n", "", None),
            ("SELECT 2;\nSELECT 3", "", None),
        ] {
            for during in [true, false] {
                let (mut shown, mut trail) = (text.clone(), Trail::default());
                trail.follow(Some(if during { &going } else { &over }), &shown);
                replace(&mut trail, &mut shown, old, new);
                trail.follow(Some(&over), &shown);
                let sent = trail.again().map(|again| match again {
                    RunTarget::Selection(range) => shown.slice(range).to_string(),
                    other => format!("{other:?}"),
                });
                assert_eq!(sent.as_deref(), sends, "{old:?} to {new:?}, {during}");
            }
        }
    }
}
