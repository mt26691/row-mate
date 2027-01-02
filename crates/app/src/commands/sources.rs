//! Commands of the list of sources. They are about the one whose row has the focus.

use super::{Command, Keys};
use crate::strings::sources as text;

gpui_kit::actions!(sources, [Remove]);

/// Around the list.
pub const CONTEXT: &str = "Sources";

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
