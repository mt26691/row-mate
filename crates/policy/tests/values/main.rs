//! What becomes of a value on its way to an agent.
#![cfg(test)]

mod columns;
mod contents;
mod everyday;
mod json;
mod planted;
mod readings;
mod reviewed;
mod time;

use tandem_core::{ColumnMask, NameRule};
use tandem_policy::for_agent;

/// What an agent gets of this value in a column that nothing is known against.
fn open(value: &str) -> String {
    let left = for_agent(Some(value), &ColumnMask::Open, &NameRule::default());
    left.expect("it is no NULL").into_string()
}

/// A failing case names its input and not only what came of it.
fn each(cases: &[(&str, &str)]) {
    for (value, expected) in cases {
        assert_eq!(open(value), *expected, "{value}");
    }
}
