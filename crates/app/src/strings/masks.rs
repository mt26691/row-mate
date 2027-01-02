//! Which columns agents do not get, and why.

use super::{form::Words, numbers::count, tabs::ago_in_words};
use std::time::Duration;
use tandem_core::CopiedBy;

// The page of one source.

pub fn page(source: &str) -> String {
    format!("Masked columns, {source}")
}

/// At the end of its entry in the menu of a source: `9, 1 new table`.
pub fn in_menu(masked: usize, new_tables: usize) -> String {
    let masked = count(masked as u64);
    match new_tables {
        0 => masked,
        new => format!("{masked}, {}", tables(new, "new ")),
    }
}

fn tables(number: usize, which: &str) -> String {
    match number {
        1 => format!("1 {which}table"),
        number => format!("{} {which}tables", count(number as u64)),
    }
}

/// `1 column`, `3,500 columns`
pub fn columns(number: usize) -> String {
    match number {
        1 => "1 column".to_owned(),
        number => format!("{} columns", count(number as u64)),
    }
}

/// How many of them the filter has found: `2 of 9 columns`.
pub fn found(found: usize, all: usize) -> String {
    match found == all {
        true => columns(all),
        false => format!("{} of {}", count(found as u64), columns(all)),
    }
}

pub const TITLE: &str = "Masked for agents";
/// Parts between ` are code.
pub const MEANS: &str = "You always see full values. In the place of a value from one of these columns, agents get `[masked]`, or \
                         `[masked:email]` where Tandem can say what it is.";

pub fn checked(ago: Duration) -> String {
    format!("Columns last checked {}", ago_in_words(ago))
}
pub const NEVER_CHECKED: &str = "Columns not checked yet";
pub const CHECKING: &str = "Checking the columns…";
pub const CHECK_AGAIN: &str = "Check again";

/// Nobody can unmask it, and it does not find everything.
pub const ALWAYS: &str = "Masked in every column: email addresses, card numbers, login tokens (JWT) and API keys, as far as Tandem \
                          recognises them by their form, and in JSON the values whose key has a sensitive name. This cannot be \
                          switched off.";

// What is in the way.

pub fn off(source: &str) -> Words {
    (
        format!("Agents do not see {source} now."),
        "What you decide here holds as soon as you let them.".into(),
    )
}

pub fn not_read(source: &str) -> Words {
    (
        format!("The list of columns of {source} could not be read."),
        "Until it is, agents get nothing from this source.".into(),
    )
}

/// Without a list nobody can say which copies go with a column. To mask one is never too early.
pub fn not_yet(source: &str) -> Words {
    (
        "You cannot unmask a column yet.".into(),
        format!(
            "Tandem has not read the columns of {source}, so it does not know which copies would be unmasked too. Until \
             then, agents get nothing from this source."
        ),
    )
}

/// What is still shown, and no longer used.
pub fn last_list(ago: Duration) -> String {
    format!(
        "Below is the list from before, {}. It is not used, because a new column could be missing in it.",
        ago_in_words(ago)
    )
}

pub fn being_read() -> Words {
    (
        "The columns are being read.".into(),
        "Until that is done, agents get nothing from this source.".into(),
    )
}

/// `names` are at most the first few, and `more` how many others there are.
pub fn new_tables(names: &str, more: usize) -> String {
    match more {
        0 => format!("New: {names}."),
        more => format!("New: {names} and {} more.", count(more as u64)),
    }
}

/// What is masked in the new tables. `one` is the name if it is only one column.
pub fn in_new_tables(masked: usize, one: Option<&str>, are_several: bool) -> String {
    let its = if are_several { "Their" } else { "Its" };
    match (masked, one) {
        (0, _) => format!("None of {} columns is masked.", its.to_lowercase()),
        (1, Some(one)) => format!("{its} column {one} is masked, the others are not."),
        (1, None) => format!(
            "One of {} columns is masked, the others are not.",
            its.to_lowercase()
        ),
        (masked, _) => format!(
            "{} of {} columns are masked, the others are not.",
            count(masked as u64),
            its.to_lowercase()
        ),
    }
}

pub const LOOK_AT_NEW: &str = "Look at the columns";
pub const LEAVE_REST: &str = "Leave the rest visible";
pub const LEAVE_REST_MEANS: &str = "Mask what agents should not get. The rest stays visible to them, and Tandem does not ask about these tables again.";

// The list.

pub const FILTER: &str = "Filter by table or column";
/// For a screen reader.
pub const WHICH: &str = "Which columns";
pub const LIST: &str = "Columns";
pub const MASKED: &str = "Masked";
pub const SHOWN: &str = "Unmasked by you";
pub const ALL: &str = "All columns";
pub const NEW: &str = "New tables";

pub const COLUMN: &str = "Column";
pub const WHY: &str = "Why";

pub const NOT_MASKED: &str = "Not masked";
/// It could hold a copy of a masked one.
pub const NOT_CHECKED: &str = "Not checked yet";
pub fn shown(ago: Duration) -> String {
    format!("Unmasked by you, {}", ago_in_words(ago))
}

/// Said after Mask was pressed.
pub fn is_masked_now(column: &str) -> String {
    format!("{column} is masked now")
}

pub const UNMASK: &str = "Unmask…";
pub const MASK: &str = "Mask";
pub const MASK_AGAIN: &str = "Mask again";

/// The same for a screen reader, which hears it without the row.
pub fn act_on(act: &str, column: &str) -> String {
    format!("{} {column}", act.trim_end_matches('…'))
}

/// What a screen reader says for a row. Enter does what its button does.
pub fn read_out(column: &str, why: &str, act: &str) -> String {
    format!("{column}. {why}. Enter: {}", act.trim_end_matches('…'))
}

pub fn none_found(typed: &str) -> String {
    format!("No column here is called “{typed}”.")
}
/// The way to one that is not masked.
pub const MASK_ANOTHER: &str = "Mask another column";
pub const LOOK_IN_ALL: &str = "Look in all columns";
pub const NONE_MASKED: &str = "No column of this source is masked.";
pub const NONE_SHOWN: &str = "You have unmasked no column.";
pub const NO_COLUMNS: &str = "This source has no columns.";
pub const NOTHING_NEW: &str = "No table is new.";
pub const NEW_ARE_EMPTY: &str = "The new tables have no columns.";

/// While the columns of a large database arrive.
pub fn reading(done: usize, all: usize) -> String {
    format!(
        "Reading the schemas: {} of {}",
        count(done as u64),
        count(all as u64)
    )
}
pub const READING_LIST: &str = "Reading the schemas";
pub const LIST_NOT_READ: &str = "The list of schemas could not be read.";

pub fn schemas_not_read(names: &str) -> String {
    format!("Missing here, because they could not be read: {names}.")
}
pub fn no_access(names: &str) -> String {
    format!("Missing here, because the role of this source may not look into them: {names}.")
}
pub const TRY_AGAIN: &str = "Try again";

// Why a column is masked.

pub fn by_name(word: &str) -> String {
    format!("Name contains “{word}”")
}

pub fn by_hand(ago: Duration) -> String {
    format!("Masked by you, {}", ago_in_words(ago))
}

pub fn had_name(name: &str, until: Option<Duration>) -> String {
    let before = match until {
        Some(ago) => format!("Was called {name} until {}", until_ago(ago)),
        None => format!("Was called {name} before"),
    };
    format!("{before}. A mask stays when the name changes")
}

/// `until 3 min ago`, `until yesterday`, and not `until just now`.
fn until_ago(ago: Duration) -> String {
    match ago.as_secs() {
        0..60 => "a moment ago".to_owned(),
        _ => ago_in_words(ago),
    }
}

/// `of` is the column whose values are in it, and `table` its table. `is_masked` is whether that one is masked as a whole:
/// otherwise it is only a key in its JSON, or it belongs to the server itself.
pub fn copy(how: CopiedBy, of: &str, table: &str, is_masked: bool) -> String {
    if !is_masked {
        let what = match how {
            CopiedBy::View => "View, made from",
            CopiedBy::MaterializedView => "Materialized view, made from",
            CopiedBy::Generated => "Generated from",
            CopiedBy::Family | CopiedBy::Field | CopiedBy::Write => "Has values from",
        };
        return format!("{what} masked values in {of}");
    }
    match how {
        CopiedBy::Family => format!("Its table is a part of {table}, where this column is masked"),
        CopiedBy::Field => format!("Has the field {of} in it, which is masked"),
        CopiedBy::View => format!("View, made from {of}"),
        CopiedBy::MaterializedView => format!("Materialized view, made from {of}"),
        CopiedBy::Generated => format!("Generated from {of}"),
        CopiedBy::Write => format!("A statement that you approved has put values of {of} there"),
    }
}

pub const NOT_KNOWN: &str = "Tandem cannot tell what is in it, so agents get nothing of it";

// The question before agents get the values of a column.

pub fn asks(column: &str) -> String {
    format!("Unmask {column} for agents?")
}

/// Above the names of the copies.
pub fn copies_go_with(copies: usize) -> String {
    match copies {
        1 => "Its copy is unmasked with it:".to_owned(),
        copies => format!("Its {} copies are unmasked with it:", count(copies as u64)),
    }
}

pub fn more_copies(more: usize) -> String {
    format!("and {} more", count(more as u64))
}

// Below the copies, while the list that names them can miss one.
pub const BEING_READ_AGAIN: &str =
    "Tandem is reading the columns again now. A copy that it has not seen yet is unmasked too.";
pub const NOT_READ_AGAIN: &str =
    "The columns could not be read again, so a copy can be missing here. It is unmasked too.";

/// Of a copy. The original is somewhere else and does not change.
pub fn original_stays(original: &str) -> String {
    format!("{original} itself stays masked.")
}

/// Nobody has told where its values come from.
pub const MAY_HAVE_MASKED: &str = "Tandem could not find out what is in it. If values of a masked column are, agents get those too.";

/// What leaves from then on. Nothing switches off that every value is looked into, and it does not find everything.
pub fn what_leaves(is_seen: bool) -> [Words; 3] {
    let who = match is_seen {
        true => "Every agent, also from results that are already open",
        false => "Every agent, as soon as you let them see this source",
    };
    [
        (
            "Agents get".into(),
            "The values as they are. Phone numbers, names and dates of birth too: Tandem does not recognise those".into(),
        ),
        (
            "Still masked".into(),
            "What looks like an email address, a card number, a login token or an API key, as far as Tandem recognises it".into(),
        ),
        ("Who".into(), who.into()),
    ]
}

pub fn for_good() -> Words {
    (
        "Cannot be taken back.".into(),
        "You can mask it again at any time, but not undo what an agent has received.".into(),
    )
}

pub fn unmask(column: &str, copies: usize) -> String {
    match copies {
        0 => format!("Unmask {column}"),
        1 => format!("Unmask {column} and its copy"),
        copies => format!("Unmask {column} and its {} copies", count(copies as u64)),
    }
}

pub fn keep(copies: usize) -> &'static str {
    match copies {
        0 => "Keep it masked",
        _ => "Keep them masked",
    }
}
