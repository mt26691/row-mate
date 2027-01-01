//! The windows and everything a person sees in them.
//!
//! | Folder | One file per screen with |
//! | --- | --- |
//! | `commands` | what can be done there, with names and keys |
//! | `strings` | its texts |
//!
//! | Folder of a screen | Shows |
//! | --- | --- |
//! | `shell` | the window around everything, and the start screen |
//! | `sidebar` | the sources |
//! | `tabs` | the tab bar, and what is below it in one tab |
//! | `editor` | the upper half of a SQL tab |
//! | `grid` | the lower half |
//! | `errors` | why a run failed, in the lower half |
//! | `status` | the bar at the bottom |
//!
//! | For all of them | Holds |
//! | --- | --- |
//! | `desk` | the workspace and the runtime. Every command goes through it. |
//! | `parts` | small pieces that several screens share |
//! | `theme` | colours, sizes and type from `design/tokens.json` |

// The tests in `tests/ui` and the few in here share what they stand on.
#[cfg(test)]
extern crate self as tandem_app;
#[cfg(test)]
#[path = "../tests/ui/support/mod.rs"]
#[expect(dead_code, reason = "the tests in here need only a part of it")]
mod support;

mod assets;
pub mod commands;
pub mod desk;
pub mod editor;
mod errors;
pub mod grid;
pub mod parts;
pub mod shell;
pub mod sidebar;
pub mod sources;
pub mod status;
pub mod strings;
pub mod tabs;
pub mod theme;

use desk::{Desk, Wiring};
use gpui_kit::{App, QuitMode};
use shell::Shell;
use std::{cell::RefCell, rc::Rc};

/// Why there is no window.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("Tandem needs a display. Neither DISPLAY nor WAYLAND_DISPLAY names one.")]
    NoDisplay,
    #[error(transparent)]
    Commands(#[from] commands::CommandError),
    #[error("The theme could not be read: {0}")]
    Theme(#[from] serde_json::Error),
    #[error("The window could not be opened: {0}")]
    Window(String),
}

/// Makes the kit, our theme and our commands ready. Everything that opens a window calls it first, tests included.
pub fn init(cx: &mut App) -> Result<(), StartError> {
    gpui_kit::init(cx);
    theme::init(cx)?;
    commands::init(cx)?;
    Ok(())
}

/// A window that has no sources and cannot add one. **For as long as `desktop` has nothing else to hand over:** T112
/// calls [`run_with`] and removes this.
pub fn run(before_exit: impl FnOnce() + 'static) -> Result<(), StartError> {
    start(None, before_exit)
}

/// Opens the window and returns when the app quits. `before_exit` runs in any case: on macOS the process ends inside
/// this call and nothing after it is reached.
pub fn run_with(wiring: Wiring, before_exit: impl FnOnce() + 'static) -> Result<(), StartError> {
    start(Some(wiring), before_exit)
}

fn start(wiring: Option<Wiring>, before_exit: impl FnOnce() + 'static) -> Result<(), StartError> {
    let failure = Rc::new(RefCell::new(None));
    gpui_kit::application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run({
            let failure = failure.clone();
            move |cx| {
                let mut before_exit = Some(before_exit);
                cx.on_app_quit(move |_| {
                    if let Some(before_exit) = before_exit.take() {
                        before_exit();
                    }
                    async {}
                })
                .detach();
                if let Err(error) = open(wiring, failure.clone(), cx) {
                    stop(error, &failure, cx);
                }
            }
        });
    failure.take().map_or(Ok(()), Err)
}

type Failure = Rc<RefCell<Option<StartError>>>;

fn open(wiring: Option<Wiring>, failure: Failure, cx: &mut App) -> Result<(), StartError> {
    // GPUI then runs without showing anything, and the app would never end.
    if cfg!(target_os = "linux") && cx.displays().is_empty() {
        return Err(StartError::NoDisplay);
    }
    init(cx)?;
    let desk = wiring.map(|wiring| Desk::new(wiring, cx));
    let window = gpui_kit::open_window(shell::window_options(cx), cx, |window, cx| {
        Shell::open(desk, window, cx)
    });
    cx.spawn(async move |cx| match window.await {
        Ok(_) => {
            tracing::info!("window open");
            cx.update(|cx| cx.activate(true));
        }
        Err(error) => {
            let error = StartError::Window(format!("{error:#}"));
            cx.update(|cx| stop(error, &failure, cx));
        }
    })
    .detach();
    Ok(())
}

fn stop(error: StartError, failure: &Failure, cx: &mut App) {
    tracing::error!("{error}");
    failure.replace(Some(error));
    // On Linux, a quit before the event loop runs is forgotten.
    cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
}
