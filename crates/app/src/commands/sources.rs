//! Commands for a source, in the tree of the sidebar. They are about the one whose own row is selected.

use super::{Command, Keys};
use crate::strings::{groups, sources as text};

gpui_kit::actions!(sources, [Remove, Group, Undo]);

/// Sources are rows of the tree like their tables.
pub const CONTEXT: &str = super::schema::CONTEXT;

pub(super) static COMMANDS: &[Command] = &[GROUP, UNDO, REMOVE];

/// Which group it is in.
pub const GROUP: Command = Command {
    id: "sources.group",
    title: groups::CHOOSE,
    context: CONTEXT,
    while_typing: false,
    keys: Keys {
        mac: &["cmd-g"],
        linux: &["ctrl-g"],
    },
    action: || Box::new(Group),
};

/// What was done to the groups last, while the foot of the sidebar offers it.
pub const UNDO: Command = Command {
    id: "sources.undo",
    title: groups::UNDO,
    context: CONTEXT,
    while_typing: false,
    keys: Keys {
        mac: &["cmd-z"],
        linux: &["ctrl-z"],
    },
    action: || Box::new(Undo),
};

/// Asks before it does anything.
pub const REMOVE: Command = Command {
    id: "sources.remove",
    title: text::REMOVE,
    context: CONTEXT,
    while_typing: false,
    keys: Keys {
        mac: &["backspace", "delete"],
        linux: &["delete", "backspace"],
    },
    action: || Box::new(Remove),
};
