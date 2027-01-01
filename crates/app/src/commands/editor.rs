//! Commands of a SQL tab. They work in the whole tab, also while the focus is in its results.

use super::{Command, Keys};
use crate::strings::{editor as text, errors};

gpui_kit::actions!(editor, [Run, Cancel, GoToError]);

/// Around the editor and the results of one tab.
pub const CONTEXT: &str = "SqlTab";

pub(super) static COMMANDS: &[Command] = &[RUN, CANCEL, GO_TO_ERROR];

pub const RUN: Command = Command {
    id: "editor.run",
    title: text::RUN,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-enter"],
        linux: &["ctrl-enter"],
    },
    action: || Box::new(Run),
};

pub const CANCEL: Command = Command {
    id: "editor.cancel",
    title: text::CANCEL,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-."],
        linux: &["ctrl-."],
    },
    action: || Box::new(Cancel),
};

pub const GO_TO_ERROR: Command = Command {
    id: "editor.go-to-error",
    title: errors::GO_TO,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["f2"],
        linux: &["f2"],
    },
    action: || Box::new(GoToError),
};
