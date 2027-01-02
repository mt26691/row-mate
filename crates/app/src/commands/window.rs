//! Commands that work everywhere in the window, also while somebody types.

use super::{Command, Keys};
use crate::{shell, strings::window as text};
use gpui_kit::App;

gpui_kit::actions!(tandem, [Quit, Sidebar]);

/// The kit puts this context around everything in a window, its dialogs included.
pub const CONTEXT: &str = "Root";

pub(super) static COMMANDS: &[Command] = &[QUIT, SIDEBAR];

const QUIT: Command = Command {
    id: "window.quit",
    title: text::QUIT,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-q"],
        linux: &["ctrl-q"],
    },
    action: || Box::new(Quit),
};

/// Puts the focus there, and hides it if the focus is there already.
pub const SIDEBAR: Command = Command {
    id: "window.sidebar",
    title: text::SIDEBAR,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-1"],
        linux: &["ctrl-1"],
    },
    action: || Box::new(Sidebar),
};

pub(super) fn handle(cx: &mut App) {
    // Here and not in the window, which does not hear of the menu while another program is in front.
    cx.on_action(|_: &Quit, cx| shell::quit(cx));
}
