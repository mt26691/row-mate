//! The windows and everything a person sees in them.
//!
//! | Folder | One file per screen with |
//! | --- | --- |
//! | `shell` | how it looks and reacts |
//! | `commands` | what can be done there, with names and keys |
//! | `strings` | its texts |
//! | `theme` | not per screen: colours, sizes and type from `design/tokens.json` |

pub mod commands;
pub mod shell;
pub mod strings;
pub mod theme;

use gpui_kit::{App, QuitMode};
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

/// Opens the window and returns when the app quits. `before_exit` runs in any case: on macOS the process ends inside
/// this call and nothing after it is reached.
pub fn run(before_exit: impl FnOnce() + 'static) -> Result<(), StartError> {
    let failure = Rc::new(RefCell::new(None));
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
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
                if let Err(error) = open(failure.clone(), cx) {
                    stop(error, &failure, cx);
                }
            }
        });
    failure.take().map_or(Ok(()), Err)
}

type Failure = Rc<RefCell<Option<StartError>>>;

fn open(failure: Failure, cx: &mut App) -> Result<(), StartError> {
    // GPUI then runs without showing anything, and the app would never end.
    if cfg!(target_os = "linux") && cx.displays().is_empty() {
        return Err(StartError::NoDisplay);
    }
    init(cx)?;
    let window = gpui_kit::open_window(shell::window_options(cx), cx, shell::Shell::open);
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
