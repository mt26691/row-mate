//! The last row of the list: the stored sources that this version does not understand. A person who looks for one of
//! them would otherwise think that it is lost.

use super::{ROW_LINE, Sidebar};
use crate::{
    parts,
    strings::removing as text,
    theme::{self, tokens},
};
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Role, Styled, Window,
    assets::IconName, base, div, px, relative,
};

impl Sidebar {
    pub(super) fn unusable(&self, cx: &App) -> usize {
        let workspace = self.desk.read(cx).workspace();
        workspace.unreadable_sources().len()
    }

    /// `stop`: Tab gets into the list here, because there is no other row.
    pub(super) fn unusable_row(
        &self,
        count: usize,
        stop: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let words = text::unusable(count);
        base::Button::new("sources-unusable")
            .role(Role::ListBoxOption)
            .accessibility_label(text::warning(&words))
            .track_focus(&self.unusable)
            .tab_stop(stop || self.unusable.is_focused(window))
            .justify_start()
            .w_full()
            .flex_none()
            .h(px(24.))
            .px(px(10.))
            .gap(px(6.))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|style| style.border_color(palette.human))
            .text_size(tokens::size::BODY)
            .line_height(relative(ROW_LINE))
            .hover(|style| style.bg(palette.hover))
            .child(parts::small(IconName::TriangleAlert).text_color(palette.warning))
            .child(div().min_w_0().truncate().child(words))
            .on_click(cx.listener(|side, _, window, cx| {
                let back = Some(side.unusable.clone());
                side.tabs
                    .update(cx, |tabs, cx| tabs.show_unreadable(back, window, cx));
            }))
    }
}
