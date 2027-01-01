//! The window: title bar, sidebar, tabs and status bar. Each of them has a folder of its own and draws itself.

use crate::{
    desk::Desk,
    sidebar::Sidebar,
    sources,
    status::Status,
    strings::{start, window as text},
    tabs::Tabs,
    theme,
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Size, Styled, Subscription, TestSupportExt, Window,
    WindowBounds, WindowDecorations, WindowOptions,
    component::{TitleBar, h_flex, v_flex},
    div, point,
    prelude::FluentBuilder,
    px, relative, size,
};
use theme::tokens;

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
    parts: Option<Parts>,
    _appearance: Subscription,
}

/// What stands below the title bar.
struct Parts {
    sidebar: Entity<Sidebar>,
    tabs: Entity<Tabs>,
    status: Entity<Status>,
}

impl Shell {
    /// Without a desk there is nothing to work with, and the window says so. T112 always has one.
    pub fn open(desk: Option<Entity<Desk>>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let appearance = theme::follow_system(window, cx);
        let parts = desk.map(|desk| {
            let tabs = cx.new(|cx| Tabs::new(desk.clone(), window, cx));
            Parts {
                sidebar: cx.new(|cx| Sidebar::new(desk.clone(), tabs.clone(), cx)),
                status: cx.new(|cx| Status::new(desk, tabs.clone(), cx)),
                tabs,
            }
        });
        let shell = cx.new(|cx| Self {
            focus: cx.focus_handle(),
            parts,
            _appearance: appearance,
        });
        shell.focus_handle(cx).focus(window, cx);
        shell
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.parts {
            Some(parts) => parts.tabs.focus_handle(cx),
            None => self.focus.clone(),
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
            .map(|shell| match &self.parts {
                Some(parts) => Tabs::handle_commands(&parts.tabs, shell)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .items_stretch()
                            .child(parts.sidebar.clone())
                            .child(parts.tabs.clone()),
                    )
                    .child(parts.status.clone()),
                None => shell.child(sources::start_screen(
                    start::NO_SOURCE,
                    start::CANNOT_ADD_YET.into(),
                    Vec::new(),
                    &self.focus,
                    palette,
                )),
            })
    }
}
