//! The rows of a run, and the bar above them.

use super::{numbers, progress};
use progress::Said;
use std::time::Duration;
use tandem_core::{Extent, Revision, Run, RunEnd, RunLimits, RunState};

/// What a screen reader calls the table.
pub const ROWS: &str = "Rows";
/// The column with the numbers of the rows.
pub const ROW_NUMBER: &str = "Row number";

pub const NULL: &str = "NULL";
pub const EMPTY: &str = "empty";
/// In the place of a value, if the text system of this computer leaves a part of it out.
pub const NOT_DRAWN: &str = "cannot be drawn";
/// In the place of its name, for a column that has none.
pub const NO_NAME: &str = "no name";

// What a screen reader says in the place of something that is not a word. Text that says the same by itself gets
// `THE_TEXT` in front, so that nobody mistakes it.

pub const NO_VALUE: &str = "no value, NULL";
pub const EMPTY_TEXT: &str = "empty text";
pub const THE_TEXT: &str = "the text ";
pub const TAB: &str = "[tab]";
pub const LINE_BREAK: &str = "[line break]";
pub const CARRIAGE_RETURN: &str = "[carriage return]";
pub const FIXED_SPACE: &str = "[no-break space]";

pub fn spaces(count: usize) -> String {
    match count {
        1 => "[1 space]".to_owned(),
        _ => format!("[{} spaces]", numbers::count(count as u64)),
    }
}

pub fn apart(code: &str) -> String {
    format!("[separate accent {code}]")
}

pub fn cut(size: &str) -> String {
    format!("[cut, {size} in all]")
}

pub fn sounds_like_ours(text: &str) -> bool {
    let ours = ["[U+", "[cut, ", "[separate accent ", " space]", " spaces]"];
    let whole = [TAB, LINE_BREAK, CARRIAGE_RETURN, FIXED_SPACE];
    // A value can have 300 MB, and nobody hears more than its start.
    let end = text.floor_char_boundary(4_000);
    let text = &text[..end];
    text == NO_VALUE
        || text == EMPTY_TEXT
        || text.starts_with(THE_TEXT)
        || ours.iter().chain(&whole).any(|words| text.contains(words))
}

pub fn row(number: usize) -> String {
    format!("Row {}", numbers::count(number as u64))
}

pub fn column(name: &str, type_name: &str) -> String {
    format!("{name}, {type_name}")
}

pub const LOAD_MORE: &str = "Load more";
pub const RERUN: &str = "Rerun to load more";

/// It stands beside the button for the few moments until the bar knows that the time is over.
pub const TOO_LATE_TO_LOAD: &str = "The time to load more is over.";

pub const SWITCH: &str = "Switch between text and results";
pub const FIRST_ROW: &str = "Go to the first row";
pub const LAST_ROW: &str = "Go to the last row";
pub const WIDER: &str = "Widen the column";
pub const NARROWER: &str = "Narrow the column";
pub const FIT: &str = "Fit the column to its values";

/// The bar above the rows. `since` is how long the run has been in its state. `loads` and `reruns` are what the button
/// beside it does: reads on, for as long as this, or starts again.
pub fn bar(
    run: &Run,
    source: &str,
    since: Duration,
    loads: Option<Duration>,
    reruns: bool,
) -> Said {
    let most = run.tally.rows >= RunLimits::MOST_ROWS;
    let mut said = progress::of(run, source, since);
    match (&run.state, loads) {
        (RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(Extent::Limit)), _)
            if most =>
        {
            said.more = "One tab holds no more than this.".to_owned();
        }
        // The rest stands below the rows.
        (RunState::Finished(RunEnd::Failed(_)), _) => {
            said = Said {
                title: failed_after(run.tally.rows),
                more: String::new(),
            };
        }
        (_, Some(left)) => {
            let left = left.as_millis().div_ceil(1_000);
            said.more = format!("More can be loaded for {left} s.");
        }
        (_, None) if reruns => said.more = "Rows may differ after a rerun.".to_owned(),
        (_, None) => {}
    }
    said
}

/// For rows that stand below the words of a newer run, which has none. `ago` is when theirs ended.
pub fn from_before(run: &Run, ago: &str) -> String {
    let (these, are) = match run.tally.rows {
        1 => ("This", "is"),
        _ => ("These", "are"),
    };
    let rows = numbers::rows(run.tally.rows);
    format!("{these} {rows} {are} from an earlier run, {ago}.")
}

pub fn failed_after(rows: u64) -> String {
    format!("Failed after {}", numbers::rows(rows))
}

pub fn older(revision: Revision) -> String {
    format!(
        "Result of revision {}. The text has changed since.",
        revision.number()
    )
}

pub fn no_rows(run: &Run) -> Said {
    Said {
        title: "No rows match".to_owned(),
        more: format!(
            "The statement ran in {} and returned 0 rows.",
            progress::took(run)
        ),
    }
}

/// For a statement that had rows, when the memory was full before the first one.
pub fn no_room() -> Said {
    Said {
        title: "No room for a single row".to_owned(),
        more: "The statement returned rows, but other results fill the memory, or the first row alone is too large for it."
            .to_owned(),
    }
}

/// For a statement such as `SET`. The server names what it did, but that name does not get here yet.
pub fn no_result(run: &Run) -> Said {
    let more = format!("It took {} and returned no rows.", progress::took(run));
    Said {
        title: match first_word(run) {
            Some(word) => format!("{word} is done"),
            None => "The statement is done".to_owned(),
        },
        more,
    }
}

/// What the statement begins with, in capitals.
fn first_word(run: &Run) -> Option<String> {
    let statement = run.statement?;
    if !statement.fits(&run.text) {
        return None;
    }
    let text = run.text.slice(statement.start()..statement.end());
    let word = text.chars().take_while(char::is_ascii_alphabetic);
    // No command of PostgreSQL has a longer one.
    let word: String = word.take(20).collect();
    (!word.is_empty()).then(|| word.to_ascii_uppercase())
}

/// For `SELECT FROM orders`, which has rows and nothing in them.
pub fn no_columns() -> Said {
    Said {
        title: "The rows have no columns".to_owned(),
        more: "The statement names none, so there is nothing to show of them.".to_owned(),
    }
}

/// Beside the button that does it.
pub fn run_again_to_load(said: &Said) -> Said {
    Said {
        title: format!("{}. Run again to load.", said.title),
        more: said.more.clone(),
    }
}

pub fn evicted(run: &Run) -> Said {
    Said {
        title: "No longer in memory".to_owned(),
        more: format!(
            "It had {}. Newer results needed the space.",
            numbers::rows(run.tally.rows)
        ),
    }
}
