//! Commands of the tab bar.

use super::{Command, Keys, window::CONTEXT};
use crate::strings::tabs as text;

gpui_kit::actions!(tabs, [New, Next, Previous]);

pub(super) static COMMANDS: &[Command] = &[
    Command {
        id: "tabs.new",
        title: text::NEW,
        context: CONTEXT,
        keys: Keys {
            mac: &["cmd-t"],
            linux: &["ctrl-t"],
        },
        action: || Box::new(New),
        while_typing: true,
    },
    Command {
        id: "tabs.next",
        title: text::NEXT,
        context: CONTEXT,
        keys: Keys {
            mac: &["ctrl-tab"],
            linux: &["ctrl-tab"],
        },
        action: || Box::new(Next),
        while_typing: true,
    },
    Command {
        id: "tabs.previous",
        title: text::PREVIOUS,
        context: CONTEXT,
        keys: Keys {
            mac: &["ctrl-shift-tab"],
            linux: &["ctrl-shift-tab"],
        },
        action: || Box::new(Previous),
        while_typing: true,
    },
];
