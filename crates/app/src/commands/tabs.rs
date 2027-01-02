//! Commands of the tab bar. They are about the tab that has the focus in the bar, else about the one on top.

use super::{Command, Keys, window::CONTEXT};
use crate::strings::tabs::{self as text, command as name};
use gpui_kit::component::menu::ShowContextMenu;

gpui_kit::actions!(
    tabs,
    [
        New,
        Next,
        Previous,
        Close,
        Reopen,
        List,
        Rename,
        Duplicate,
        ChangeSource,
        MoveLeft,
        MoveRight,
        ToOtherSide,
        OtherSide,
    ]
);

pub(super) static COMMANDS: &[Command] = &[
    NEW,
    CLOSE,
    REOPEN,
    NEXT,
    PREVIOUS,
    LIST,
    RENAME,
    DUPLICATE,
    CHANGE_SOURCE,
    MOVE_LEFT,
    MOVE_RIGHT,
    TO_OTHER_SIDE,
    OTHER_SIDE,
    MENU,
];

pub const NEW: Command = Command {
    id: "tabs.new",
    title: text::NEW,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-t"],
        linux: &["ctrl-t"],
    },
    action: || Box::new(New),
};

pub const CLOSE: Command = Command {
    id: "tabs.close",
    title: name::CLOSE,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-w"],
        linux: &["ctrl-w"],
    },
    action: || Box::new(Close),
};

pub const REOPEN: Command = Command {
    id: "tabs.reopen",
    title: name::REOPEN,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-shift-t"],
        linux: &["ctrl-shift-t"],
    },
    action: || Box::new(Reopen),
};

pub const NEXT: Command = Command {
    id: "tabs.next",
    title: text::NEXT,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["ctrl-tab"],
        linux: &["ctrl-tab"],
    },
    action: || Box::new(Next),
};

pub const PREVIOUS: Command = Command {
    id: "tabs.previous",
    title: text::PREVIOUS,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["ctrl-shift-tab"],
        linux: &["ctrl-shift-tab"],
    },
    action: || Box::new(Previous),
};

pub const LIST: Command = Command {
    id: "tabs.list",
    title: name::LIST,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-3"],
        linux: &["ctrl-3"],
    },
    action: || Box::new(List),
};

pub const RENAME: Command = Command {
    id: "tabs.rename",
    title: name::RENAME,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["shift-f6"],
        linux: &["shift-f6"],
    },
    action: || Box::new(Rename),
};

/// Without a key of its own. The menu of the tab has one.
pub const DUPLICATE: Command = Command {
    id: "tabs.duplicate",
    title: name::DUPLICATE,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &[],
        linux: &[],
    },
    action: || Box::new(Duplicate),
};

/// Without a key of its own. The menu of the tab has one.
pub const CHANGE_SOURCE: Command = Command {
    id: "tabs.change-source",
    title: name::CHANGE_SOURCE,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &[],
        linux: &[],
    },
    action: || Box::new(ChangeSource),
};

pub const MOVE_LEFT: Command = Command {
    id: "tabs.move-left",
    title: name::MOVE_LEFT,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["ctrl-shift-pageup"],
        linux: &["ctrl-shift-pageup"],
    },
    action: || Box::new(MoveLeft),
};

pub const MOVE_RIGHT: Command = Command {
    id: "tabs.move-right",
    title: name::MOVE_RIGHT,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["ctrl-shift-pagedown"],
        linux: &["ctrl-shift-pagedown"],
    },
    action: || Box::new(MoveRight),
};

/// The only tab stays, and an empty one opens over there.
pub const TO_OTHER_SIDE: Command = Command {
    id: "tabs.to-other-side",
    title: name::TO_OTHER_SIDE,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-\\"],
        linux: &["ctrl-\\"],
    },
    action: || Box::new(ToOtherSide),
};

/// Goes there. Without a split there is none.
pub const OTHER_SIDE: Command = Command {
    id: "tabs.other-side",
    title: name::OTHER_SIDE,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["alt-cmd-\\"],
        linux: &["ctrl-alt-\\"],
    },
    action: || Box::new(OtherSide),
};

/// The kit's own action, which opens the menu of whatever has the focus. Rows and trees can have one that way.
pub const MENU: Command = Command {
    id: "tabs.menu",
    title: name::MENU,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["shift-f10"],
        linux: &["shift-f10", "menu"],
    },
    action: || Box::new(ShowContextMenu),
};
