//! Every command of the app with its name, its keys and the place where it works.
//!
//! A screen has a file here with its `COMMANDS`, which [`all`] lists. Menus, the search over commands, tooltips and the
//! key bindings all read this list, so a command has one name and one set of keys. Only what works is in it.

pub mod editor;
pub mod grid;
pub mod schema;
pub mod sources;
pub mod tabs;
#[cfg(test)]
mod tests;
pub mod window;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem};
use std::rc::Rc;

/// Something a person can do by name or by key.
pub struct Command {
    /// Stays the same when the name changes. For settings, tests and the log.
    pub id: &'static str,
    pub title: &'static str,
    /// The key context that has to be around the focus.
    pub context: &'static str,
    /// Also while a text field in there has the focus. The field sits deeper, and without this it gets the key first:
    /// the kit's has many, ⌘., ⌘K and ⌘↩ among them.
    pub while_typing: bool,
    pub keys: Keys,
    pub action: fn() -> Box<dyn Action>,
}

/// Default keys. More than one entry means that each of them works.
pub struct Keys {
    pub mac: &'static [&'static str],
    pub linux: &'static [&'static str],
}

impl Keys {
    pub fn here(&self) -> &'static [&'static str] {
        if cfg!(target_os = "macos") {
            self.mac
        } else {
            self.linux
        }
    }
}

/// One line per screen.
pub fn all() -> impl Iterator<Item = &'static Command> {
    [
        window::COMMANDS,
        tabs::COMMANDS,
        editor::COMMANDS,
        grid::COMMANDS,
        schema::COMMANDS,
        sources::COMMANDS,
    ]
    .into_iter()
    .flatten()
}

/// Binds the keys and handles the commands that belong to no screen. Call it after `gpui_kit::init`: of two bindings
/// for one key in one place the later one wins, and the kit's own have to come first.
pub fn init(cx: &mut App) -> Result<(), CommandError> {
    bind(all(), cx)?;
    window::handle(cx);
    cx.set_menus([Menu::new(crate::strings::window::TITLE)
        .items([MenuItem::action(crate::strings::window::QUIT, window::Quit)])]);
    Ok(())
}

fn bind<'a>(commands: impl Iterator<Item = &'a Command>, cx: &mut App) -> Result<(), CommandError> {
    let mut bindings = Vec::new();
    for command in commands {
        for context in contexts(command) {
            let problem = |reason: String| CommandError {
                command: command.id,
                reason,
            };
            let place: Rc<_> = KeyBindingContextPredicate::parse(&context)
                .map_err(|error| problem(error.to_string()))?
                .into();
            for keys in command.keys.here() {
                let binding = KeyBinding::load(
                    keys,
                    (command.action)(),
                    Some(place.clone()),
                    false,
                    None,
                    cx,
                )
                .map_err(|error| problem(error.to_string()))?;
                bindings.push(binding);
            }
        }
    }
    cx.bind_keys(bindings);
    Ok(())
}

fn contexts(command: &Command) -> Vec<String> {
    let mut contexts = vec![command.context.to_owned()];
    if command.while_typing {
        contexts.push(format!("{} > Input", command.context));
    }
    contexts
}

#[derive(Debug, thiserror::Error)]
#[error("The keys of {command} cannot be bound: {reason}")]
pub struct CommandError {
    command: &'static str,
    reason: String,
}
