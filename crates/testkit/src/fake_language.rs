use tandem_connector_api::{
    Answer, Language, LineState, QuickLook, RelationRef, StatementClass, StatementSpan,
    StatementWish, Syntax, TextRange, TransactionStep,
};

/// Just enough SQL for tests of an editor: every semicolon ends a statement, also in strings and comments, and the
/// first word says what it is. In doubt it cannot tell, like a real one.
///
/// It colors a few words, numbers, `'…'`, `-- …` and `/* … */`. Strings and comments go over line breaks.
pub struct FakeLanguage;

const KEYWORDS: [&str; 24] = [
    "and", "as", "by", "create", "delete", "desc", "from", "group", "in", "insert", "into", "is",
    "join", "limit", "not", "null", "on", "or", "order", "select", "set", "table", "update",
    "where",
];

/// What starts, what ends it, and the code of a line that stands in it.
const PIECES: [(&str, &str, u64, Syntax); 3] = [
    ("'", "'", 1, Syntax::String),
    ("/*", "*/", 2, Syntax::Comment),
    ("--", "\n", 3, Syntax::Comment),
];

impl Language for FakeLanguage {
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        let mut found = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let semicolon = text[start..].find(';').map(|at| start + at);
            let piece = &text[start..semicolon.unwrap_or(text.len())];
            let next = semicolon.map_or(text.len(), |at| at + 1);
            let statement = piece.trim();
            if !statement.is_empty() {
                let from = start + piece.len() - piece.trim_start().len();
                found.push(StatementSpan {
                    range: TextRange::new(from, from + statement.len()),
                    reach: TextRange::new(
                        from,
                        reach_below(
                            text,
                            if semicolon.is_some() {
                                next
                            } else {
                                from + statement.len()
                            },
                        ),
                    ),
                });
            }
            start = next;
        }
        found
    }

    fn quick_look(&self, statement: &str) -> QuickLook {
        let lower = statement.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|word| !word.is_empty())
            .collect();
        let has = |word: &str| words.contains(&word);
        let class = match words.first().copied().unwrap_or_default() {
            // A call can do anything, and these words make it more than a read.
            "select" if !lower.contains('(') && !has("into") && !has("for") => StatementClass::Read,
            "insert" | "update" | "delete" => StatementClass::Write,
            "create" | "alter" | "drop" => StatementClass::Ddl,
            "set" => StatementClass::Session,
            "begin" => StatementClass::Transaction(TransactionStep::Begin),
            "commit" => StatementClass::Transaction(TransactionStep::Commit),
            "rollback" => StatementClass::Transaction(TransactionStep::RollBack),
            _ => StatementClass::Unknown,
        };
        let missing_where = match class {
            StatementClass::Unknown => Answer::CannotTell,
            StatementClass::Write if !has("insert") && !has("where") => Answer::Yes,
            _ => Answer::No,
        };
        QuickLook {
            class,
            missing_where,
        }
    }

    fn build(&self, wish: &StatementWish) -> String {
        match wish {
            StatementWish::OpenTable(table) => format!("SELECT * FROM {};", self.name(table)),
        }
    }

    fn name(&self, name: &RelationRef) -> String {
        let schema = name.schema.as_deref().map(|name| quoted(name) + ".");
        schema.unwrap_or_default() + &quoted(&name.name)
    }

    fn color(
        &self,
        line: &str,
        above: &LineState,
        found: &mut Vec<(TextRange, Syntax)>,
    ) -> LineState {
        let mut at = 0;
        let mut open = PIECES.into_iter().find(|piece| piece.2 == above.code);
        while at < line.len() {
            let rest = &line[at..];
            let started = PIECES
                .into_iter()
                .find(|piece| open.is_none() && rest.starts_with(piece.0));
            let start = started.map_or(0, |piece| piece.0.len());
            open = open.or(started);
            let (length, syntax) = if let Some((_, end, code, syntax)) = open {
                let end = rest[start..].find(end).map(|at| start + at + end.len());
                if end.is_none() {
                    found.push((TextRange::new(at, line.len()), syntax));
                    return LineState { code, until: None };
                }
                open = None;
                (end.unwrap_or(rest.len()), Some(syntax))
            } else {
                let in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
                let word = &rest[..rest.find(|letter| !in_word(letter)).unwrap_or(rest.len())];
                match word.chars().next() {
                    None => (rest.chars().next().map_or(1, char::len_utf8), None),
                    Some('0'..='9') => (word.len(), Some(Syntax::Number)),
                    Some(_) => {
                        let keyword = KEYWORDS.contains(&word.to_lowercase().as_str());
                        (word.len(), keyword.then_some(Syntax::Keyword))
                    }
                }
            };
            if let Some(syntax) = syntax {
                found.push((TextRange::new(at, at + length), syntax));
            }
            at += length;
        }
        LineState::default()
    }
}

/// In quotes unless it is small letters, digits and `_`.
fn quoted(name: &str) -> String {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    let starts_well = name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_');
    if starts_well && name.chars().all(plain) {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

/// How far a statement reaches that ends at `end`: to the end of its line, and over one empty line below.
fn reach_below(text: &str, end: usize) -> usize {
    let after = &text[end..];
    let blank = &after[..after.len() - after.trim_start().len()];
    let to_the_end = blank.len() == after.len();
    match (blank.find('\n'), to_the_end) {
        (None, true) => text.len(),
        // Another statement follows on the same line.
        (None, false) => end,
        (Some(line), _) => match (blank[line + 1..].find('\n'), to_the_end) {
            (Some(below), _) => end + line + 1 + below,
            (None, true) => text.len(),
            (None, false) => end + line,
        },
    }
}
