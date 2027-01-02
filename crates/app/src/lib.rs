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
//! | `sidebar` | the sources, and the heading above them |
//! | `schema` | what the sources contain, as the tree in the sidebar |
//! | `tabs` | the tab bar, and what is below it in one tab |
//! | `editor` | the upper half of a SQL tab |
//! | `grid` | the lower half |
//! | `errors` | why a run failed, in the lower half |
//! | `agents` | connecting an agent, and how agents are, in the title bar |
//! | `status` | the bar at the bottom |
//!
//! | For all of them | Holds |
//! | --- | --- |
//! | `desk` | the workspace and the runtime. Every command goes through it. |
//! | `parts` | small pieces that several screens share |
//! | `groups` | the order of sources in their groups, and the field that chooses a group |
//! | `theme` | colours, sizes and type from `design/tokens.json` |

// The tests in `tests/ui` and the few in here share what they stand on.
#[cfg(test)]
extern crate self as tandem_app;
#[cfg(test)]
#[path = "../tests/ui/support/mod.rs"]
#[expect(dead_code, reason = "the tests in here need only a part of it")]
mod support;

mod agents;
mod assets;
pub mod commands;
pub mod desk;
pub mod editor;
mod errors;
pub mod grid;
mod groups;
mod looks;
mod masks;
pub mod parts;
#[cfg(test)]
mod played;
mod schema;
pub mod shell;
pub mod sidebar;
pub mod sources;
pub mod status;
pub mod strings;
pub mod tabs;
pub mod theme;

use desk::{Desk, NoWiring, Trouble, Wiring};
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity, QuitMode};
use shell::Shell;
use std::{
    cell::RefCell,
    future::{poll_fn, ready},
    pin::Pin,
    rc::Rc,
    task::Poll,
    time::Duration,
};
use tandem_core::WindowPlace;

/// Where the window was is in the data, and a window cannot be moved once it is there. Usually the data takes a tenth of
/// this. If the disk is slow, the window opens without it in the middle of the screen.
const WAITS_FOR_DATA: Duration = Duration::from_millis(250);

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
/// - `wiring` may take as long as the disk does, because the window waits only a moment for it. Without one, the window
///   says why, and this returns [`StartError::NoWiring`] when the human has closed it.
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
    run(wiring, quit, show, before_exit, |_, _| {})
}

/// The same for `examples/look`. `play` gets the desk when the window opens, if the data is there by then, and can say there
/// what nobody reports yet.
#[cfg(feature = "driver")]
pub fn run_and_play(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    before_exit: impl FnOnce() + 'static,
    play: impl FnOnce(&Entity<Desk>, &mut App) + 'static,
) -> Result<(), StartError> {
    use std::future::pending;
    run(
        wiring,
        pending(),
        async || pending().await,
        before_exit,
        play,
    )
}

fn run(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    quit: impl Future<Output = ()> + 'static,
    show: impl AsyncFnMut() + 'static,
    before_exit: impl FnOnce() + 'static,
    play: impl FnOnce(&Entity<Desk>, &mut App) + 'static,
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
                if let Err(error) = open(wiring, show, play, failure.clone(), cx) {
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
    play: impl FnOnce(&Entity<Desk>, &mut App) + 'static,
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
    cx.spawn(async move |cx| {
        let (place, wiring) = place_of(wiring, cx).await;
        let window = cx.update(|cx| {
            let options = shell::window_options(place.as_ref(), cx);
            gpui_kit::open_window(options, cx, |window, cx| Shell::open(wiring, window, cx))
        });
        match window.await {
            Ok((window, shell)) => {
                tracing::info!("window open");
                cx.update(|cx| {
                    if let Some(desk) = shell.read(cx).desk().cloned() {
                        play(&desk, cx);
                    }
                });
                // It fails if the window is gone already, which ends the app.
                let _ = window.update(cx, |_, window, cx| {
                    shell::opened(place.as_ref(), window, cx);
                    cx.activate(true);
                });
                bring_forward(window, show, cx).await;
            }
            Err(error) => {
                let error = StartError::Window(format!("{error:#}"));
                cx.update(|cx| stop(error, &failure, cx));
            }
        }
    })
    .detach();
    Ok(())
}

/// Where the window was, if that is known in time, and the wiring to go on with.
async fn place_of(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    cx: &AsyncApp,
) -> (Option<WindowPlace>, LaterWiring) {
    let (mut wiring, mut wait) = (
        Box::pin(wiring),
        cx.background_executor().timer(WAITS_FOR_DATA),
    );
    let now = poll_fn(|cx| match wiring.as_mut().poll(cx) {
        Poll::Ready(wiring) => Poll::Ready(Some(wiring)),
        Poll::Pending => Pin::new(&mut wait).poll(cx).map(|()| None),
    });
    let Some(now) = now.await else {
        return (None, wiring);
    };
    let layout = now.as_ref().ok().map(|now| &now.stored.workspace.layout);
    let place = layout.and_then(|layout| layout.window.clone());
    (place, Box::pin(ready(now)))
}

type LaterWiring = Pin<Box<dyn Future<Output = Result<Wiring, NoWiring>>>>;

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
