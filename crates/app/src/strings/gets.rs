//! What agents get of a result: the word above its rows, and the card behind it.

use super::{
    form::Words,
    numbers::{count, rows},
};
use tandem_core::UnknownPart;

/// For a screen reader, in front of the title of the card.
pub const TITLE: &str = "What agents get";

// The word above the rows.

pub const CHECKING: &str = "Agents: checking";
pub const NOT_SHARED: &str = "Agents: not shared";
pub const PAUSED: &str = "Agents: paused";
pub const STOPPED: &str = "Agents: stopped";

/// `hides_all` is whether no value of any column leaves as it is.
pub fn masked(masked: usize, hides_all: bool) -> String {
    match masked {
        0 => "Agents: no column masked".to_owned(),
        _ if hides_all => "Agents: every column masked".to_owned(),
        1 => "Agents: 1 column masked".to_owned(),
        masked => format!("Agents: {} columns masked", count(masked as u64)),
    }
}

// The card, if something can leave.

pub fn result(rows_: u64, masked: usize, of: usize) -> String {
    let columns = match of {
        1 => "1 column".to_owned(),
        of => format!("{} columns", count(of as u64)),
    };
    let columns = match masked {
        0 => "no column masked".to_owned(),
        masked => format!("{} of {columns} masked", count(masked as u64)),
    };
    format!("{}, {columns}", rows(rows_))
}

pub const COLUMN: &str = "Column";
pub const WHY: &str = "Why agents do not get it";

/// A column of the result that has the values of these, which are masked.
pub fn is(columns: &[String]) -> String {
    format!("Is {}", columns.join(" or "))
}

/// A column of the result that was computed from these.
pub fn made_from(columns: &[String]) -> String {
    format!("Made from {}", and(columns))
}

/// A part of the values in its JSON. `keys` are empty if nobody knows which ones were read.
pub fn keys(keys: &[String]) -> String {
    match keys {
        [] => "Only values in its JSON whose key has a sensitive name".to_owned(),
        [key] => format!("Only the value of “{key}” in its JSON"),
        keys => {
            let keys: Vec<_> = keys.iter().map(|key| format!("“{key}”")).collect();
            format!("Only the values of {} in its JSON", and(&keys))
        }
    }
}

/// A value out of the JSON of `column`.
pub fn from_json(key: Option<&str>, column: Option<&str>) -> String {
    match (key, column) {
        (Some(key), Some(column)) => format!("“{key}” in {column}"),
        (Some(key), None) => format!("“{key}” in JSON"),
        (None, Some(column)) => format!("the JSON in {column}"),
        (None, None) => "JSON".to_owned(),
    }
}

pub const NOT_FOLLOWED: &str = "Tandem cannot tell what is in it";

/// The last line of the list, for those that have none of their own.
pub fn other_masked(number: usize) -> String {
    format!("{} more that agents do not get", count(number as u64))
}

pub fn others(number: usize) -> (String, &'static str) {
    let name = match number {
        1 => "1 other".to_owned(),
        number => format!("{} others", count(number as u64)),
    };
    (name, "As you see them")
}

pub const NONE_MASKED: &str = "Agents get every column as you see it.";

/// So "as you see them" is not wrong for a value that nobody expected there.
pub const ALWAYS: &str = "In every column, Tandem also replaces what looks like an email address, a card number, a login token or an API \
                          key, as far as it recognises it.";

/// Of a statement that was understood in part.
pub const OTHERWISE_COMPLETE: &str =
    "What Tandem cannot follow is masked. Your own rows are complete.";

/// What nobody could vouch for, in the words of a sentence. `name` writes out what the server calls something.
pub fn unknown(part: &UnknownPart, name: impl Fn(&str) -> String) -> String {
    match part {
        UnknownPart::Tree => "how the server understands this statement".to_owned(),
        UnknownPart::Syntax(what) => format!("this part of SQL: {}", name(what)),
        UnknownPart::Function(code) => format!("what {} reads", name(&code.signature)),
        UnknownPart::Operator(code) => {
            format!("what the operator {} does", name(&code.signature))
        }
        UnknownPart::Type(code) => format!("what is in the type {}", name(&code.signature)),
        UnknownPart::Relation(relation) => {
            let schema = relation.schema.as_deref().map(|schema| name(schema) + ".");
            let schema = schema.unwrap_or_default();
            format!("what is in {schema}{}", name(&relation.name))
        }
        UnknownPart::Setting(Some(setting)) => {
            format!("what the setting {} changes", name(setting))
        }
        UnknownPart::Setting(None) => "which setting it changes".to_owned(),
        UnknownPart::Column => "where one of its columns comes from".to_owned(),
    }
}

/// `more` is how many other things there are.
pub fn does_not_know(parts: &[String], more: usize) -> String {
    let mut parts = parts.to_vec();
    if more > 0 {
        parts.push(format!("{} more", count(more as u64)));
    }
    format!("Tandem does not know {}", and(&parts))
}

/// `a`, `a and b`, `a, b and c`
fn and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

// The card, if no value leaves.

pub fn nothing_known() -> Words {
    (
        "Agents get names and types, and no value".into(),
        "Tandem cannot follow this statement, so it cannot tell which columns come from masked ones. Your own rows are complete.".into(),
    )
}
pub const SIMPLER: &str = "Written in a simpler way, it may be known. Then run it again.";

pub fn being_checked() -> Words {
    (
        "Tandem checks which columns are masked".into(),
        "Until it knows, agents get nothing of this result. Your rows do not wait for it. Usually this takes less than a second."
            .into(),
    )
}

pub fn check_failed() -> Words {
    (
        "This result could not be checked".into(),
        "Tandem got no answer from the server. Agents get nothing of it. Your rows are complete."
            .into(),
    )
}

/// `can_run` is whether the button for it is there.
pub fn loaded_before(source: &str, can_run: bool) -> Words {
    let then = match can_run {
        true => "Agents get nothing of it. Run it again to share it.",
        false => "Agents get nothing of it. They get what you load from now on.",
    };
    (
        format!("Loaded before agents could see {source}"),
        then.into(),
    )
}

pub fn hidden(source: &str) -> Words {
    (
        "You hide your tabs and results here".into(),
        format!("Agents see only the schema of {source}."),
    )
}

pub fn earlier_run() -> Words {
    (
        "These rows are from an earlier run".into(),
        "Agents get only the newest result of a tab, and that one has no rows.".into(),
    )
}

pub const CHECK_AGAIN: &str = "Check again";
pub const SHARE: &str = "Share tabs and results";
pub const OPEN_MASKED: &str = "Open masked columns";
pub const TOO_LATE: &str = "That is not possible any more.";

// The header of a column.

pub const FOR_AGENTS: &str = "masked for agents";
pub const PARTLY_FOR_AGENTS: &str = "partly masked for agents";
/// Where there is no room for it.
pub const SHORT: &str = "masked";
pub const PARTLY_SHORT: &str = "partly masked";
