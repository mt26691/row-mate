//! Commands of the results of a SQL tab. The arrow keys, Home, End and the page keys belong to the kit's table.

use super::{Command, Keys, editor};
use crate::strings::grid as text;

gpui_kit::actions!(grid, [Switch, FirstRow, LastRow, Wider, Narrower, Fit]);

/// Around the rows.
pub const CONTEXT: &str = "Rows";

pub(super) static COMMANDS: &[Command] = &[
    Command {
        id: "grid.switch",
        title: text::SWITCH,
        context: editor::CONTEXT,
        while_typing: true,
        keys: Keys {
            mac: &["f6"],
            linux: &["f6"],
        },
        action: || Box::new(Switch),
    },
    Command {
        id: "grid.first-row",
        title: text::FIRST_ROW,
        context: CONTEXT,
        while_typing: false,
        keys: Keys {
            mac: &["cmd-up", "cmd-home"],
            linux: &["ctrl-home", "ctrl-up"],
        },
        action: || Box::new(FirstRow),
    },
    Command {
        id: "grid.last-row",
        title: text::LAST_ROW,
        context: CONTEXT,
        while_typing: false,
        keys: Keys {
            mac: &["cmd-down", "cmd-end"],
            linux: &["ctrl-end", "ctrl-down"],
        },
        action: || Box::new(LastRow),
    },
    Command {
        id: "grid.wider",
        title: text::WIDER,
        context: CONTEXT,
        while_typing: false,
        keys: Keys {
            mac: &["alt-right"],
            linux: &["alt-right"],
        },
        action: || Box::new(Wider),
    },
    Command {
        id: "grid.narrower",
        title: text::NARROWER,
        context: CONTEXT,
        while_typing: false,
        keys: Keys {
            mac: &["alt-left"],
            linux: &["alt-left"],
        },
        action: || Box::new(Narrower),
    },
    Command {
        id: "grid.fit",
        title: text::FIT,
        context: CONTEXT,
        while_typing: false,
        keys: Keys {
            mac: &["alt-down"],
            linux: &["alt-down"],
        },
        action: || Box::new(Fit),
    },
];
