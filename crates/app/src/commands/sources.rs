//! Commands for a source, in the tree of the sidebar. They are about the one whose own row is selected.

use super::{Command, Keys};
use crate::strings::sources as text;

gpui_kit::actions!(sources, [Remove]);

/// Sources are rows of the tree like their tables.
pub const CONTEXT: &str = super::schema::CONTEXT;

pub(super) static COMMANDS: &[Command] = &[REMOVE];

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
