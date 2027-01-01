//! The window: title bar and what is below it. Each part of it has a file here and renders itself.

mod start;

use crate::{strings::window as text, theme};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Size, Styled, Subscription, TestSupportExt, Window,
    WindowBounds, WindowDecorations, WindowOptions, component::TitleBar, div, point, px, relative,
    size,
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
    _appearance: Subscription,
}

impl Shell {
    pub fn open(window: &mut Window, cx: &mut App) -> Entity<Self> {
        let appearance = theme::follow_system(window, cx);
        let shell = cx.new(|cx| Self {
            focus: cx.focus_handle(),
            _appearance: appearance,
        });
        shell.focus_handle(cx).focus(window, cx);
        shell
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        div()
            .id("shell")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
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
            .child(start::start(palette))
    }
}
