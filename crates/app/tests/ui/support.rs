//! What every screen's tests need.

use gpui_kit::{App, AppContext, TestAppContext, Window, test::TestWindowExt};
use tandem_app::shell::{Shell, window_options};

/// The app's own window, ready as after a start.
pub struct Opened(gpui_kit::AnyWindowHandle);

pub fn open(cx: &mut TestAppContext) -> Opened {
    cx.update(tandem_app::init).unwrap();
    let window = cx.update(|cx| gpui_kit::open_window(window_options(cx), cx, Shell::open));
    cx.run_until_parked();
    let (window, _) = cx.foreground_executor().block_test(window).unwrap();
    Opened(window)
}

impl Opened {
    /// Draws the window and hands it over, to look for elements and press keys.
    pub fn look<R>(
        &self,
        cx: &mut TestAppContext,
        look: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> R {
        cx.run_until_parked();
        cx.update_window(self.0, |_, window, cx| {
            window.render_frame(cx);
            look(window, cx)
        })
        .unwrap()
    }
}
