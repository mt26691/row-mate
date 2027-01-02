//! Commands of the schema tree. The arrow keys, Home and End are those of any tree, and letters are its filter.

use super::{Command, Keys};
use crate::strings::schema::{self as text, command as name};

gpui_kit::actions!(schema, [Open, CopyName]);

/// Around the rows, and not around the field of the filter.
pub const CONTEXT: &str = "Schema";

pub(super) static COMMANDS: &[Command] = &[OPEN, COPY_NAME];

/// On a table, a view or a partition. What else Enter does in the tree needs no name.
pub const OPEN: Command = Command {
    id: "schema.open",
    title: text::OPEN_ROWS,
    context: CONTEXT,
    while_typing: false,
    keys: Keys {
        mac: &["enter"],
        linux: &["enter"],
    },
    action: || Box::new(Open),
};

pub const COPY_NAME: Command = Command {
    id: "schema.copy-name",
    title: name::COPY_NAME,
    context: CONTEXT,
    while_typing: false,
    keys: Keys {
        mac: &["cmd-c"],
        linux: &["ctrl-c"],
    },
    action: || Box::new(CopyName),
};
