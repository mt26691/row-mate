//! Why a run failed: first what happened, then what to do.
//!
//! Every name that comes from outside, such as that of a role or a table, has to go through `errors::foreign::name`
//! before it stands in one of these.

use super::{form, form::Words, numbers};
use crate::parts::hidden;
use std::time::Duration;

fn words(what: impl Into<String>, then: impl Into<String>) -> Words {
    (what.into(), then.into())
}

pub const GO_TO: &str = "Go to the error";
pub const RUN_AGAIN: &str = "Run again";
pub const CONNECT_AND_RUN_AGAIN: &str = "Connect and run again";
pub const COPY: &str = "Copy the error";
pub const COPIED: &str = "Copied";

// The five common causes.

pub fn stopped_by_replica() -> Words {
    words(
        "The replica had to apply a change from the primary and stopped your query.",
        "Run it again. If it keeps happening, make the query shorter.",
    )
}

pub fn time_limit(after: Option<Duration>) -> Words {
    words(
        match after {
            Some(after) => format!("The server stops this role after {}.", limit(after)),
            None => "The server has a time limit for this role and stopped your query.".to_owned(),
        },
        "Ask for fewer rows, or raise statement_timeout in this tab first.",
    )
}

/// As somebody has set it, so usually a whole number.
pub(super) fn limit(after: Duration) -> String {
    match after.as_millis() {
        ms if ms < 1_000 => format!("{ms} ms"),
        ms if ms % 60_000 == 0 => format!("{} min", ms / 60_000),
        ms if ms % 1_000 == 0 && ms < 60_000 => format!("{} s", ms / 1_000),
        _ => numbers::took(after),
    }
}

pub fn no_free_connection() -> Words {
    words(form::no_free_slot().0, IN_A_MOMENT)
}

const IN_A_MOMENT: &str = "Run again in a moment, or close connections you no longer need.";

/// In the place of its name, should that be missing.
pub const YOUR_ROLE: &str = "Your role";

/// `table` with its schema, if the server named one.
pub fn missing_privilege(role: &str, table: Option<&str>) -> Words {
    match table {
        Some(table) => words(
            format!("{role} may not read {table}."),
            "Ask its owner for SELECT, or choose a source with another role.",
        ),
        None => words(
            format!("{role} may not do this."),
            "Ask the owner for the privilege, or choose a source with another role.",
        ),
    }
}

pub fn aborted_transaction() -> Words {
    words(
        "An error ended this transaction.",
        "PostgreSQL refuses every statement until you roll back.",
    )
}

// The connection.

/// `rows` is how many had arrived.
pub fn connection_lost(source: &str, rows: u64) -> Words {
    match rows {
        0 => words(
            format!("The connection to {source} was lost before the first row."),
            "A new run opens a new connection.",
        ),
        rows => words(
            format!("Connection lost after {}.", numbers::rows(rows)),
            "More rows may exist. A new run opens a new connection.",
        ),
    }
}

// Each begins like the same failure in the form of a source. What to do is different, because the source is saved.

pub fn unknown_host() -> Words {
    words(
        form::unknown_host().0,
        "If it is known only inside your network, connect to the VPN first. If it is misspelt, add the source again: \
         this version cannot change one.",
    )
}

pub fn closed_port(port: u16) -> Words {
    words(
        form::closed_port(port).0,
        "Check that PostgreSQL runs there. If the port is wrong, add the source again: this version cannot change one.",
    )
}

/// `why` explains it, and is the whole message.
pub fn untrusted(why: &str) -> Words {
    form::untrusted(why)
}

pub fn bad_certificate(why: &str) -> Words {
    form::bad_certificate(why)
}

pub fn not_let_in(role: &str, with_password: bool) -> Words {
    match with_password {
        true => words(
            form::wrong_password(role).0,
            "Role or password is wrong, and the server does not say which. Add the source again with the right ones: \
             this version cannot change one.",
        ),
        false => words(
            form::password_wanted(role).0,
            "Tandem holds no password for this source. Add the source again with one, or look into ~/.pgpass.",
        ),
    }
}

pub fn unknown_database(database: &str) -> Words {
    words(
        form::unknown_database(database).0,
        "Upper and lower case count. If it is misspelt, add the source again: this version cannot change one.",
    )
}

pub fn no_connection() -> Words {
    form::other_failure()
}

// What we did not send, and what we did wrong.

pub fn no_statement() -> Words {
    words(
        "There is no statement at the cursor.",
        "Put it into the one you want to run.",
    )
}

pub fn several_statements() -> Words {
    words(
        "This is more than one statement.",
        "This version runs one at a time. Put the cursor into it, or select it alone.",
    )
}

/// Some of what is refused changes nothing, such as `LOCK` or `LISTEN`.
pub fn only_reads() -> Words {
    words(
        "This version only reads.",
        "It runs what it knows to only read, and this statement is not on that list.",
    )
}

pub fn our_fault() -> Words {
    words(
        "Tandem itself has a fault here.",
        "It is not in your statement. Run it again.",
    )
}

// What the server added to its message.

pub fn hint(hint: &str) -> String {
    format!("Hint from PostgreSQL: {hint}")
}

/// Such as `Table billing.payouts, column amount`.
pub fn about(parts: &[(Part, String)]) -> Option<String> {
    let mut all = String::new();
    for (part, name) in parts {
        let word = match part {
            Part::Schema => "schema",
            Part::Table => "table",
            Part::Column => "column",
            Part::Constraint => "constraint",
        };
        match all.is_empty() {
            true => all.push_str(&form::capital(word)),
            false => {
                all.push_str(", ");
                all.push_str(word);
            }
        }
        all.push(' ');
        all.push_str(name);
    }
    (!all.is_empty()).then(|| all + ".")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Schema,
    Table,
    Column,
    Constraint,
}

/// Behind the beginning of a very long text.
pub fn more(characters: u64) -> String {
    format!(
        "{} more characters are not shown. “{COPY}” takes all of it.",
        numbers::count(characters)
    )
}

/// Stands in the place of a character that nobody would see.
pub fn number(c: char) -> String {
    format!("[{}]", hidden::number(c))
}

// The place in the text.

/// For a screen reader. Lines count from 1.
pub fn marked(line: usize, word: &str) -> String {
    format!("Error in line {line}, at “{word}”")
}

pub const LINE_CHANGED: &str = "The line with the error has changed since.";
pub const STATEMENT_CHANGED: &str = "The statement has changed since. Run sends it as it is now.";

// A name that the server did not find.

/// `Neither public nor billing has an order_notes now.` `schemas` are those that were read again.
pub fn still_missing(name: &str, schemas: &[String]) -> Words {
    let name = with_article(name);
    let not_there = match schemas {
        [only] => format!("{only} does not have {name} now."),
        [one, other] => format!("Neither {one} nor {other} has {name} now."),
        all => format!("None of {} has {name} now.", listed(all)),
    };
    // Of the schemas that nobody has opened Tandem knows only the names.
    let elsewhere = "The name may belong to another schema or source.";
    words(READ_AGAIN, format!("{not_there} {elsewhere}"))
}

pub fn no_such_schema(schema: &str) -> Words {
    words(READ_AGAIN, format!("There is no schema {schema} now."))
}

/// `write` is the name as it has to stand in a statement, if it can be shown as it is.
pub fn in_another_schema(
    name: &str,
    schemas: &[String],
    write: Option<&str>,
    read_again: bool,
) -> Words {
    let there = format!("There is {} in {}.", with_article(name), listed(schemas));
    let there = match write {
        Some(write) => format!("{there} Write {write} to use it."),
        None => there,
    };
    words(if read_again { READ_AGAIN } else { "" }, there)
}

pub fn no_place(read_again: bool) -> Words {
    words(
        if read_again { READ_AGAIN } else { "" },
        "The server did not say where in your statement the error is. \
         The name may stand inside a function or a view that it uses.",
    )
}

const READ_AGAIN: &str = "Tandem has read the schema again.";

fn with_article(name: &str) -> String {
    let first = name.chars().next().map(|first| first.to_ascii_lowercase());
    match first {
        Some('a' | 'e' | 'i' | 'o' | 'u') => format!("an {name}"),
        _ => format!("a {name}"),
    }
}

/// `public, billing and audit`, or only the first of very many.
fn listed(names: &[String]) -> String {
    let (names, more) = match names.len() {
        0..=4 => (names, None),
        all => (&names[..3], Some(format!("{} more", all - 3))),
    };
    let names: Vec<_> = names.iter().chain(&more).map(String::as_str).collect();
    match names.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => names.concat(),
    }
}

/// Once, for a screen reader. The server's text can be long, so only its beginning.
pub fn announced(
    plain: Option<&Words>,
    said: Option<(&str, &str)>,
    place: Option<String>,
    found: Option<&str>,
) -> String {
    let mut all = match plain {
        Some((what, then)) => format!("{what} {then}"),
        None => "The run failed.".to_owned(),
    };
    if let Some((code, message)) = said {
        all.push_str(&format!(" {code} {message}."));
    }
    if let Some(place) = place {
        all.push_str(&format!(" {place}."));
    }
    if let Some(found) = found {
        all.push_str(&format!(" {found}"));
    }
    all
}

/// As `psql` writes an error with everything that the server told. People paste it where others know these words.
pub mod copied {
    pub const DETAIL: &str = "DETAIL";
    pub const HINT: &str = "HINT";
    pub const SCHEMA: &str = "SCHEMA NAME";
    pub const TABLE: &str = "TABLE NAME";
    pub const COLUMN: &str = "COLUMN NAME";
    pub const CONSTRAINT: &str = "CONSTRAINT NAME";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_reads_as_it_was_set() {
        for (ms, expected) in [
            (250, "250 ms"),
            (1_000, "1 s"),
            (30_000, "30 s"),
            (60_000, "1 min"),
            (90_000, "1 min 30 s"),
            (1_500, "1.5 s"),
            (600_000, "10 min"),
        ] {
            assert_eq!(limit(Duration::from_millis(ms)), expected);
        }
    }
}
