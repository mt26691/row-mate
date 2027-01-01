//! What stands in the window without the data: nothing at first, then that the disk is slow, or why there is none.

use crate::{
    desk::{NoWiring, Trouble},
    parts,
    sources::start_screen,
    strings::{trouble as text, window::QUIT},
    theme::tokens::Palette,
};
use gpui_kit::{
    App, ClipboardItem, FocusHandle, InteractiveElement, IntoElement, ParentElement, Styled,
    component::{ActiveTheme, button::ButtonVariants, h_flex},
    div, px,
};
use std::time::Duration;

/// Usually the data is there before the window is. Whoever reads a sentence that is gone at once wonders what it said.
pub const SAYS_SO_AFTER: Duration = Duration::from_millis(500);

pub fn waiting(slow: bool, focus: &FocusHandle, palette: &Palette) -> gpui_kit::AnyElement {
    if slow {
        start_screen(
            text::WAITING,
            text::WAITING_FOR.into(),
            Vec::new(),
            focus,
            palette,
        )
        .into_any_element()
    } else {
        div()
            .id("start")
            .track_focus(focus)
            .flex_1()
            .into_any_element()
    }
}

/// `focus` is that of the button, so that Enter ends what cannot go on.
pub fn refused(
    why: &NoWiring,
    around: &FocusHandle,
    focus: &FocusHandle,
    palette: &Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    let (title, then) = text::words(why.trouble);
    // The others have nothing to do there.
    let asks_for_it = !matches!(
        why.trouble,
        Trouble::InUse | Trouble::Newer | Trouble::NotUpgraded | Trouble::NoFolder
    );
    let folder = why.folder.as_ref().filter(|_| asks_for_it);
    let folder = folder.map(|folder| folder.display().to_string());
    let quit = parts::big_button("trouble-quit", QUIT)
        .primary()
        .track_focus(focus)
        .on_click(|_, _, cx| cx.quit());
    let copy = folder.clone().map(|folder| {
        parts::big_button("trouble-copy", text::COPY_PATH).on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(folder.clone()))
        })
    });
    let buttons = h_flex().gap(px(8.)).child(quit).children(copy);
    let folder = folder.map(|folder| {
        parts::quiet("trouble-folder", folder, palette)
            .font_family(cx.theme().mono_font_family.clone())
            .into_any_element()
    });
    let below = folder.into_iter().chain([buttons.into_any_element()]);
    start_screen(title, then.into(), below.collect(), around, palette)
}
