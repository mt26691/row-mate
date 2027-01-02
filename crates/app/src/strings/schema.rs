//! The schema tree in the sidebar. Names come in as they are to be shown.

use super::{
    errors,
    form::{self, Words},
    numbers::count,
    tabs::ago_in_words,
};
use std::time::Duration;

/// What can be done there, by name.
pub mod command {
    pub const FILTER: &str = "Filter the tree";
    pub const COPY_NAME: &str = "Copy its name";
}

pub const FILTER: &str = "Filter by name";
pub const CLEAR: &str = "Clear the filter";
pub const TREE: &str = "Sources and their schemas";

// ------------------------------------------------------------ the folders

/// The schemas that PostgreSQL itself has in every database.
pub const SYSTEM: &str = "System schemas";
pub const VIEWS: &str = "Views";
pub const FUNCTIONS: &str = "Functions";
pub const TYPES: &str = "Types";
pub const PARTITIONS: &str = "Partitions";
pub const KEYS_AND_INDEXES: &str = "Keys and indexes";

/// `From postgis`
pub fn from_extension(name: &str) -> String {
    format!("From {name}")
}

// ------------------------------------------------------------ at the right end of a row

pub const FUNCTION: &str = "function";
pub const TYPE: &str = "type";
pub const MATERIALIZED: &str = "materialized";
pub const NO_ACCESS: &str = "no access";
pub const NOT_READ: &str = "not read";

/// `640`, `3.1k`, `388k`, `8.4M`, `118M`. Cut and not rounded, so that it never says more than there is.
pub fn short_count(number: u64) -> String {
    const UNITS: [(u64, &str, u64); 4] = [
        (1_000_000_000_000, "T", 100),
        (1_000_000_000, "B", 100),
        (1_000_000, "M", 100),
        (1_000, "k", 10),
    ];
    for (unit, letter, whole_from) in UNITS {
        if number >= unit {
            let tenths = number / (unit / 10);
            return match (tenths / 10, tenths % 10) {
                (whole, 0) => format!("{}{letter}", count(whole)),
                (whole, _) if whole >= whole_from => format!("{}{letter}", count(whole)),
                (whole, tenth) => format!("{whole}.{tenth}{letter}"),
            };
        }
    }
    number.to_string()
}

/// `1,200 so far`
pub fn so_far(tables: u64) -> String {
    format!("{} so far", count(tables))
}

/// `212 found`
pub fn found(hits: usize) -> String {
    format!("{} found", count(hits as u64))
}

/// `3 partitions`, if it is only those that have what was typed.
pub fn partitions(hits: usize) -> String {
    plural(hits, "partition")
}

/// The type of a column: `int8, key`, `int8 → payments`.
pub fn column(type_name: &str, is_key: bool, to: Option<&str>) -> String {
    let key = if is_key { ", key" } else { "" };
    let to = to.map_or_else(String::new, |to| format!(" → {to}"));
    format!("{type_name}{key}{to}")
}

/// `payment_id → payments`
pub fn leads_to(columns: &str, to: &str) -> String {
    format!("{columns} → {to}")
}

/// `unique, email`
pub fn unique(columns: &str) -> String {
    format!("unique, {columns}")
}

/// `primary, id`
pub fn primary(columns: &str) -> String {
    format!("primary, {columns}")
}

/// An index that the server does not use.
pub fn not_in_use(columns: &str) -> String {
    format!("not in use, {columns}")
}

// ------------------------------------------------------------ while it is read

pub const READING_SCHEMAS: &str = "Reading the schemas…";
pub const WAITING: &str = "Waiting for the password…";

/// `Reading billing…`
pub fn reading(schema: &str) -> String {
    format!("Reading {schema}…")
}

// ------------------------------------------------------------ in the place of what is missing

pub const TRY_AGAIN: &str = "Try again";
pub const READ_AGAIN: &str = "Read again";
pub const CONNECT: &str = "Connect";
pub const CONNECT_AGAIN: &str = "Connect again";
pub const COPY: &str = "Copy";
pub const COPIED: &str = "Copied";

pub const NO_TABLES: &str = "No tables in this schema.";
pub const COLUMNS_NOT_READ: &str = "The columns are not read yet.";

pub fn empty() -> Words {
    words(
        "This database has no tables yet",
        "After you have created some, read the schema again.",
    )
}

/// Nobody gave the password, or the source leads somewhere else now.
pub fn not_connected(source: &str) -> Words {
    words(
        "Not connected",
        &format!("The schema of {source} has not been read."),
    )
}

pub fn not_read_yet(schema: &str) -> Words {
    words(&format!("{schema} is not read yet"), "")
}

/// `Read billing`
pub fn read(schema: &str) -> String {
    format!("Read {schema}")
}

pub const SCHEMA_FAILED: &str = "The schema could not be read";
pub const FUNCTIONS_FAILED: &str = "The functions could not be read";
pub const TYPES_FAILED: &str = "The types could not be read";

/// `billing could not be read`
pub fn failed(schema: &str) -> String {
    format!("{schema} could not be read")
}

/// Why it could not, where the words for a run would speak of a statement.
pub fn no_free_connection() -> String {
    format!(
        "{} Try again in a moment, or close connections you no longer need.",
        form::no_free_slot().0
    )
}

pub const LOST: &str = "The connection was lost.";

/// `The server stopped it after 30 s: canceling statement due to statement timeout`
pub fn time_limit(after: Option<Duration>, message: &str) -> String {
    match after {
        Some(after) => format!(
            "The server stopped it after {}: {message}",
            errors::limit(after)
        ),
        None => format!("The server stopped it: {message}"),
    }
}

pub fn our_fault() -> String {
    errors::our_fault().0
}

// ------------------------------------------------------------ at the foot

pub const NOTHING_CONNECTS: &str =
    "Nothing connects until you open a source here or run a statement.";

/// `linh_ro may not look into audit`, and what the person can do.
pub fn no_access(role: &str, schema: &str, owner: &str) -> Words {
    words(
        &format!("{role} may not look into {schema}"),
        &format!("Ask the owner, {owner}, for this:"),
    )
}

pub fn lost(source: &str, ago: Duration) -> Words {
    words(
        &format!("Connection to {source} lost"),
        &format!(
            "This schema was read {} and may have changed since.",
            ago_in_words(ago)
        ),
    )
}

/// `Schema read 2 h ago`
pub fn age(ago: Duration) -> String {
    format!("Schema read {}", ago_in_words(ago))
}

pub const BEING_READ: &str = "The schema is being read, so more may be found in a moment.";

pub const PART_NOT_SEARCHED: &str =
    "Some functions or types could not be read, so they are not searched.";

/// Schemas and sources that the filter did not look into: `billing is not read yet, so nothing of it is here.`
pub fn not_searched(schemas: &[String], sources: usize) -> String {
    nothing_of(unread(schemas, sources))
}

fn nothing_of((who, many): (String, bool)) -> String {
    match many {
        false => format!("{who} is not read yet, so nothing of it is here."),
        true => format!("{who} are not read yet, so nothing of them is here."),
    }
}

/// Which of the schemas of PostgreSQL itself are not read.
pub enum OfSystem {
    One(String),
    Some,
    All,
}

impl OfSystem {
    /// As [`unread`].
    fn unread(&self) -> (String, bool) {
        match self {
            Self::One(name) => (name.clone(), false),
            Self::Some => ("Some system schemas".to_owned(), true),
            Self::All => ("The system schemas".to_owned(), true),
        }
    }
}

/// `The system schemas are not read yet, so nothing of them is here.`
pub fn of_system_not_searched(them: &OfSystem) -> String {
    nothing_of(them.unread())
}

/// `In orders-dev your role may not look into pg_catalog.`
pub fn closed(schema: &str, sources: &[String]) -> String {
    format!("{}.", may_not_look(schema, sources))
}

/// The same, where something was found elsewhere.
pub fn closed_not_searched(schema: &str, sources: &[String]) -> String {
    let may_not = may_not_look(schema, sources);
    format!("{may_not}, so nothing of it is here.")
}

fn may_not_look(schema: &str, sources: &[String]) -> String {
    let sources = list(sources, "source");
    format!("In {sources} your role may not look into {schema}")
}

/// `The system schemas are not read yet.`
pub fn of_system_not_read(them: &OfSystem) -> String {
    not_yet(them.unread())
}

/// `Read them too`, below a sentence that names them.
pub fn read_of_system(them: &OfSystem) -> String {
    match them {
        OfSystem::One(name) => format!("Read {name} too"),
        OfSystem::Some | OfSystem::All => "Read them too".to_owned(),
    }
}

/// `Read billing too`, `Read both too`, `Read all 7 too`
pub fn read_too(schemas: &[String]) -> String {
    match schemas {
        [one] => format!("Read {one} too"),
        [_, _] => "Read both too".to_owned(),
        all => format!("Read all {} too", count(all.len() as u64)),
    }
}

// ------------------------------------------------------------ the filter finds nothing

/// `looked` are the schemas that were searched, and `ago` is the age of the oldest.
pub fn nothing_called(
    typed: &str,
    looked: &[String],
    ago: Option<Duration>,
    schemas: &[String],
    sources: usize,
) -> Words {
    let what = match looked {
        [] => "Tandem has read no schema yet.".to_owned(),
        looked => {
            let names = list(looked, "schema");
            let read = ago.map_or_else(String::new, |ago| format!(", read {}", ago_in_words(ago)));
            format!("Tandem looked at the tables, views, functions and types of {names}{read}.")
        }
    };
    let rest = match (schemas.len(), sources) {
        (0, 0) => String::new(),
        _ => format!(" {}", not_yet(unread(schemas, sources))),
    };
    words(
        &format!("Nothing is called “{typed}”"),
        &format!("{what}{rest}"),
    )
}

fn not_yet((who, many): (String, bool)) -> String {
    format!("{who} {} not read yet.", if many { "are" } else { "is" })
}

/// The subject of a sentence, and whether it is more than one.
fn unread(schemas: &[String], sources: usize) -> (String, bool) {
    let of_sources = match sources {
        0 => None,
        1 => Some("one source".to_owned()),
        many => Some(format!("{} sources", in_words(many))),
    };
    let of_schemas = (!schemas.is_empty()).then(|| list(schemas, "schema"));
    let who = match (of_schemas, of_sources) {
        (Some(_), Some(sources)) if let [one, other] = schemas => {
            format!("{one}, {other} and {sources}")
        }
        (Some(schemas), Some(sources)) => format!("{schemas} and {sources}"),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => String::new(),
    };
    let begins_with_ours = schemas.is_empty() || schemas.len() > 2;
    (capital(&who, begins_with_ours), schemas.len() + sources > 1)
}

/// `public`, `public and billing`, `five schemas`
fn list(names: &[String], what: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        many => format!("{} {what}s", in_words(many.len())),
    }
}

/// A sentence may begin with a word of ours, but the name of a schema stays as it is.
fn capital(words: &str, is_ours: bool) -> String {
    let mut letters = words.chars();
    match letters.next().filter(|_| is_ours) {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words.to_owned(),
    }
}

fn in_words(number: usize) -> String {
    const WORDS: [&str; 10] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    WORDS
        .get(number)
        .map_or_else(|| count(number as u64), |word| (*word).to_owned())
}

// ------------------------------------------------------------ menus and tooltips

pub const OPEN_ROWS: &str = "Open its rows";

/// `Read public again`
pub fn read_again(schema: &str) -> String {
    format!("Read {schema} again")
}

pub const READ_SCHEMA: &str = "Read the schema";
pub const READ_SCHEMA_AGAIN: &str = "Read the schema again";

/// For a screen reader.
pub fn menu_of(row: &str) -> String {
    format!("Menu of {row}")
}

pub fn ago(ago: Duration) -> String {
    ago_in_words(ago)
}

/// `Extension postgis: 1 table, 2 views, 770 functions, 9 types`
pub fn extension(name: &str, holds: &[usize; 4]) -> String {
    let all = holds
        .iter()
        .zip(["table", "view", "function", "type"])
        .filter(|(number, _)| **number > 0)
        .map(|(number, what)| plural(*number, what));
    format!("Extension {name}: {}", all.collect::<Vec<_>>().join(", "))
}

/// What stands in the row of the schemas that PostgreSQL itself has in every database.
pub fn system(schemas: &[String]) -> String {
    format!("Belongs to PostgreSQL itself:\n{}", schemas.join(", "))
}

/// `box(geometry) → box2d`
pub fn signature(name: &str, takes: &str, gives: Option<&str>) -> String {
    let gives = gives.map_or_else(String::new, |gives| format!(" → {gives}"));
    format!("{name}({takes}){gives}")
}

// ------------------------------------------------------------ for a screen reader

/// What a row says. It says by itself its level, which one of how many it is, and whether it is folded.
pub mod says {
    use super::{count, numbers_in_words, plural};
    use crate::strings::sources;
    use tandem_core::Environment;

    /// What goes on in a source, behind its name.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum State {
        Quiet,
        Reading,
        Waiting,
        Removing,
        Lost,
        Failed,
    }

    /// `prod-replica, Production, connection lost`
    pub fn source(name: &str, environment: Environment, state: State) -> String {
        let name = match environment {
            Environment::Production => sources::production(name),
            _ => name.to_owned(),
        };
        let state = match state {
            State::Quiet => return name,
            State::Reading => "reading",
            State::Waiting => sources::WAITS,
            State::Removing => sources::REMOVING,
            State::Lost => "connection lost",
            State::Failed => "could not be read",
        };
        format!("{name}, {state}")
    }

    /// `public, schema, 41 tables`. `end` is what stands at its right end.
    pub fn schema(name: &str, end: Option<&str>) -> String {
        match end {
            Some(end) => format!("{name}, schema, {end}"),
            None => format!("{name}, schema"),
        }
    }

    pub fn tables(number: u64) -> String {
        match number {
            1 => "1 table".to_owned(),
            _ => format!("{} tables", count(number)),
        }
    }

    /// `Partitions, 24`
    pub fn folder(name: &str, end: &str) -> String {
        format!("{name}, {end}")
    }

    /// `orders, table, about 8.4 million rows`
    pub fn relation(name: &str, kind: &str, rows: Option<u64>) -> String {
        let rows = rows.map_or_else(String::new, |rows| format!(", {}", about_rows(rows)));
        format!("{name}, {kind}{rows}")
    }

    pub const TABLE: &str = "table";
    pub const FOREIGN_TABLE: &str = "foreign table";
    pub const VIEW: &str = "view";
    pub const MATERIALIZED_VIEW: &str = "materialized view";

    fn about_rows(rows: u64) -> String {
        match rows {
            1 => "about 1 row".to_owned(),
            rows => format!("about {} rows", numbers_in_words(rows)),
        }
    }

    /// `orders_2026_02, partition of orders, about 351 thousand rows`
    pub fn partition(name: &str, of: &str, rows: Option<u64>) -> String {
        relation(name, &format!("partition of {of}"), rows)
    }

    /// `payment_id, column, int8, leads to payments`
    pub fn column(name: &str, type_name: &str, is_key: bool, to: Option<&str>) -> String {
        let key = if is_key { ", key" } else { "" };
        let to = to.map_or_else(String::new, |to| format!(", leads to {to}"));
        format!("{name}, column, {type_name}{key}{to}")
    }

    pub fn key(name: &str, what: &str) -> String {
        format!("{name}, key, {what}")
    }

    pub fn index(name: &str, what: &str) -> String {
        format!("{name}, index, {what}")
    }

    /// `box, function, takes geometry`
    pub fn function(name: &str, takes: &str) -> String {
        match takes {
            "" => format!("{name}, function, takes nothing"),
            takes => format!("{name}, function, takes {takes}"),
        }
    }

    pub fn user_type(name: &str) -> String {
        format!("{name}, type")
    }

    /// `From the extension postgis, 782 objects`. `found` is as on the screen.
    pub fn extension(name: &str, all: usize, found: Option<&str>) -> String {
        let how_many = found.map_or_else(|| plural(all, "object"), str::to_owned);
        format!("From the extension {name}, {how_many}")
    }

    /// `Reading public`
    pub fn reading(schema: Option<&str>, source: &str) -> String {
        match schema {
            Some(schema) => format!("Reading {schema}"),
            None => format!("Reading the schemas of {source}"),
        }
    }

    /// `public, 41 tables`
    pub fn read(schema: &str, number: u64) -> String {
        format!("{schema}, {}", tables(number))
    }

    /// `prod-replica, 3 schemas`
    pub fn read_source(source: &str, schemas: usize) -> String {
        format!("{source}, {}", plural(schemas, "schema"))
    }

    /// `29 found, 27 of them from extensions`
    pub fn found(all: usize, from_extensions: usize) -> String {
        match from_extensions {
            0 => super::found(all),
            _ => format!(
                "{}, {} of them from extensions",
                super::found(all),
                count(from_extensions as u64)
            ),
        }
    }

    pub const NAME_COPIED: &str = "The name is copied";
}

/// `8.4 million`, `351 thousand`, `640`
fn numbers_in_words(number: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (1_000_000_000_000, "trillion"),
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1_000, "thousand"),
    ];
    for (unit, word) in UNITS {
        if number >= unit {
            let (whole, tenth) = (number / unit, number % unit / (unit / 10));
            return match tenth {
                0 => format!("{} {word}", count(whole)),
                _ if whole >= 100 => format!("{} {word}", count(whole)),
                _ => format!("{whole}.{tenth} {word}"),
            };
        }
    }
    number.to_string()
}

fn plural(number: usize, what: &str) -> String {
    match number {
        1 => format!("1 {what}"),
        _ => format!("{} {what}s", count(number as u64)),
    }
}

fn words(what: &str, then: &str) -> Words {
    (what.to_owned(), then.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_in_the_tree_is_as_short_as_in_the_design() {
        let cases = [
            (0, "0"),
            (640, "640"),
            (999, "999"),
            (1_000, "1k"),
            (3_140, "3.1k"),
            (8_500, "8.5k"),
            (88_240, "88k"),
            (351_200, "351k"),
            (999_999, "999k"),
            (1_100_000, "1.1M"),
            (8_412_345, "8.4M"),
            (11_300_000, "11.3M"),
            (64_000_000, "64M"),
            (118_900_000, "118M"),
            (2_500_000_000, "2.5B"),
            (u64::MAX, "18,446,744T"),
        ];
        for (number, expected) in cases {
            assert_eq!(short_count(number), expected);
        }
    }

    #[test]
    fn what_a_row_says_reads_like_a_sentence() {
        assert_eq!(
            says::relation("orders", says::TABLE, Some(8_412_345)),
            "orders, table, about 8.4 million rows"
        );
        assert_eq!(
            says::partition("orders_2026_02", "orders", Some(351_200)),
            "orders_2026_02, partition of orders, about 351 thousand rows"
        );
        assert_eq!(
            says::relation("drafts", says::TABLE, None),
            "drafts, table",
            "never counted is not 0"
        );
        assert_eq!(
            says::function("box", "geometry"),
            "box, function, takes geometry"
        );
        assert_eq!(
            says::extension("postgis", 782, None),
            "From the extension postgis, 782 objects"
        );
        assert_eq!(says::found(29, 27), "29 found, 27 of them from extensions");
        assert_eq!(says::found(4, 0), "4 found");
    }

    #[test]
    fn what_was_not_searched_is_named_as_long_as_there_is_room() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let cases: [(Vec<String>, usize, &str); 7] = [
            (
                names(&["billing"]),
                0,
                "billing is not read yet, so nothing of it is here.",
            ),
            (
                names(&["billing", "audit"]),
                0,
                "billing and audit are not read yet, so nothing of them is here.",
            ),
            (
                names(&["a", "b", "c"]),
                0,
                "Three schemas are not read yet, so nothing of them is here.",
            ),
            (
                vec![],
                5,
                "Five sources are not read yet, so nothing of them is here.",
            ),
            (
                vec![],
                1,
                "One source is not read yet, so nothing of it is here.",
            ),
            (
                names(&["billing"]),
                1,
                "billing and one source are not read yet, so nothing of them is here.",
            ),
            (
                names(&["billing", "audit"]),
                3,
                "billing, audit and three sources are not read yet, so nothing of them is here.",
            ),
        ];
        for (schemas, sources, expected) in cases {
            assert_eq!(not_searched(&schemas, sources), expected);
        }
    }

    #[test]
    fn a_filter_that_finds_nothing_says_where_it_looked() {
        let two_hours = Some(Duration::from_secs(2 * 60 * 60));
        let (what, then) = nothing_called(
            "paymet",
            &["public".to_owned()],
            two_hours,
            &["billing".to_owned()],
            0,
        );
        assert_eq!(what, "Nothing is called “paymet”");
        assert_eq!(
            then,
            "Tandem looked at the tables, views, functions and types of public, read 2 h ago. billing is not read yet."
        );
        assert_eq!(
            nothing_called("x", &[], None, &[], 2).1,
            "Tandem has read no schema yet. Two sources are not read yet."
        );
    }

    #[test]
    fn what_was_not_read_of_postgresql_is_said_as_far_as_it_is_true() {
        let one = OfSystem::One("information_schema".to_owned());
        assert_eq!(
            [&one, &OfSystem::Some, &OfSystem::All].map(of_system_not_read),
            [
                "information_schema is not read yet.",
                "Some system schemas are not read yet.",
                "The system schemas are not read yet.",
            ]
        );
        assert_eq!(read_of_system(&one), "Read information_schema too");
        assert_eq!(read_of_system(&OfSystem::Some), "Read them too");
    }

    #[test]
    fn a_closed_schema_is_named_with_its_sources() {
        let sources = ["orders", "staging", "audit"].map(str::to_owned);
        assert_eq!(
            closed("pg_catalog", &sources[..2]),
            "In orders and staging your role may not look into pg_catalog."
        );
        assert_eq!(
            closed_not_searched("pg_catalog", &sources),
            "In three sources your role may not look into pg_catalog, so nothing of it is here."
        );
    }

    #[test]
    fn an_extension_lists_only_what_it_has() {
        assert_eq!(
            extension("postgis", &[1, 2, 770, 9]),
            "Extension postgis: 1 table, 2 views, 770 functions, 9 types"
        );
        assert_eq!(
            extension("pg_trgm", &[0, 0, 31, 0]),
            "Extension pg_trgm: 31 functions"
        );
    }
}
