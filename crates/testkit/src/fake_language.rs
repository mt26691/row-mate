use tandem_connector_api::{
    Answer, Language, QuickLook, StatementClass, StatementSpan, StatementWish, TextRange,
    TransactionStep,
};

/// Just enough SQL for tests of an editor: every semicolon ends a statement, also in strings and comments, and the
/// first word says what it is. In doubt it cannot tell, like a real one.
pub struct FakeLanguage;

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
            StatementWish::OpenTable(table) => {
                let schema = table.schema.as_deref().map(|name| quoted(name) + ".");
                let name = quoted(&table.name);
                format!("SELECT * FROM {}{name};", schema.unwrap_or_default())
            }
        }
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
