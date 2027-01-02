//! Groups of sources, which have names of their own (SRC-8).

use super::{ENTER, ESC};
use tandem_core::{BadGroupName, GroupName};

pub const GROUP: &str = "Group";
/// In the menu of a source.
pub const CHOOSE: &str = "Group…";
/// In the empty field.
pub const NONE: &str = "None";
pub const NO_GROUP: &str = "No group";
/// The button at the end of the field.
pub const SHOW_ALL: &str = "Show all groups";

pub fn of(source: &str) -> String {
    format!("Group of {source}")
}

pub fn new(name: &str) -> String {
    format!("New group “{name}”")
}

pub fn sources(count: usize) -> String {
    match count {
        1 => "1 source".to_owned(),
        count => format!("{count} sources"),
    }
}

/// Below the field in the form.
pub const ONLY_SORTS: &str =
    "A group only sorts the list. The environment decides what Tandem asks before it runs.";
pub const MADE_ON_SAVE: &str = "The group is made when you save the source.";

/// Why this cannot be the name of a group. `None` for no name at all.
pub fn wrong(why: BadGroupName) -> Option<(String, String)> {
    let (what, then) = match why {
        BadGroupName::Empty => return None,
        BadGroupName::TooLong => (
            "This name is too long.",
            format!("It can have {} characters.", GroupName::MOST),
        ),
        BadGroupName::HiddenCharacter(_) => (
            "This name has a character that nobody sees.",
            "Type it instead of pasting it.".to_owned(),
        ),
    };
    Some((what.to_owned(), then))
}

// The menu of a group.

pub fn menu_of(name: &str) -> String {
    format!("Menu of the group {name}")
}
pub const RENAME: &str = "Rename";
pub const FOLD_OTHERS: &str = "Fold all others";
pub const UNGROUP: &str = "Ungroup";

pub fn keeps(sources: usize) -> String {
    format!("keeps {}", self::sources(sources))
}

// A name in its place.

pub const NAME: &str = "Name of the group";

/// Below the field, in two parts because the first one stands out.
pub fn exists(there: &str, old: &str) -> (String, String) {
    (
        format!("{there} exists already."),
        format!("{ENTER} puts both together, {ESC} keeps {old}."),
    )
}

// What a folded group says of its sources.

pub const ONE_LOST: &str = "1 lost";
pub const ONE_NOT_READ: &str = "1 not read";
pub const PASSWORD: &str = "password";
pub const READING: &str = "reading";
pub const REMOVING: &str = super::sources::REMOVING;

pub fn need_you(sources: usize) -> String {
    format!("{sources} need you")
}

pub const LOST: &str = "connection lost";
pub const NOT_READ: &str = "schema not read";
pub const WAITS: &str = super::sources::WAITS;

// What happened, at the foot of the sidebar.

pub const UNDO: &str = "Undo";

pub fn ungrouped(name: &str, sources: usize) -> (String, String) {
    (
        format!("“{name}” is no longer a group"),
        match sources {
            1 => "Its source stands above the groups now.".to_owned(),
            count => format!("Its {count} sources stand above the groups now."),
        },
    )
}

pub fn renamed(name: &str, to: &str) -> String {
    format!("“{name}” is called “{to}” now")
}

pub fn joined(name: &str, to: &str) -> String {
    format!("“{name}” is part of “{to}” now")
}

/// Where a source is now.
pub fn is_in(source: &str, group: Option<&str>) -> String {
    match group {
        Some(group) => format!("{source} is in {group} now"),
        None => format!("{source} has no group now"),
    }
}

/// One of the sources is being removed, so nothing has happened.
pub fn refused(going: Option<&str>) -> (String, String) {
    let going = going.unwrap_or("One of these sources");
    (
        "The groups were not changed".to_owned(),
        format!("{going} is being removed. Try again when it is gone."),
    )
}

/// For a screen reader.
pub mod says {
    pub fn group(name: &str, sources: Option<usize>) -> String {
        match sources {
            Some(sources) => format!("{name}, group, {}", super::sources(sources)),
            None => format!("{name}, group"),
        }
    }

    pub fn ungrouped(name: &str, sources: usize) -> String {
        match sources {
            1 => format!("{name} is no longer a group, its source stays"),
            count => format!("{name} is no longer a group, its {count} sources stay"),
        }
    }

    pub fn exists(there: &str) -> String {
        format!("{there} exists already, Enter puts both together")
    }

    pub const UNDONE: &str = "The groups are as before";
}
