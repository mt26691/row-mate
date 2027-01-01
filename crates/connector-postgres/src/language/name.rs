//! How a name has to be written so that the server finds what is called so.

use std::borrow::Cow;

/// The words of PostgreSQL 15 to 19 that are no name without quotes, in the order of the alphabet. `system_user` came
/// with 16. About 400 other keywords can be names as they are.
pub(super) const RESERVED: &[&str] = &[
    "all",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "authorization",
    "binary",
    "both",
    "case",
    "cast",
    "check",
    "collate",
    "collation",
    "column",
    "concurrently",
    "constraint",
    "create",
    "cross",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "default",
    "deferrable",
    "desc",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "false",
    "fetch",
    "for",
    "foreign",
    "freeze",
    "from",
    "full",
    "grant",
    "group",
    "having",
    "ilike",
    "in",
    "initially",
    "inner",
    "intersect",
    "into",
    "is",
    "isnull",
    "join",
    "lateral",
    "leading",
    "left",
    "like",
    "limit",
    "localtime",
    "localtimestamp",
    "natural",
    "not",
    "notnull",
    "null",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "outer",
    "overlaps",
    "placing",
    "primary",
    "references",
    "returning",
    "right",
    "select",
    "session_user",
    "similar",
    "some",
    "symmetric",
    "system_user",
    "table",
    "tablesample",
    "then",
    "to",
    "trailing",
    "true",
    "union",
    "unique",
    "user",
    "using",
    "variadic",
    "verbose",
    "when",
    "where",
    "window",
    "with",
];

/// The name of a schema, a table, a column or a role, in quotes only if it needs them.
///
/// Behind a dot the server takes every word, such as `public.user`. That is quoted all the same, because whoever takes
/// the schema away would get another meaning: `SELECT * FROM user` is the name of the role.
pub(crate) fn quote_name(name: &str) -> Cow<'_, str> {
    let goes_on = |c: char| starts(c) || c.is_ascii_digit() || c == '$';
    let is_plain = name.starts_with(starts) && name.chars().all(goes_on);
    if is_plain && !is_reserved(name) {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(format!("\"{}\"", name.replace('"', "\"\"")))
    }
}

/// Whether this word, in small letters, can be no name as it is.
pub(crate) fn is_reserved(word: &str) -> bool {
    RESERVED.binary_search(&word).is_ok()
}

/// The server takes every character behind ASCII for a letter, also a space that only looks like one. Real letters are
/// enough for a human. It makes small letters of A to Z, and in a database with one byte for each character also of
/// letters such as `É`.
fn starts(c: char) -> bool {
    match c {
        'a'..='z' | '_' => true,
        _ => !c.is_ascii() && c.is_alphabetic() && !c.is_uppercase(),
    }
}
