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

use desk::{NoWiring, Trouble, Wiring};
use gpui_kit::{AnyWindowHandle, App, AsyncApp, QuitMode};
use shell::Shell;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// The window is brought forward no more often than this.
const BETWEEN_TWO: Duration = Duration::from_millis(100);

/// Why the app could not start.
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
    /// There was a window, which has said the same.
    #[error("{}. {}", strings::trouble::words(*.0).0, strings::trouble::words(*.0).1)]
    NoWiring(Trouble),
}

/// Makes the kit, our theme and our commands ready. Everything that opens a window calls it first, tests included.
pub fn init(cx: &mut App) -> Result<(), StartError> {
    gpui_kit::init(cx);
    theme::init(cx)?;
    commands::init(cx)?;
    Ok(())
}

/// Opens the window and returns when the app quits.
///
/// - `wiring` may take as long as the disk does, because the window does not wait for it. Without one, the window says
///   why, and this returns [`StartError::NoWiring`] when the human has closed it.
/// - `quit` ends the app as the human would, for a signal of the system.
/// - `show` returns when somebody asks for the window, and calling it again says that this is done. Done means that the
///   window was asked to come forward, also if it was minimised or on another workspace, and not that the human sees
///   it: the window manager decides that. The first call comes when the window is open. Once the window is gone, `show`
///   is dropped, and for whoever was waiting then nothing was done.
/// - `before_exit` runs in any case, and may block: no window is left by then. On macOS the process ends inside this
///   call and nothing after it is reached.
pub fn run_with(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    quit: impl Future<Output = ()> + 'static,
    show: impl AsyncFnMut() + 'static,
    before_exit: impl FnOnce() + 'static,
) -> Result<(), StartError> {
    let failure = Failure::default();
    gpui_kit::application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run({
            let failure = failure.clone();
            move |cx| {
                let mut before_exit = Some(before_exit);
                cx.on_app_quit(move |_| {
                    let before_exit = before_exit.take();
                    // GPUI closes the windows first and then runs this to its end, however long it takes.
                    async move {
                        if let Some(before_exit) = before_exit {
                            before_exit();
                        }
                    }
                })
                .detach();
                cx.spawn(async move |cx| {
                    quit.await;
                    cx.update(|cx| cx.quit());
                })
                .detach();
                if let Err(error) = open(wiring, show, failure.clone(), cx) {
                    stop(error, &failure, cx);
                }
            }
        });
    failure.take().map_or(Ok(()), Err)
}

type Failure = Rc<RefCell<Option<StartError>>>;

fn open(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    show: impl AsyncFnMut() + 'static,
    failure: Failure,
    cx: &mut App,
) -> Result<(), StartError> {
    // GPUI then runs without showing anything, and the app would never end.
    if cfg!(target_os = "linux") && cx.displays().is_empty() {
        return Err(StartError::NoDisplay);
    }
    init(cx)?;
    let wiring = {
        let failure = failure.clone();
        async move {
            let wiring = wiring.await;
            if let Err(why) = &wiring {
                failure.replace(Some(StartError::NoWiring(why.trouble)));
            }
            wiring
        }
    };
    let window = gpui_kit::open_window(shell::window_options(cx), cx, |window, cx| {
        Shell::open(wiring, window, cx)
    });
    cx.spawn(async move |cx| match window.await {
        Ok((window, _)) => {
            tracing::info!("window open");
            cx.update(|cx| cx.activate(true));
            bring_forward(window, show, cx).await;
        }
        Err(error) => {
            let error = StartError::Window(format!("{error:#}"));
            cx.update(|cx| stop(error, &failure, cx));
        }
    })
    .detach();
    Ok(())
}

/// Until the window is gone.
async fn bring_forward(window: AnyWindowHandle, mut show: impl AsyncFnMut(), cx: &mut AsyncApp) {
    loop {
        show().await;
        let asked = window.update(cx, |_, window, cx| {
            // macOS brings forward the program, and Linux only knows windows.
            cx.activate(true);
            window.activate_window();
        });
        if asked.is_err() {
            return;
        }
        // Somebody who asks without end must not take the interface away from the human.
        cx.background_executor().timer(BETWEEN_TWO).await;
    }
}

fn stop(error: StartError, failure: &Failure, cx: &mut App) {
    tracing::error!("{error}");
    failure.replace(Some(error));
    // On Linux, a quit before the event loop runs is forgotten.
    cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
}
