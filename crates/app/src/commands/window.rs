//! Commands that work everywhere in the window, also while somebody types.

use super::{Command, Keys};
use crate::strings::window as text;
use gpui_kit::App;

gpui_kit::actions!(tandem, [Quit]);

/// The kit puts this context around everything in a window, its dialogs included.
pub const CONTEXT: &str = "Root";

pub(super) static COMMANDS: &[Command] = &[Command {
    id: "window.quit",
    title: text::QUIT,
    context: CONTEXT,
    while_typing: true,
    keys: Keys {
        mac: &["cmd-q"],
        linux: &["ctrl-q"],
    },
    action: || Box::new(Quit),
}];

pub(super) fn handle(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
}
