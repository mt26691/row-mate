//! The window: title bar, sidebar, tabs and status bar. Each of them has a folder of its own and draws itself.
//!
//! The window is there before the data is. `opening` has what stands in it until then, and if the data never comes.

mod opening;

use crate::{
    desk::{Desk, NoWiring, Wiring},
    sidebar::Sidebar,
    status::Status,
    strings::window as text,
    tabs::Tabs,
    theme,
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Size, Styled, Subscription, Task, TestSupportExt,
    Window, WindowBounds, WindowDecorations, WindowOptions,
    component::{TitleBar, h_flex, v_flex},
    div, point,
    prelude::FluentBuilder,
    px, relative, size,
};
use std::{
    pin::Pin,
    task::{self, Poll, Waker},
};
use theme::tokens;

pub use opening::SAYS_SO_AFTER;

/// Everything still fits at this size, see `design/DESIGN.md`.
pub const SMALLEST: Size<Pixels> = size(px(1240.), px(680.));
const FIRST: Size<Pixels> = size(px(1440.), px(900.));
const TITLE_BAR: Pixels = px(40.);

pub fn window_options(cx: &App) -> WindowOptions {
    let mut options = TitleBar::window_options();
    if let Some(titlebar) = &mut options.titlebar {
        titlebar.title = Some(text::TITLE.into());
        // Centres the three buttons of macOS in our bar, which is higher than the kit's.
        titlebar.traffic_light_position = Some(point(px(12.), px(13.)));
    }
    options.window_bounds = Some(WindowBounds::centered(None, FIRST, cx));
    options.window_min_size = Some(SMALLEST);
    options.app_id = Some("tandem".into());
    // Without this, Linux puts its own title bar above ours. Where that cannot be had, GPUI takes the system's.
    options.window_decorations = Some(WindowDecorations::Client);
    options
}

/// The content of the one window.
pub struct Shell {
    focus: FocusHandle,
    inside: Inside,
    _appearance: Subscription,
}

/// What stands below the title bar.
enum Inside {
    Waiting {
        slow: bool,
        _for: Option<[Task<()>; 2]>,
    },
    Refused {
        why: NoWiring,
        /// Of the button that has the focus.
        quit: FocusHandle,
    },
    Work(Parts),
}

struct Parts {
    desk: Entity<Desk>,
    sidebar: Entity<Sidebar>,
    tabs: Entity<Tabs>,
    status: Entity<Status>,
}

impl Shell {
    /// The window can be seen at once, and its content follows when `wiring` is there.
    pub fn open(
        wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let appearance = theme::follow_system(window, cx);
        let shell = cx.new(|cx| Self {
            focus: cx.focus_handle(),
            inside: Inside::Waiting {
                slow: false,
                _for: None,
            },
            _appearance: appearance,
        });
        shell.focus_handle(cx).focus(window, cx);
        shell.update(cx, |shell, cx| shell.wait(Box::pin(wiring), window, cx));
        shell
    }

    /// `None` while the data is not there.
    pub fn desk(&self) -> Option<&Entity<Desk>> {
        match &self.inside {
            Inside::Work(parts) => Some(&parts.desk),
            Inside::Waiting { .. } | Inside::Refused { .. } => None,
        }
    }

    fn wait(
        &mut self,
        mut wiring: Pin<Box<dyn Future<Output = Result<Wiring, NoWiring>>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Usually it is there by now, and then nobody sees an empty window first.
        let now = wiring
            .as_mut()
            .poll(&mut task::Context::from_waker(Waker::noop()));
        if let Poll::Ready(wiring) = now {
            return self.fill(wiring, window, cx);
        }
        let waiting = cx.spawn_in(window, async move |shell, cx| {
            let wiring = wiring.await;
            // Otherwise the window is gone.
            let _ = shell.update_in(cx, |shell, window, cx| shell.fill(wiring, window, cx));
        });
        let patience = cx.background_executor().timer(SAYS_SO_AFTER);
        let clock = cx.spawn(async move |shell, cx| {
            patience.await;
            let _ = shell.update(cx, |shell, cx| {
                if let Inside::Waiting { slow, .. } = &mut shell.inside {
                    *slow = true;
                    cx.notify();
                }
            });
        });
        self.inside = Inside::Waiting {
            slow: false,
            _for: Some([waiting, clock]),
        };
    }

    fn fill(
        &mut self,
        wiring: Result<Wiring, NoWiring>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inside = match wiring {
            Ok(wiring) => {
                let desk = Desk::new(wiring, cx);
                let tabs = cx.new(|cx| Tabs::new(desk.clone(), window, cx));
                Inside::Work(Parts {
                    sidebar: cx.new(|cx| Sidebar::new(desk.clone(), tabs.clone(), cx)),
                    status: cx.new(|cx| Status::new(desk.clone(), tabs.clone(), cx)),
                    tabs,
                    desk,
                })
            }
            Err(why) => Inside::Refused {
                why,
                quit: cx.focus_handle(),
            },
        };
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.inside {
            Inside::Waiting { .. } => self.focus.clone(),
            Inside::Refused { quit, .. } => quit.clone(),
            Inside::Work(parts) => parts.tabs.focus_handle(cx),
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        v_flex()
            .id("shell")
            .test_support()
            .size_full()
            .bg(palette.canvas)
            .text_color(palette.text)
            .text_size(tokens::size::UI)
            .line_height(relative(tokens::line::UI))
            .child(
                TitleBar::new()
                    .h(TITLE_BAR)
                    .bg(palette.chrome)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(text::TITLE)),
            )
            .map(|shell| match &self.inside {
                Inside::Waiting { slow, .. } => {
                    shell.child(opening::waiting(*slow, &self.focus, palette))
                }
                Inside::Refused { why, quit } => {
                    shell.child(opening::refused(why, &self.focus, quit, palette, cx))
                }
                Inside::Work(parts) => Tabs::handle_commands(&parts.tabs, shell)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .items_stretch()
                            .child(parts.sidebar.clone())
                            .child(parts.tabs.clone()),
                    )
                    .child(parts.status.clone()),
            })
    }
}
