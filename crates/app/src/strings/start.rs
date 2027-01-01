//! The start screen.

use super::HERE;

pub const NO_SOURCE: &str = "No source connected";
/// For a window without a desk, which `desktop` opens until T112.
pub const CANNOT_ADD_YET: &str = "This version cannot add one yet.";

pub const ADD_TO_START: &str = "Add a source to start";
pub const ADD: &str = "Add";
pub const ENTER_DETAILS: &str = "Enter PostgreSQL details";

pub fn found_here() -> String {
    format!("Found on {HERE}. Nothing connects until you choose it.")
}
pub const LOOKING: &str = "Looking in ~/.pgpass and ~/.pg_service.conf for sources.";
pub const NONE_FOUND: &str = "~/.pgpass and ~/.pg_service.conf name none that Tandem can use. Nothing connects until you use a source.";

/// What a screen reader says for the button beside a source that was found.
pub fn add(name: &str) -> String {
    format!("{ADD} {name}")
}

pub const CHOOSE: &str = "Choose a source to start";
pub const CHOOSE_WHERE: &str =
    "Your sources are in the sidebar. Nothing connects until you run a statement.";
